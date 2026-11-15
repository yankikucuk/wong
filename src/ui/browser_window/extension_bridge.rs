//! The window's side of web extensions: toolbar buttons, tab events and
//! tabs or windows that extensions open.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use super::*;

impl BrowserWindowController {
    // MARK: Web extensions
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

    /// A button showing the extension's icon, remembered so its popup can
    /// open under it.
    pub(super) fn make_extension_button(&self, id: &str) -> Option<Retained<NSButton>> {
        let mtm = self.mtm();
        let extension = extensions::loaded()
            .into_iter()
            .find(|extension| extension.id == id)?;
        let image = extension.icon.or_else(|| {
            NSImage::imageWithSystemSymbolName_accessibilityDescription(
                &NSString::from_str("puzzlepiece.extension"),
                None,
            )
        })?;
        let button = unsafe {
            NSButton::buttonWithImage_target_action(
                &image,
                Some(self),
                Some(sel!(extensionActionClicked:)),
                mtm,
            )
        };
        button.setBordered(false);
        button.setToolTip(Some(&NSString::from_str(&extension.name)));
        button.setIdentifier(Some(&NSString::from_str(id)));
        objc2_app_kit::NSAccessibility::setAccessibilityLabel(
            &*button,
            Some(&NSString::from_str(&extension.name)),
        );
        self.ivars()
            .extension_buttons
            .borrow_mut()
            .insert(id.to_string(), button.clone());
        Some(button)
    }

    /// The toolbar button of extension `id`, to show its popup under.
    pub fn extension_button(&self, id: &str) -> Option<Retained<NSButton>> {
        self.ivars().extension_buttons.borrow().get(id).cloned()
    }

    pub(super) fn report_tab_opened(&self, web_view: &WKWebView) {
        if self.ivars().mode == BrowsingMode::Standard {
            extensions::tab_opened(web_view, self);
        }
    }

    pub(super) fn report_tab_changed(&self, web_view: &WKWebView) {
        if self.ivars().mode == BrowsingMode::Standard {
            extensions::tab_changed(web_view, self);
        }
    }

    /// An extension opens a tab: in the front standard window, or a new one.
    /// `extension_page` is the extension's own web view configuration when
    /// `address` is one of its `webkit-extension://` pages: WebKit only
    /// loads those in web views made from it (they stay blank otherwise).
    pub fn open_tab_for_extension(
        address: Option<&str>,
        extension_page: Option<&WKWebViewConfiguration>,
        mtm: MainThreadMarker,
    ) -> Option<Retained<extensions::ExtensionTab>> {
        let window = match Self::front_standard_window() {
            Some(window) => window,
            None => {
                Self::open(BrowsingMode::Standard, &[], mtm);
                Self::front_standard_window()?
            }
        };
        // Extensions never open wong's own pages (decision 53d).
        let address = address.filter(|address| !internal_pages::is_internal_address(address));
        match (address, extension_page) {
            (Some(address), Some(configuration)) => {
                window.open_tab_with_configuration(address, configuration)
            }
            _ => window.open_new_tab(address),
        }
        let web_view = window.selected_web_view()?;
        Some(extensions::tab_for(&web_view, &window))
    }

    /// A new selected tab built from `configuration` (an extension's page).
    pub(super) fn open_tab_with_configuration(
        &self,
        address: &str,
        configuration: &WKWebViewConfiguration,
    ) {
        let tab = self.make_tab(Some(configuration));
        self.ivars().tabs.borrow_mut().push_and_select(tab.clone());
        self.report_tab_opened(&tab);
        self.show_selected_tab();
        self.load_in_selected_tab(address);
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
                match configuration_for(address) {
                    Some(configuration) => {
                        window.open_tab_with_configuration(address, &configuration)
                    }
                    None => window.open_new_tab(Some(address)),
                }
            }
            // Drop the new tab page the window opened with.
            window.close_tab_at(0);
            window.ivars().tabs.borrow_mut().select(0);
            window.show_selected_tab();
        }
        window
    }
}
