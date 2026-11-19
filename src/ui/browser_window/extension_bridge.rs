//! The window's side of web extensions: toolbar buttons and their action
//! state, tab events, and tabs or windows that extensions open or change
//! (pinned, muted, zoomed). ADR 0009 and ADR 0044.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use super::*;
use crate::ui::extensions::ExtensionTabRequest;
use objc2_web_kit::{WKWebExtensionTabChangedProperties, WKWebExtensionWindowState};

impl BrowserWindowController {
    // MARK: Web extensions
    /// The loaded extensions whose buttons this window shows; none in a
    /// private window, where extensions do not run.
    pub(super) fn extension_ids(&self) -> Vec<String> {
        if self.ivars().mode == BrowsingMode::Private {
            return Vec::new();
        }
        extensions::loaded()
            .into_iter()
            .map(|extension| extension.id)
            .collect()
    }

    /// A toolbar item holding the extension's button.
    pub(super) fn make_extension_item(
        &self,
        identifier: &NSString,
        id: &str,
    ) -> Option<Retained<NSToolbarItem>> {
        let button = self.make_extension_button(id)?;
        let item =
            NSToolbarItem::initWithItemIdentifier(NSToolbarItem::alloc(self.mtm()), identifier);
        if let Some(name) = button.toolTip() {
            item.setLabel(&name);
        }
        item.setView(Some(&button));
        Some(item)
    }

    /// A button showing the extension's action for the selected tab,
    /// remembered so its popup can open under it and its state can follow
    /// the action. Its right click opens the extension's button menu.
    pub(super) fn make_extension_button(&self, id: &str) -> Option<Retained<NSButton>> {
        let mtm = self.mtm();
        let extension = extensions::loaded()
            .into_iter()
            .find(|extension| extension.id == id)?;
        let fallback = extension_fallback_icon(extension.icon.as_deref())?;
        // A button that opens its menu on a right click (`actions`).
        let button: Retained<NSButton> =
            Retained::into_super(extensions::actions::ExtensionButton::new(
                &fallback,
                self,
                sel!(extensionActionClicked:),
                mtm,
            ));
        button.setToolTip(Some(&NSString::from_str(&extension.name)));
        button.setIdentifier(Some(&NSString::from_str(id)));
        objc2_app_kit::NSAccessibility::setAccessibilityLabel(
            &*button,
            Some(&NSString::from_str(&extension.name)),
        );
        unsafe { button.setMenu(Some(&extensions::actions::make_button_menu(id, mtm))) };
        self.ivars()
            .extension_buttons
            .borrow_mut()
            .insert(id.to_string(), button.clone());
        self.refresh_extension_button(id, &button);
        Some(button)
    }

    /// Puts each extension's action for the selected tab on its button:
    /// an action changed, or another tab was selected (per-tab actions).
    pub fn refresh_extension_buttons(&self) {
        let buttons: Vec<(String, Retained<NSButton>)> = self
            .ivars()
            .extension_buttons
            .borrow()
            .iter()
            .map(|(id, button)| (id.clone(), button.clone()))
            .collect();
        for (id, button) in buttons {
            self.refresh_extension_button(&id, &button);
        }
    }

    /// Puts extension `id`'s action for the selected tab on `button` and
    /// fills its menu again.
    fn refresh_extension_button(&self, id: &str, button: &NSButton) {
        let Some(extension) = extensions::loaded()
            .into_iter()
            .find(|extension| extension.id == id)
        else {
            return;
        };
        let selected = self.selected_web_view();
        let (Some(state), Some(fallback)) = (
            extensions::action_state(id, selected.as_deref(), self),
            extension_fallback_icon(extension.icon.as_deref()),
        ) else {
            return;
        };
        extensions::actions::apply(button, &state, &extension.name, &fallback, self.mtm());
        if let Some(menu) = button.menu() {
            extensions::actions::fill_button_menu(&menu);
        }
    }

    /// The toolbar button of extension `id`, to show its popup under.
    pub fn extension_button(&self, id: &str) -> Option<Retained<NSButton>> {
        self.ivars().extension_buttons.borrow().get(id).cloned()
    }

    /// The standard window whose button for extension `id` owns `menu`.
    pub fn window_with_extension_menu(
        id: &str,
        menu: &objc2_app_kit::NSMenu,
    ) -> Option<Retained<Self>> {
        Self::standard_windows().into_iter().find(|window| {
            window
                .extension_button(id)
                .and_then(|button| button.menu())
                .is_some_and(|own| ptr::eq(&*own, menu))
        })
    }

    /// The standard browser window that is the key window, if one is:
    /// extension shortcuts only run there (`extensions::commands`).
    pub fn key_standard_window() -> Option<Retained<Self>> {
        Self::standard_windows().into_iter().find(|controller| {
            controller
                .ivars()
                .window
                .get()
                .is_some_and(|window| window.isKeyWindow())
        })
    }

    /// Tells extensions a tab opened; private windows report nothing.
    pub(super) fn report_tab_opened(&self, web_view: &WKWebView) {
        if self.ivars().mode == BrowsingMode::Standard {
            extensions::tab_opened(web_view, self);
        }
    }

    /// Tells extensions something about a tab changed; private windows
    /// report nothing.
    pub(super) fn report_tab_changed(&self, web_view: &WKWebView) {
        if self.ivars().mode == BrowsingMode::Standard {
            extensions::tab_changed(web_view, self);
        }
    }

    /// Pinned, muted or audible changed for `web_view`.
    pub(super) fn report_tab_state(
        &self,
        web_view: &WKWebView,
        changed: WKWebExtensionTabChangedProperties,
    ) {
        if self.ivars().mode == BrowsingMode::Standard {
            extensions::tab_state_changed(web_view, self, changed);
        }
    }

    /// The tab now at `to` was at `from` before it moved.
    pub(super) fn report_tab_moved(&self, from: usize, to: usize) {
        if from == to || self.ivars().mode != BrowsingMode::Standard {
            return;
        }
        if let Some(web_view) = self.ivars().tabs.borrow().get(to).cloned() {
            extensions::tab_moved(&web_view, self, from);
        }
    }

    // MARK: Tab state extensions read and change

    /// `tabs.Tab.pinned`.
    pub fn is_web_view_pinned(&self, web_view: &WKWebView) -> bool {
        self.index_of_web_view(web_view)
            .is_some_and(|index| self.ivars().tabs.borrow().is_pinned(index))
    }

    /// `tabs.update({pinned})`: pins or unpins like the tab's menu does.
    pub fn set_web_view_pinned(&self, web_view: &WKWebView, pinned: bool) {
        if let Some(index) = self.index_of_web_view(web_view)
            && self.ivars().tabs.borrow().is_pinned(index) != pinned
        {
            self.toggle_pinned(index);
        }
    }

    /// `tabs.Tab.mutedInfo.muted`: the tab's speaker is off.
    pub fn is_web_view_muted(&self, web_view: &WKWebView) -> bool {
        self.ivars().tab_audio.borrow().is_muted(page_key(web_view))
    }

    /// `tabs.update({muted})`: mutes or unmutes like the speaker does.
    pub fn set_web_view_muted(&self, web_view: &WKWebView, muted: bool) {
        if self.is_web_view_muted(web_view) == muted {
            return;
        }
        if let Some(index) = self.index_of_web_view(web_view) {
            self.toggle_muted(index);
        }
    }

    /// Whether a frame of the tab said it plays sound (muted or not).
    pub fn is_web_view_audible(&self, web_view: &WKWebView) -> bool {
        !self
            .ivars()
            .tab_audio
            .borrow()
            .audible_frames(page_key(web_view))
            .is_empty()
    }

    // MARK: Tabs and windows extensions open

    /// An extension opens a tab (`tabs.create`, `tabs.duplicate`, an
    /// options page): in the window it names, or the front standard
    /// window (a new one when there is none). The tab is selected only
    /// when `request.active` is set; the previous selection stays
    /// otherwise. The page starts loading before the tab is shown, so the
    /// address palette never opens over an extension's page as it does
    /// for an empty new tab.
    pub fn open_tab_for_extension(
        request: ExtensionTabRequest<'_>,
        mtm: MainThreadMarker,
    ) -> Option<Retained<extensions::ExtensionTab>> {
        let window = match request.window.clone().or_else(Self::front_standard_window) {
            Some(window) => window,
            None => {
                Self::open(BrowsingMode::Standard, &[], mtm);
                Self::front_standard_window()?
            }
        };
        let tab = window.add_extension_tab(&request);
        Some(extensions::tab_for(&tab, &window))
    }

    /// Adds, loads and places the tab `request` describes; see
    /// [`Self::open_tab_for_extension`].
    fn add_extension_tab(&self, request: &ExtensionTabRequest<'_>) -> Retained<WKWebView> {
        // Extensions never open wong's own pages (decision 53d).
        let address = request
            .address
            .filter(|address| !internal_pages::is_internal_address(address));
        let tab = match (address, request.extension_page) {
            (Some(_), Some(configuration)) => self.make_tab(Some(configuration)),
            _ => self.make_tab(None),
        };
        let end = self.ivars().tabs.borrow().len();
        let index = self.ivars().tabs.borrow_mut().insert_at(
            request.index.unwrap_or(end),
            tab.clone(),
            request.active,
        );
        self.report_tab_opened(&tab);
        match address.and_then(|address| NSURL::URLWithString(&NSString::from_str(address))) {
            // A page asked for by the extension, not by the user.
            Some(url) => load_url(&tab, &url),
            None => {
                if let Some(start) =
                    NSURL::URLWithString(&NSString::from_str(internal_pages::START_URL))
                {
                    self.load_on_wongs_behalf(&tab, &start);
                }
            }
        }
        if request.pinned {
            self.toggle_pinned(index);
        }
        if request.muted {
            self.set_web_view_muted(&tab, true);
        }
        if request.active {
            self.show_selected_tab();
        } else {
            self.schedule_refresh();
        }
        tab
    }

    /// A new standard window for an extension (`windows.create`), with one
    /// tab per address, or the new tab page when there are none. Addresses
    /// are loaded as given (they may be the extension's own pages), not
    /// resolved like typed text.
    pub fn open_window_for_extension(
        addresses: &[String],
        configuration_for: impl Fn(&str) -> Option<Retained<WKWebViewConfiguration>>,
        mtm: MainThreadMarker,
    ) -> Retained<Self> {
        Self::open(BrowsingMode::Standard, &[], mtm);
        let window = OPEN_WINDOWS
            .with_borrow(|windows| windows.last().cloned())
            .expect("a window was just opened");
        // Extensions never open wong's own pages (decision 53d).
        let addresses: Vec<&String> = addresses
            .iter()
            .filter(|address| !internal_pages::is_internal_address(address))
            .collect();
        if !addresses.is_empty() {
            for address in addresses {
                let configuration = configuration_for(address);
                window.add_extension_tab(&ExtensionTabRequest {
                    address: Some(address),
                    extension_page: configuration.as_deref(),
                    window: None,
                    index: None,
                    active: true,
                    pinned: false,
                    muted: false,
                });
            }
            // Drop the new tab page the window opened with.
            window.close_tab_at(0);
            window.ivars().tabs.borrow_mut().select(0);
            window.show_selected_tab();
        }
        window
    }
}

impl BrowserWindowController {
    // MARK: Window state for extensions

    /// `windows.Window.state`, read from the window.
    pub(super) fn current_extension_window_state(&self) -> WKWebExtensionWindowState {
        let Some(window) = self.ivars().window.get() else {
            return WKWebExtensionWindowState::Normal;
        };
        window_state(
            window.isMiniaturized(),
            window.styleMask().contains(NSWindowStyleMask::FullScreen),
            window.isZoomed(),
        )
    }

    /// `windows.update({state})`: leaves the current state first (a full
    /// screen window cannot be minimised), then enters the new one.
    pub(super) fn set_extension_window_state(&self, state: WKWebExtensionWindowState) {
        let Some(window) = self.ivars().window.get() else {
            return;
        };
        let current = self.current_extension_window_state();
        if current == state {
            return;
        }
        match current {
            WKWebExtensionWindowState::Minimized => window.deminiaturize(None),
            WKWebExtensionWindowState::Fullscreen => window.toggleFullScreen(None),
            WKWebExtensionWindowState::Maximized => window.zoom(None),
            _ => {}
        }
        match state {
            WKWebExtensionWindowState::Minimized => window.miniaturize(None),
            WKWebExtensionWindowState::Fullscreen => window.toggleFullScreen(None),
            WKWebExtensionWindowState::Maximized => window.zoom(None),
            _ => {}
        }
    }
}

/// The state an extension sees for a window: minimised before full
/// screen before zoomed ("maximized"), as only one can be reported.
fn window_state(minimized: bool, full_screen: bool, zoomed: bool) -> WKWebExtensionWindowState {
    if minimized {
        WKWebExtensionWindowState::Minimized
    } else if full_screen {
        WKWebExtensionWindowState::Fullscreen
    } else if zoomed {
        WKWebExtensionWindowState::Maximized
    } else {
        WKWebExtensionWindowState::Normal
    }
}

/// What an extension's button shows when its action has no icon: the
/// extension's own icon, or the puzzle piece.
fn extension_fallback_icon(icon: Option<&NSImage>) -> Option<Retained<NSImage>> {
    icon.map(|icon| icon.retain()).or_else(|| {
        NSImage::imageWithSystemSymbolName_accessibilityDescription(
            &NSString::from_str("puzzlepiece.extension"),
            None,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_window_state_is_reported_in_a_fixed_order() {
        assert_eq!(
            window_state(false, false, false),
            WKWebExtensionWindowState::Normal
        );
        assert_eq!(
            window_state(false, false, true),
            WKWebExtensionWindowState::Maximized
        );
        assert_eq!(
            window_state(false, true, true),
            WKWebExtensionWindowState::Fullscreen
        );
        assert_eq!(
            window_state(true, true, true),
            WKWebExtensionWindowState::Minimized
        );
    }
}
