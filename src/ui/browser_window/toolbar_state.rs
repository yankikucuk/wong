//! Toolbar items and the sidebar controls, and keeping them current.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use super::*;

impl BrowserWindowController {
    /// Whether this window's downloads list has anything: the top
    /// layout's toolbar shows its downloads button only then.
    pub(super) fn shows_downloads(&self) -> bool {
        !downloads::summaries(self.download_list(), self.mtm()).is_empty()
    }

    /// Called by the download manager after every change and while files
    /// download. Rebuilds the toolbar when its downloads button has to
    /// appear or disappear, and refills an open downloads panel.
    pub fn downloads_did_change() {
        let windows = OPEN_WINDOWS.with_borrow(|windows| windows.clone());
        for controller in windows {
            // Only an open Downloads section shows downloads; History and
            // Bookmarks would be rebuilt twice a second for nothing.
            if controller.library_shows_downloads() {
                controller.refresh_library();
            }
            // The sidebar's downloads button is always there; the toolbar
            // of the top layout has one only while downloads exist.
            let toolbar_is_stale = controller.ivars().layout.get() == TabLayout::Top
                && controller.ivars().downloads_item.borrow().is_some()
                    != controller.shows_downloads();
            if toolbar_is_stale {
                // A fresh toolbar: its delegate recreates the button if
                // needed.
                controller.apply_layout(TabLayout::Top);
            }
            controller.refresh_downloads_panel();
        }
    }

    /// Drops the kept references to the reload, reader and downloads
    /// toolbar items. Called whenever the toolbar is replaced or removed:
    /// the old items are no longer on screen, so updating them (the reload
    /// symbol, the reader state) would change nothing the user sees, and a
    /// leftover downloads item would make `downloads_did_change` believe the
    /// toolbar still has its button. A new toolbar's delegate calls
    /// `make_toolbar_item`, which keeps the new items again.
    pub(super) fn forget_toolbar_items(&self) {
        let ivars = self.ivars();
        *ivars.reload_item.borrow_mut() = None;
        *ivars.reader_item.borrow_mut() = None;
        *ivars.downloads_item.borrow_mut() = None;
    }

    /// Creates toolbar items for the toolbar delegate. The protection item is
    /// kept so `refresh_now` can update its symbol and menu.
    pub(super) fn make_toolbar_item(
        &self,
        identifier: &NSString,
    ) -> Option<Retained<NSToolbarItem>> {
        let name = identifier.to_string();
        if let Some(id) = name.strip_prefix(extensions::TOOLBAR_IDENTIFIER_PREFIX) {
            return self.make_extension_item(identifier, id);
        }
        if name == toolbar::RELOAD {
            let item = toolbar::make_item(identifier, self, None, self.mtm())?;
            *self.ivars().reload_item.borrow_mut() = Some(item.clone());
            return Some(item);
        }
        if name == toolbar::READER {
            let item = toolbar::make_item(identifier, self, None, self.mtm())?;
            *self.ivars().reader_item.borrow_mut() = Some(item.clone());
            self.refresh_reader_item();
            return Some(item);
        }
        if name == toolbar::DOWNLOADS {
            let item = toolbar::make_downloads_item(identifier, self, self.mtm());
            *self.ivars().downloads_item.borrow_mut() = Some(item.clone());
            return Some(item);
        }
        let address_view = self
            .ivars()
            .address_container
            .get()
            .map(|container| &***container);
        toolbar::make_item(identifier, self, address_view, self.mtm())
    }

    // MARK: Sidebar controls (single toolbar)
    /// Puts the address field into the sidebar's address row and refills
    /// the footer's leading end (the library button, then extensions).
    pub(super) fn install_sidebar_controls(&self) {
        let ivars = self.ivars();
        let (Some(sidebar), Some(container)) = (ivars.sidebar.get(), ivars.address_container.get())
        else {
            return;
        };
        let controls = &sidebar.controls;
        controls
            .address_row
            .insertArrangedSubview_atIndex(container, 0);
        // The field takes the room the two buttons leave.
        container.setContentHuggingPriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityDefaultLow,
            objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
        );

        // Everything after the library button is an extension's button.
        for view in controls.accessory_row.arrangedSubviews().iter().skip(1) {
            controls.accessory_row.removeArrangedSubview(&view);
            view.removeFromSuperview();
        }
        ivars.extension_buttons.borrow_mut().clear();
        // Where a download's symbol flies to (`download_animation`).
        *ivars.sidebar_downloads_button.borrow_mut() = Some(controls.downloads.clone());
        for id in self.extension_ids() {
            if let Some(button) = self.make_extension_button(&id) {
                controls.accessory_row.addArrangedSubview(&button);
            }
        }
    }

    /// Whether back and forward of the top layout's toolbar can act
    /// right now (their items have views, which AppKit does not
    /// validate).
    fn refresh_toolbar_navigation(&self) {
        let Some(toolbar) = self
            .ivars()
            .window
            .get()
            .and_then(|window| window.toolbar())
        else {
            return;
        };
        for (identifier, action) in [
            (toolbar::BACK, sel!(goBack:)),
            (toolbar::FORWARD, sel!(goForward:)),
        ] {
            toolbar::set_navigation_available(&toolbar, identifier, self.can_perform(Some(action)));
        }
    }

    /// Symbols, labels, menus and enabled state of the navigation
    /// buttons: the toolbar's back and forward with tabs on top, the
    /// sidebar's buttons (which mirror the toolbar items) otherwise.
    pub(super) fn refresh_sidebar_controls(&self) {
        let ivars = self.ivars();
        if ivars.layout.get() != TabLayout::Sidebar {
            self.refresh_toolbar_navigation();
            return;
        }
        let Some(sidebar) = ivars.sidebar.get() else {
            return;
        };
        let controls = &sidebar.controls;

        design::controls::set_symbol(
            &controls.back,
            "chevron.left",
            symbol_size::LARGE,
            text(Text::ToolbarBack),
        );
        design::controls::set_symbol(
            &controls.forward,
            "chevron.right",
            symbol_size::LARGE,
            text(Text::ToolbarForward),
        );
        let (symbol, label, action) = reload_look(self.selected_is_loading());
        design::controls::set_symbol(&controls.reload, symbol, symbol_size::LARGE, text(label));
        unsafe { controls.reload.setAction(Some(action)) };
        let (symbol, label) = reader_look(self.selected_shows_reader());
        design::controls::set_symbol(&controls.reader, symbol, symbol_size::LARGE, text(label));
        // The footer's buttons keep their symbols; their labels follow
        // the interface language. The library button is the way back to
        // the tabs while the library is open, and says so.
        let (library_symbol, library_label, library_tint) = if self.is_library_open() {
            (
                "books.vertical.fill",
                Text::LibraryBackToTabs,
                design::colors::TEXT_PRIMARY,
            )
        } else {
            (
                "books.vertical",
                Text::MenuShowLibrary,
                design::colors::TEXT_SECONDARY,
            )
        };
        design::controls::set_symbol(
            &controls.library,
            library_symbol,
            symbol_size::LARGE,
            text(library_label),
        );
        controls
            .library
            .setContentTintColor(Some(&library_tint.color()));
        design::controls::set_symbol(
            &controls.downloads,
            "arrow.down.circle",
            symbol_size::LARGE,
            text(Text::ToolbarDownloads),
        );
        for button in [
            &controls.back,
            &controls.forward,
            &controls.reload,
            &controls.reader,
        ] {
            // Back and forward without history stay where they are, at
            // rest: neither hidden nor at full strength (decision 55).
            toolbar::show_availability(button, self.can_perform(button.action()));
        }

        // Only pages that read like articles offer the reader (decision 43).
        controls.reader.setHidden(!self.offers_reader());
    }

    /// Shows the sidebar as the icon rail or in full (decision 50).
    pub(super) fn set_rail(&self, on: bool) {
        // The rail has no room for the library's lists.
        if on && self.is_library_open() {
            self.toggle_library();
        }
        let ivars = self.ivars();
        if let Some(window_layout) = ivars.window_layout.get() {
            window_layout.set_rail(on);
        }
        if let Some(sidebar) = ivars.sidebar.get() {
            sidebar.set_rail(on);
        }
        self.schedule_refresh();
    }
}

impl BrowserWindowController {
    /// Shows or hides the sidebar of the sidebar layout: in focus mode it
    /// comes over the page, with the icon rail chosen it becomes the rail (or
    /// comes back from it), otherwise the window goes compact or back.
    pub(super) fn toggle_compact_sidebar(&self) {
        let ivars = self.ivars();
        if ivars.layout.get() != TabLayout::Sidebar {
            return;
        }
        // In focus mode the shortcut brings the sidebar over the page.
        if self.is_focus_mode() {
            self.reveal_floating_sidebar();
            return;
        }
        // The icon rail instead of hiding (decision 50), when chosen in
        // Settings, or to get back from the rail.
        let in_rail = ivars
            .sidebar
            .get()
            .is_some_and(|sidebar| sidebar.rail.get());
        if in_rail || (ivars.sidebar_shown.get() && settings::sidebar_hides_to_rail()) {
            self.set_rail(!in_rail);
            return;
        }
        ivars.sidebar_shown.set(!ivars.sidebar_shown.get());
        if let (Some(window_layout), Some(window)) = (ivars.window_layout.get(), ivars.window.get())
        {
            window_layout.apply(TabLayout::Sidebar, ivars.sidebar_shown.get(), window);
        }
    }
}
