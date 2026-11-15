//! Toolbar items and the sidebar controls, and keeping them current.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use super::*;

impl BrowserWindowController {
    pub(super) fn refresh_downloads_item(&self) {
        let Some(item) = self.ivars().downloads_item.borrow().clone() else {
            return;
        };
        let summaries = downloads::summaries(self.is_private(), self.mtm());
        toolbar::update_downloads_item(&item, &summaries, self, self.mtm());
    }

    pub(super) fn shows_downloads(&self) -> bool {
        !downloads::summaries(self.is_private(), self.mtm()).is_empty()
    }

    /// Called by the download manager after every change and while files
    /// download. Rebuilds the toolbar when the downloads button has to
    /// appear or disappear; otherwise only refreshes its menu.
    pub fn downloads_did_change() {
        let windows = OPEN_WINDOWS.with_borrow(|windows| windows.clone());
        for controller in windows {
            // Only an open Downloads section shows downloads; History and
            // Bookmarks would be rebuilt twice a second for nothing.
            if controller.library_shows_downloads() {
                controller.refresh_library();
            }
            let has_button = controller.ivars().downloads_item.borrow().is_some()
                || controller
                    .ivars()
                    .sidebar_downloads_button
                    .borrow()
                    .is_some();
            if has_button == controller.shows_downloads() {
                controller.refresh_downloads_item();
                controller.refresh_sidebar_controls();
            } else {
                // The toolbar delegate recreates the button if needed.
                *controller.ivars().downloads_item.borrow_mut() = None;
                controller.apply_layout(controller.ivars().layout.get());
            }
        }
    }

    /// Creates toolbar items for the toolbar delegate. The protection item is
    /// kept so `refresh_now` can update its symbol and menu.
    pub(super) fn make_toolbar_item(
        &self,
        identifier: &NSString,
    ) -> Option<Retained<NSToolbarItem>> {
        if let Some(id) = identifier
            .to_string()
            .strip_prefix(extensions::TOOLBAR_IDENTIFIER_PREFIX)
        {
            return self.make_extension_item(identifier, id);
        }
        if identifier.to_string() == toolbar::RELOAD {
            let item = toolbar::make_item(identifier, self, None, self.mtm())?;
            *self.ivars().reload_item.borrow_mut() = Some(item.clone());
            return Some(item);
        }
        if identifier.to_string() == toolbar::READER {
            let item = toolbar::make_item(identifier, self, None, self.mtm())?;
            *self.ivars().reader_item.borrow_mut() = Some(item.clone());
            self.refresh_reader_item();
            return Some(item);
        }
        if identifier.to_string() == toolbar::DOWNLOADS {
            let item = toolbar::make_downloads_item(identifier, self.mtm());
            *self.ivars().downloads_item.borrow_mut() = Some(item.clone());
            self.refresh_downloads_item();
            return Some(Retained::into_super(item));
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
    /// the accessory row (downloads, extensions).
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

        for view in controls.accessory_row.arrangedSubviews().iter() {
            view.removeFromSuperview();
        }
        ivars.extension_buttons.borrow_mut().clear();
        let downloads_button = self.shows_downloads().then(|| {
            design::controls::icon_button(
                "arrow.down.circle",
                text(Text::ToolbarDownloads),
                sel!(showButtonMenu:),
                self,
                self.mtm(),
            )
        });
        if let Some(button) = &downloads_button {
            controls.accessory_row.addArrangedSubview(button);
        }
        *ivars.sidebar_downloads_button.borrow_mut() = downloads_button;
        for id in self.extension_ids() {
            if let Some(button) = self.make_extension_button(&id) {
                controls.accessory_row.addArrangedSubview(&button);
            }
        }
    }

    /// Symbols, labels, menus and enabled state of the sidebar's buttons,
    /// mirroring the toolbar items.
    pub(super) fn refresh_sidebar_controls(&self) {
        let ivars = self.ivars();
        if ivars.layout.get() != TabLayout::Sidebar {
            return;
        }
        let Some(sidebar) = ivars.sidebar.get() else {
            return;
        };
        let controls = &sidebar.controls;
        let mtm = self.mtm();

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
        for button in [
            &controls.back,
            &controls.forward,
            &controls.reload,
            &controls.reader,
        ] {
            // Back and forward without history stay where they are, at
            // rest: neither hidden nor at full strength (decision 55).
            let available = self.can_perform(button.action());
            button.setEnabled(available);
            button.setAlphaValue(if available {
                1.0
            } else {
                design::colors::UNAVAILABLE_OPACITY
            });
        }

        // Only pages that read like articles offer the reader (decision 43).
        controls.reader.setHidden(!self.offers_reader());

        if let Some(button) = ivars.sidebar_downloads_button.borrow().as_ref() {
            let summaries = downloads::summaries(self.is_private(), mtm);
            let menu = toolbar::downloads_menu(&summaries, self, mtm);
            // SAFETY: as above, a plain NSMenu.
            unsafe { button.setMenu(Some(&menu)) };
        }
    }

    /// Shows the sidebar as the icon rail or in full (decision 50).
    pub(super) fn set_rail(&self, on: bool) {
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
