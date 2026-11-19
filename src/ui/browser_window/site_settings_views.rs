//! Per-site settings in the window (project decision 57, ADR 0036
//! "Per-site settings"): pop-up windows, autoplay with sound and
//! JavaScript, as `model::site_settings` decides them.
//!
//! Where each one is applied:
//!
//! - **JavaScript:** in the navigation policy, through the page
//!   preferences WebKit hands over for the page about to load
//!   (`apply_script_rule`).
//! - **Pop-up windows:** WebKit's own switch for windows a script opens
//!   without a click is set for the tab before each page loads
//!   (`apply_window_rule`); a window WebKit then asks about is opened,
//!   or asked about first (`decide_requested_window`).
//! - **Autoplay with sound:** WebKit reads this once, when a web view is
//!   made. A tab whose page needs the other rule gets a new web view in
//!   its place, the way a sleeping tab does, and its history loads the
//!   page again (`match_sound_rule`).
//!
//! A standard window reads and writes the stored choices. A private
//! window does neither: it starts from the defaults and keeps what is
//! changed in it until it closes.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use super::*;
use crate::model::site_settings::{self, Choice, PopUpVerdict, Setting, SiteChoicesBook};

impl BrowserWindowController {
    /// The per-site choices of this window's browsing mode.
    fn site_choices(&self) -> SiteChoicesBook {
        match self.ivars().mode {
            BrowsingMode::Standard => settings::site_choices(),
            BrowsingMode::Private => self.ivars().private_site_choices.borrow().clone(),
        }
    }

    /// Where `setting` stands for `origin` in this window.
    pub(super) fn site_choice(&self, origin: Option<&str>, setting: Setting) -> Choice {
        self.site_choices().choice(origin, setting)
    }

    /// Sets `setting` for `origin`: stored for standard windows, kept in
    /// memory for this window when it is private.
    fn set_site_choice(&self, origin: &str, setting: Setting, choice: Choice) {
        match self.ivars().mode {
            BrowsingMode::Standard => {
                let mut book = settings::site_choices();
                book.set(origin, setting, choice);
                settings::set_site_choices(&book);
            }
            BrowsingMode::Private => {
                self.ivars()
                    .private_site_choices
                    .borrow_mut()
                    .set(origin, setting, choice);
            }
        }
    }

    // MARK: JavaScript
    /// Switches the page's own scripts off for a navigation of the tab's
    /// page to a site where the user turned JavaScript off. wong's own
    /// scripts (the reader, the JSON viewer, Boosts) run in their own
    /// worlds and are not affected.
    pub(super) fn apply_script_rule(
        &self,
        action: &WKNavigationAction,
        preferences: &objc2_web_kit::WKWebpagePreferences,
    ) {
        if !is_main_frame_navigation(action) {
            return;
        }
        let origin = unsafe { action.request() }
            .URL()
            .and_then(|destination| origin_of_url(&destination));
        let choice = self.site_choice(origin.as_deref(), Setting::JavaScript);
        if !site_settings::scripts_run(choice) {
            unsafe { preferences.setAllowsContentJavaScript(false) };
        }
    }

    // MARK: Pop-up windows
    /// Tells WebKit whether scripts of the site at `destination`, about
    /// to load in `web_view`, may open windows without a click.
    pub(super) fn apply_window_rule(&self, web_view: &WKWebView, destination: Option<&NSURL>) {
        let origin = destination.and_then(origin_of_url);
        let choice = self.site_choice(origin.as_deref(), Setting::PopUps);
        unsafe {
            web_view
                .configuration()
                .preferences()
                .setJavaScriptCanOpenWindowsAutomatically(site_settings::scripts_may_open_windows(
                    choice,
                ));
        }
    }

    /// Opens the window the page in `opener` asks for as a new tab next
    /// to it (behind the shown tab when it answers a ⌘-click), and
    /// returns its web view; WebKit requires that web view to use the
    /// `configuration` it passes in. `None` opens nothing: the
    /// opener's site is set to "ask" and the user is asked first.
    pub(super) fn open_requested_window(
        &self,
        opener: &WKWebView,
        configuration: &WKWebViewConfiguration,
        action: &WKNavigationAction,
    ) -> Option<Retained<WKWebView>> {
        if self.decide_requested_window(opener, action) == PopUpVerdict::AskFirst {
            return None;
        }
        // `window.open` from a ⌘-click or middle-click handler: WebKit
        // drops the modifier, so the remembered click says it
        // (`model::modified_click`) and the tab opens behind this one.
        let in_background = modified_clicks::take_recent(opener);
        let tab = self.make_tab(Some(configuration));
        self.ivars()
            .tabs
            .borrow_mut()
            .insert_after_selected(tab.clone(), !in_background);
        self.report_tab_opened(&tab);
        if in_background {
            self.schedule_refresh();
            return Some(tab);
        }
        self.show_selected_tab();
        // The pop-up has no address until WebKit starts its load, so it
        // looked like an empty tab and opened the address bar; it is a
        // page on its way, so the page gets the focus.
        self.close_address_palette();
        self.give_page_focus();
        Some(tab)
    }

    /// Whether the window `action` asks for, from the page in `opener`,
    /// opens now. When the opener's site is set to "ask", the window is
    /// not opened and the user is asked; with their yes, wong opens the
    /// address in a tab of its own, which the asking page cannot reach.
    fn decide_requested_window(
        &self,
        opener: &WKWebView,
        action: &WKNavigationAction,
    ) -> PopUpVerdict {
        let origin = origin_of(opener);
        let choice = self.site_choice(origin.as_deref(), Setting::PopUps);
        let is_link_click = unsafe { action.navigationType() } == WKNavigationType::LinkActivated;
        let verdict = site_settings::pop_up_verdict(choice, is_link_click);
        if let (PopUpVerdict::AskFirst, Some(origin)) = (verdict, origin) {
            self.ask_about_pop_up(origin, unsafe { action.request() }.URL());
        }
        verdict
    }

    /// Asks whether `origin` may open the window it wanted, which would
    /// show `address`. One question at a time: further windows are
    /// dropped while it is open.
    fn ask_about_pop_up(&self, origin: String, address: Option<Retained<NSURL>>) {
        let Some(window) = self.ivars().window.get() else {
            return;
        };
        if self.ivars().pop_up_question_open.replace(true) {
            return;
        }
        let name = site_permissions::display_name(&origin).to_string();
        let question = text(Text::PermissionPopUp).replace("{site}", &name);
        let controller = self.retain();
        page_dialogs::show_permission_request(
            window,
            &question,
            page_dialogs::RememberChoice::Offered,
            move |allowed, remember| {
                controller.ivars().pop_up_question_open.set(false);
                if remember {
                    let choice = if allowed {
                        Choice::Allow
                    } else {
                        Choice::Block
                    };
                    controller.set_site_choice(&origin, Setting::PopUps, choice);
                    controller.apply_site_choices_to_shown_tab();
                }
                let web_address = address
                    .as_deref()
                    .filter(|address| origin_of_url(address).is_some())
                    .map(absolute_address);
                if let (true, Some(address)) = (allowed, web_address) {
                    controller.open_new_tab(Some(&address));
                }
            },
            self.mtm(),
        );
    }

    // MARK: Autoplay with sound
    /// Whether media with sound must wait for a click on the page at
    /// `url`, in this window.
    pub(super) fn sound_needs_a_click(&self, url: Option<&NSURL>) -> bool {
        let origin = url.and_then(origin_of_url);
        site_settings::sound_needs_a_click(
            self.site_choice(origin.as_deref(), Setting::Autoplay),
            settings::block_autoplay_with_sound(),
        )
    }

    /// After a page committed in `web_view`: when the site's autoplay
    /// rule is not the one the web view was made with, the tab gets a
    /// web view with the right rule in its place and loads the page
    /// again from its history. Left alone: wong's own pages, pages that
    /// came from a submitted form (loading those again could send the
    /// form twice; the rule then applies from the tab's next page) and
    /// tabs of workspaces that are not shown.
    pub(super) fn match_sound_rule(&self, web_view: &WKWebView) {
        let tab = page_key(web_view);
        let is_generated_page = self.ivars().error_pages.borrow().is_marked(tab)
            || self.ivars().reader_pages.borrow().is_marked(tab);
        if is_generated_page || self.ivars().posted_pages.borrow().contains(&tab) {
            return;
        }
        let Some(page) = unsafe { web_view.URL() }.filter(|page| origin_of_url(page).is_some())
        else {
            return;
        };
        let made_with = unsafe {
            web_view
                .configuration()
                .mediaTypesRequiringUserActionForPlayback()
        } != objc2_web_kit::WKAudiovisualMediaTypes::None;
        if made_with == self.sound_needs_a_click(Some(&page)) {
            return;
        }
        // Not from inside WebKit's call about this very web view.
        let controller = self.retain();
        let web_view = web_view.retain();
        let rebuild =
            block2::RcBlock::new(move |_timer: ptr::NonNull<objc2_foundation::NSTimer>| {
                controller.rebuild_tab(&web_view);
            });
        unsafe {
            objc2_foundation::NSTimer::scheduledTimerWithTimeInterval_repeats_block(
                0.0, false, &rebuild,
            );
        }
    }

    // MARK: The site panel's controls
    /// The menu behind a setting's value in the site panel: the
    /// setting's choices, the current one ticked. `sender`'s identifier
    /// names the setting.
    pub(super) fn show_site_setting_menu(&self, sender: &NSButton) {
        let setting = sender
            .identifier()
            .and_then(|code| Setting::from_code(&code.to_string()));
        let (Some(setting), Some(web_view)) = (setting, self.selected_web_view()) else {
            return;
        };
        let current = self.site_choice(origin_of(&web_view).as_deref(), setting);
        let mtm = self.mtm();
        let menu = objc2_app_kit::NSMenu::new(mtm);
        for choice in setting.choices() {
            let item = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(text(choice_name(setting, *choice))),
                    Some(sel!(siteSettingChosen:)),
                    &NSString::new(),
                )
            };
            unsafe { item.setTarget(Some(self)) };
            item.setIdentifier(Some(&NSString::from_str(&format!(
                "{}{CODE_SEPARATOR}{}",
                setting.code(),
                choice.code()
            ))));
            if *choice == current {
                item.setState(objc2_app_kit::NSControlStateValueOn);
            }
            menu.addItem(&item);
        }
        let below = NSPoint::new(0.0, sender.bounds().size.height + space::EXTRA_SMALL);
        menu.popUpMenuPositioningItem_atLocation_inView(None, below, Some(sender));
    }

    /// An item of that menu was chosen; `identifier` is the setting's
    /// code and the choice's.
    pub(super) fn site_setting_chosen(&self, identifier: &str) {
        let chosen = identifier
            .split_once(CODE_SEPARATOR)
            .and_then(|(setting, choice)| {
                Some((Setting::from_code(setting)?, Choice::from_code(choice)?))
            });
        if let Some((setting, choice)) = chosen {
            self.change_site_setting(setting, choice);
        }
    }

    /// The site panel's JavaScript switch.
    pub(super) fn toggle_site_javascript(&self, on: bool) {
        let choice = if on { Choice::Allow } else { Choice::Block };
        self.change_site_setting(Setting::JavaScript, choice);
    }

    /// Sets `setting` for the shown page's origin and applies it to the
    /// shown tab at once.
    fn change_site_setting(&self, setting: Setting, choice: Choice) {
        let Some(origin) = self
            .selected_web_view()
            .and_then(|web_view| origin_of(&web_view))
        else {
            return;
        };
        self.set_site_choice(&origin, setting, choice);
        self.refresh_site_panel();
        if setting == Setting::JavaScript
            && let Some(web_view) = self.selected_web_view()
            && !self
                .ivars()
                .posted_pages
                .borrow()
                .contains(&page_key(&web_view))
        {
            // Scripts are switched when a page loads.
            unsafe { web_view.reload() };
        }
        self.apply_site_choices_to_shown_tab();
    }

    /// Brings the shown tab in line with its site's choices: the window
    /// rule now, the sound rule by a new web view when it differs.
    fn apply_site_choices_to_shown_tab(&self) {
        if let Some(web_view) = self.selected_web_view() {
            self.apply_window_rule(&web_view, unsafe { web_view.URL() }.as_deref());
            self.match_sound_rule(&web_view);
        }
    }
}

/// Between a setting's code and a choice's in a menu item's identifier.
const CODE_SEPARATOR: char = '=';

/// How a setting is called in the site panel and in Settings.
pub fn setting_name(setting: Setting) -> Text {
    match setting {
        Setting::PopUps => Text::SitePopUps,
        Setting::Autoplay => Text::SiteAutoplay,
        Setting::JavaScript => Text::SiteJavaScript,
    }
}

/// How a choice of `setting` is called.
pub fn choice_name(setting: Setting, choice: Choice) -> Text {
    match (setting, choice) {
        (Setting::JavaScript, Choice::Block) => Text::SiteSwitchedOff,
        (Setting::JavaScript, _) => Text::SiteSwitchedOn,
        (_, Choice::Default) => Text::SiteAsInSettings,
        (_, Choice::Ask) => Text::SiteAsks,
        (_, Choice::Allow) => Text::SiteAllowed,
        (_, Choice::Block) => Text::SiteBlocked,
    }
}
