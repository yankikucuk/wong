//! The address field and floating address bar: typing, suggestions,
//! commands and how the navigation row lines up.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use super::*;
use crate::model::suggestion_list::{self, SuggestionKind};
use objc2_app_kit::{NSApplication, NSEventModifierFlags};

impl BrowserWindowController {
    // MARK: Address field suggestions
    /// Loads `url` in the selected tab, closes the suggestions and hands
    /// focus to the page so arrow keys and space scroll it.
    pub(super) fn open_from_address_field(&self, url: &str) {
        crate::services::crash_journal::note(format!(
            "address submitted in the current tab: {}",
            self.journal_address_target(url)
        ));
        self.hide_suggestions();
        if self.open_in_routed_workspace(url) {
            return;
        }
        self.load_in_selected_tab(url);
        if let (Some(window), Some(web_view)) =
            (self.ivars().window.get(), self.selected_web_view())
        {
            window.makeFirstResponder(Some(&web_view));
        }
    }

    /// Lists what the typed text suggests, in the address palette when
    /// it is open and under the field otherwise.
    pub(super) fn update_suggestions(&self) {
        let Some(field) = self.ivars().address_field.get() else {
            return;
        };
        let typed = field.stringValue().to_string();
        if typed.trim().is_empty() {
            self.hide_suggestions();
            return;
        }
        // "@ text": open tabs only (Search Tabs); "> text": commands only
        // (Commands). Decision 50.
        if let Some(rest) = typed
            .trim_start()
            .strip_prefix(keyboard_commands::TAB_SCOPE)
        {
            let mut tabs = self.open_tab_suggestions(rest.trim());
            tabs.truncate(suggestion_list::MAXIMUM_ROWS);
            self.present_suggestions(tabs);
            return;
        }
        if let Some(rest) = typed
            .trim_start()
            .strip_prefix(keyboard_commands::COMMAND_SCOPE)
        {
            self.present_suggestions(self.command_suggestions(rest.trim()));
            return;
        }
        // The Return action, open tabs, pages, commands (decision 50).
        let pages: Vec<library::Suggestion> = library::with_library(|library| {
            library.suggestions(&typed, library::now(), suggestion_list::MAXIMUM_ROWS)
        })
        .unwrap_or_default()
        .into_iter()
        .map(|page| library::Suggestion {
            detail: address_input::display_form(&page.url),
            ..page
        })
        .collect();
        // Text that names a search shortcut (`!w rust`) is a search;
        // menu commands that happen to match its letters are noise.
        let names_shortcut = self.search_engines().plan(&typed).shortcut.is_some();
        let commands = if names_shortcut {
            Vec::new()
        } else {
            self.command_suggestions(&typed)
        };
        let items = suggestion_list::arrange(
            self.action_suggestion(&typed),
            self.open_tab_suggestions(&typed),
            pages,
            commands,
        );
        self.present_suggestions(items);
    }

    /// Hands `items` to the suggestion list with each row's site icon and
    /// the place to show them: inside the address palette while it is
    /// open (one panel, decision 55), else under the field edited in
    /// place.
    fn present_suggestions(&self, items: Vec<library::Suggestion>) {
        let ivars = self.ivars();
        let (Some(window), Some(field)) = (ivars.window.get(), ivars.address_field.get()) else {
            return;
        };
        let icons = items
            .iter()
            .map(|item| {
                suggestion_list::icon_address(item)
                    .and_then(|address| self.icon_for_address(address))
            })
            .collect();
        let placement = match ivars.address_palette.get() {
            Some(palette) if palette.is_open() => {
                address_suggestions::Placement::InPalette(palette)
            }
            _ => address_suggestions::Placement::UnderField { field, window },
        };
        if let Some(suggestions) = ivars.suggestions.borrow_mut().as_mut() {
            suggestions.show(items, icons, placement, self);
        }
    }

    /// The first row: what Return does with `typed` (search for it, or go
    /// to the address it names). A search names what it will use: the
    /// default engine, or the search shortcut typed at the start or the
    /// end (decision 60d: "Search Wikipedia for “rust”", with `!w` beside
    /// it; a shortcut alone says it opens the site).
    fn action_suggestion(&self, typed: &str) -> Option<library::Suggestion> {
        let engines = self.search_engines();
        let url = address_input::resolve(typed, &engines)?;
        let (title, detail) = if address_input::looks_like_address(typed) {
            let site = address_input::display_form(&url);
            (
                text(Text::SuggestGoTo).replace("{site}", &site),
                url.clone(),
            )
        } else {
            let plan = engines.plan(typed);
            match &plan.shortcut {
                Some(used) if used.opens_home => (
                    text(Text::SuggestOpenShortcutSite).replace("{name}", &plan.engine_name),
                    format!("!{}", used.trigger),
                ),
                Some(used) => (
                    text(Text::SuggestSearchSiteFor)
                        .replace("{name}", &plan.engine_name)
                        .replace("{query}", &plan.query),
                    format!("!{}", used.trigger),
                ),
                None => (
                    text(Text::SuggestSearchFor).replace("{query}", &plan.query),
                    plan.engine_name,
                ),
            }
        };
        Some(library::Suggestion {
            url,
            title,
            detail,
            keys: Some(suggestion_list::RETURN_KEY.to_string()),
            kind: SuggestionKind::Action,
            ..library::Suggestion::default()
        })
    }

    /// Other open tabs of this window whose title or address contains
    /// `typed`.
    fn open_tab_suggestions(&self, typed: &str) -> Vec<library::Suggestion> {
        let needle = typed.trim().to_lowercase();
        let selected = self.selected_web_view();
        let tabs: Vec<Retained<WKWebView>> = self.ivars().tabs.borrow().iter().cloned().collect();
        tabs.iter()
            .filter(|tab| {
                !selected
                    .as_ref()
                    .is_some_and(|shown| ptr::eq(&**shown, &***tab))
            })
            .filter_map(|tab| {
                let url = self.page_url(tab)?.absoluteString()?.to_string();
                let title = self.display_title(tab);
                let matches =
                    title.to_lowercase().contains(&needle) || url.to_lowercase().contains(&needle);
                matches.then(|| library::Suggestion {
                    url,
                    title,
                    detail: text(Text::SuggestSwitchToTab).to_string(),
                    kind: SuggestionKind::OpenTab,
                    ..library::Suggestion::default()
                })
            })
            .collect()
    }

    /// Menu commands matching what was typed, as suggestions.
    ///
    /// Addresses match no commands. The enabled menu commands are read
    /// from the menu bar once per editing session (walking every menu on
    /// each key press was the slow part) and forgotten when the
    /// suggestions close.
    pub(super) fn command_suggestions(&self, typed: &str) -> Vec<library::Suggestion> {
        if address_input::looks_like_address(typed) {
            return Vec::new();
        }
        let mut cache = self.ivars().command_entries.borrow_mut();
        let entries = cache.get_or_insert_with(|| {
            crate::app::menu_shortcuts::entries(self.mtm())
                .into_iter()
                .filter(|entry| entry.enabled)
                .collect()
        });
        let matches = if typed.is_empty() {
            // Nothing typed yet: everyday commands instead of an empty list.
            let commands: Vec<String> = entries.iter().map(|entry| entry.command.clone()).collect();
            crate::model::command_palette::starting_commands(&commands)
        } else {
            let titles: Vec<String> = entries.iter().map(|entry| entry.title.clone()).collect();
            crate::model::command_palette::best_matches(typed, &titles)
        };
        matches
            .into_iter()
            .map(|index| {
                let entry = &entries[index];
                library::Suggestion {
                    title: entry.title.clone(),
                    detail: entry.menu.clone(),
                    keys: entry.current.as_ref().map(|shortcut| shortcut.display()),
                    command: Some(entry.command.clone()),
                    kind: SuggestionKind::Command,
                    ..library::Suggestion::default()
                }
            })
            .collect()
    }

    /// A suggestion was chosen: a page opens, a command runs (with the
    /// address field put back and the page focused, so the command acts
    /// on the window as a menu would).
    pub(super) fn choose_suggestion(&self, item: &library::Suggestion) {
        if item.kind == SuggestionKind::OpenTab {
            self.switch_to_open_tab(&item.url);
            return;
        }
        let Some(command) = &item.command else {
            self.open_from_address_field(&item.url);
            return;
        };
        self.hide_suggestions();
        self.close_address_palette();
        self.refresh_address_field();
        if let (Some(window), Some(web_view)) =
            (self.ivars().window.get(), self.selected_web_view())
        {
            window.makeFirstResponder(Some(&web_view));
        }
        crate::app::menu_shortcuts::perform(command, self.mtm());
    }

    /// "Switch to Tab": leaves the address bar and shows the open tab
    /// showing `url`.
    fn switch_to_open_tab(&self, url: &str) {
        self.hide_suggestions();
        self.close_address_palette();
        let tabs: Vec<Retained<WKWebView>> = self.ivars().tabs.borrow().iter().cloned().collect();
        let tab = tabs.into_iter().find(|tab| {
            self.page_url(tab)
                .and_then(|address| address.absoluteString())
                .is_some_and(|address| address.to_string() == url)
        });
        match tab {
            Some(tab) => self.select_web_view(&tab),
            None => self.refresh_address_field(),
        }
    }

    /// ⌘↩ in the address field: opens the chosen row (or what was typed)
    /// in a new tab and leaves the current page as it is.
    fn open_chosen_in_new_tab(&self, url: &str) {
        crate::services::crash_journal::note(format!(
            "address submitted in a new tab (cmd-return): {}",
            self.journal_address_target(url)
        ));
        self.hide_suggestions();
        self.close_address_palette();
        self.refresh_address_field();
        self.open_new_tab(Some(url));
        // Leave the field as ↩ does; with the field still first responder
        // the floating bar stayed open over the new tab until Esc.
        if let (Some(window), Some(web_view)) =
            (self.ivars().window.get(), self.selected_web_view())
        {
            window.makeFirstResponder(Some(&web_view));
        }
    }

    /// How the crash journal names what the address field is about to
    /// open (decision 71): the host for an address, "search" or the
    /// search shortcut for a search, never the typed words. Read before
    /// the field changes.
    fn journal_address_target(&self, url: &str) -> String {
        use crate::services::crash_journal::{self, AddressKind};
        let typed = self
            .ivars()
            .address_field
            .get()
            .map(|field| field.stringValue().to_string())
            .unwrap_or_default();
        let kind = if address_input::looks_like_address(&typed) {
            AddressKind::Address
        } else {
            let plan = self.search_engines().plan(&typed);
            match plan.shortcut {
                _ if plan.url != url => AddressKind::Address,
                Some(used) => AddressKind::Shortcut(used.trigger),
                None => AddressKind::Search,
            }
        };
        crash_journal::address_target(&kind, url, self.is_private())
    }

    /// Takes the suggestion list away, wherever it is shown, and forgets
    /// the menu commands read for this editing session.
    pub(super) fn hide_suggestions(&self) {
        self.ivars().command_entries.borrow_mut().take();
        let ivars = self.ivars();
        if let Some(suggestions) = ivars.suggestions.borrow_mut().as_mut() {
            suggestions.hide(ivars.address_palette.get());
        }
    }

    /// A key command from the address field's editor while suggestions
    /// are listed: ↑ and ↓ move the highlight, ↩ opens the highlighted
    /// row (⌘↩ in a new tab) and Esc closes the list. Returns whether the
    /// command was handled; with no list showing, the field handles it.
    pub(super) fn handle_address_field_command(&self, command: Sel) -> bool {
        let visible = self
            .ivars()
            .suggestions
            .borrow()
            .as_ref()
            .is_some_and(|list| list.is_visible());
        if !visible {
            return false;
        }
        if command == sel!(moveDown:) || command == sel!(moveUp:) {
            let step = if command == sel!(moveDown:) { 1 } else { -1 };
            if let Some(suggestions) = self.ivars().suggestions.borrow_mut().as_mut() {
                suggestions.move_selection(step);
            }
            return true;
        }
        if command == sel!(insertNewline:) {
            let chosen = self
                .ivars()
                .suggestions
                .borrow()
                .as_ref()
                .and_then(|list| list.selected().cloned());
            let Some(item) = chosen else {
                return false;
            };
            let command_held = NSApplication::sharedApplication(self.mtm())
                .currentEvent()
                .is_some_and(|event| {
                    event
                        .modifierFlags()
                        .contains(NSEventModifierFlags::Command)
                });
            if command_held && item.command.is_none() && item.kind != SuggestionKind::OpenTab {
                self.open_chosen_in_new_tab(&item.url);
            } else {
                self.choose_suggestion(&item);
            }
            return true;
        }
        if command == sel!(cancelOperation:) {
            self.hide_suggestions();
            return true;
        }
        false
    }

    /// ⌘L and new tabs: opens the floating address bar and gives it the
    /// full address, selected, so typing replaces it.
    pub(super) fn focus_address(&self) {
        self.open_address_palette();
        if let (Some(window), Some(field)) =
            (self.ivars().window.get(), self.ivars().address_field.get())
        {
            if let Some(address_field) = field.downcast_ref::<address_field::AddressField>() {
                address_field.show_full_form();
            }
            window.makeFirstResponder(Some(field));
            unsafe { field.selectText(None) };
        }
    }

    // MARK: Floating address bar
    /// Moves the address field into the floating address bar over the
    /// page (decision 55); nothing happens when it is open already.
    pub(super) fn open_address_palette(&self) {
        let ivars = self.ivars();
        let (Some(palette), Some(container), Some(field)) = (
            ivars.address_palette.get(),
            ivars.address_container.get(),
            ivars.address_field.get(),
        ) else {
            return;
        };
        if palette.is_open() {
            return;
        }
        crate::services::crash_journal::note("address palette opened");
        // One floating thing at a time: the palette would open under an
        // open panel's click catcher.
        self.dismiss_panel();
        for constraint in ivars.address_width_constraints.get().into_iter().flatten() {
            constraint.setActive(false);
        }
        palette.open(container);
        self.refresh_sidebar_address_slot();
        field.setFont(Some(&controls::font(
            address_palette::FLOATING_FONT_SIZE,
            Weight::Regular,
        )));
        field.setAlignment(objc2_app_kit::NSTextAlignment::Natural);
    }

    /// Shows the empty field shape that keeps the address field's place
    /// in the sidebar exactly while the field floats in the palette and
    /// the sidebar has an address row on screen: the icon rail has none,
    /// and the library stands in its place.
    pub(super) fn refresh_sidebar_address_slot(&self) {
        let ivars = self.ivars();
        let Some(sidebar) = ivars.sidebar.get() else {
            return;
        };
        let floating = ivars
            .address_palette
            .get()
            .is_some_and(|palette| palette.is_open());
        let shown = floating && !sidebar.rail.get() && !self.is_library_open();
        sidebar.controls.address_slot.setHidden(!shown);
    }

    /// Puts the address field back in the toolbar or sidebar after it
    /// floated. Called when editing ends.
    pub(super) fn close_address_palette(&self) {
        let ivars = self.ivars();
        let (Some(palette), Some(container), Some(field)) = (
            ivars.address_palette.get(),
            ivars.address_container.get(),
            ivars.address_field.get(),
        ) else {
            return;
        };
        if !palette.is_open() {
            return;
        }
        crate::services::crash_journal::note("address palette closed");
        palette.close();
        self.refresh_sidebar_address_slot();
        container.removeFromSuperview();
        field.setFont(Some(&controls::font(type_size::BODY, Weight::Regular)));
        match ivars.layout.get() {
            TabLayout::Sidebar => {
                if let Some(sidebar) = ivars.sidebar.get() {
                    sidebar
                        .controls
                        .address_row
                        .insertArrangedSubview_atIndex(container, 0);
                }
            }
            TabLayout::Top => {
                // Handing the view back to the existing toolbar item leaves
                // it blank; rebuilding the toolbar places it as at first.
                container.setTranslatesAutoresizingMaskIntoConstraints(true);
                self.apply_layout(TabLayout::Top);
            }
        }
        self.refresh_address_field();
    }

    // MARK: Compact mode
    /// Slides the floating sidebar in (compact mode) and lines its
    /// navigation row up with the window buttons.
    pub(super) fn reveal_floating_sidebar(&self) {
        if let (Some(window_layout), Some(window)) =
            (self.ivars().window_layout.get(), self.ivars().window.get())
        {
            window_layout.reveal_floating(window);
        }
        self.align_navigation_row();
    }

    /// Puts the sidebar's navigation row on the window buttons' centre
    /// line, a fixed gap right of the zoom button (decision 43), measured
    /// from the real buttons so it holds whatever size macOS gives them.
    pub(super) fn align_navigation_row(&self) {
        const GAP_AFTER_WINDOW_BUTTONS: f64 = 12.0;
        let ivars = self.ivars();
        let (Some(window), Some(sidebar)) = (ivars.window.get(), ivars.sidebar.get()) else {
            return;
        };
        let Some(zoom) = window.standardWindowButton(objc2_app_kit::NSWindowButton::ZoomButton)
        else {
            return;
        };
        sidebar.root.layoutSubtreeIfNeeded();
        let in_window = zoom.convertRect_toView(zoom.bounds(), None);
        let in_sidebar = sidebar.root.convertRect_fromView(in_window, None);
        let centre_from_top = if sidebar.root.isFlipped() {
            in_sidebar.origin.y + in_sidebar.size.height / 2.0
        } else {
            sidebar.root.bounds().size.height - (in_sidebar.origin.y + in_sidebar.size.height / 2.0)
        };
        let leading = in_sidebar.origin.x + in_sidebar.size.width + GAP_AFTER_WINDOW_BUTTONS;
        // Sensible bounds, in case the buttons are hidden or not laid out.
        if (4.0..40.0).contains(&centre_from_top) && (40.0..140.0).contains(&leading) {
            sidebar
                .navigation_centre
                .setConstant(centre_from_top.round());
            sidebar.navigation_leading.setConstant(leading.round());
        }
    }

    /// Esc in the floating address bar, or in the address field of the
    /// floating sidebar (compact mode), with no suggestions open: gives the
    /// page the focus, which ends editing, puts the field back and lets the
    /// sidebar slide out.
    pub(super) fn leave_floating_address_field(&self, command: Sel) -> bool {
        let ivars = self.ivars();
        let floating = ivars
            .window_layout
            .get()
            .is_some_and(|layout| layout.is_floating())
            || ivars
                .address_palette
                .get()
                .is_some_and(|palette| palette.is_open());
        if command != sel!(cancelOperation:) || !floating {
            return false;
        }
        if let (Some(window), Some(web_view)) = (ivars.window.get(), self.selected_web_view()) {
            window.makeFirstResponder(Some(&web_view));
        }
        true
    }

    /// Slides the floating sidebar out, unless the address field is being
    /// edited or the pointer is still over the sidebar.
    pub(super) fn conceal_floating_sidebar_when_idle(&self) {
        let ivars = self.ivars();
        let (Some(window_layout), Some(window)) = (ivars.window_layout.get(), ivars.window.get())
        else {
            return;
        };
        let editing = ivars
            .address_field
            .get()
            .is_some_and(|field| field.currentEditor().is_some());
        if !editing && !window_layout.pointer_is_over_sidebar(window) {
            window_layout.conceal_floating(window);
        }
    }

    /// Shows the selected tab's address in the field and brings the
    /// shield in line with it. While the field is being edited neither
    /// is touched.
    pub(super) fn refresh_address_field(&self) {
        if self.refresh_address_text() {
            self.refresh_address_shield();
        }
    }

    /// The address part of `refresh_address_field`, for `refresh_now`,
    /// which refreshes the shield itself. Returns whether the text was
    /// set (it is left alone while the user types in the field).
    pub(super) fn refresh_address_text(&self) -> bool {
        let Some(field) = self.ivars().address_field.get() else {
            return false;
        };
        // The same words in every window: a private window is marked by
        // its colours and its "Private" label (decision 55), and the
        // prefix it used to have here did not fit the sidebar's field.
        field.setPlaceholderString(Some(&NSString::from_str(text(Text::AddressPlaceholder))));
        // Do not overwrite text the user is in the middle of typing.
        if field.currentEditor().is_some() {
            return false;
        }
        let selected = self.selected_web_view();
        let address = selected
            .as_ref()
            .and_then(|web_view| unsafe { web_view.URL() })
            .filter(|url| !internal_pages::is_start_page(url))
            .and_then(|url| url.absoluteString())
            .map(|address| address.to_string())
            .or_else(|| selected.as_deref().and_then(Self::held_address))
            .unwrap_or_default();
        match field.downcast_ref::<address_field::AddressField>() {
            Some(address_field) => address_field.set_address(&address),
            None => field.setStringValue(&NSString::from_str(&address)),
        }
        true
    }

    /// The shield badge in the address field: the protection state's
    /// symbol and its menu.
    pub(super) fn refresh_address_shield(&self) {
        let Some(shield) = self.ivars().address_shield.get() else {
            return;
        };
        let status = self.protection_status();
        if let Some(field) = self
            .ivars()
            .address_field
            .get()
            .and_then(|field| field.downcast_ref::<address_field::AddressField>())
        {
            // Web pages only: the new tab page has no shield to show.
            let on_web_page = self
                .selected_web_view()
                .is_some_and(|web_view| web_page_url(&web_view).is_some());
            field.set_badge_wanted(on_web_page);
        }
        let look = toolbar::protection_look(&status, self, self.mtm());
        design::controls::set_symbol(shield, look.symbol, symbol_size::LARGE, text(look.headline));
        // SAFETY: the menu is a plain NSMenu owned by the button from now on.
        unsafe { shield.setMenu(Some(&look.menu)) };
    }
}
