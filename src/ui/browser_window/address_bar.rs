//! The address field and floating address bar: typing, suggestions,
//! commands and how the navigation row lines up.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use super::*;

impl BrowserWindowController {
    // MARK: Address field suggestions
    /// Loads `url` in the selected tab, closes the suggestions and hands
    /// focus to the page so arrow keys and space scroll it.
    pub(super) fn open_from_address_field(&self, url: &str) {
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

    pub(super) fn update_suggestions(&self) {
        let (Some(window), Some(field)) =
            (self.ivars().window.get(), self.ivars().address_field.get())
        else {
            return;
        };
        let typed = field.stringValue().to_string();
        // Matching menu commands first (decision 42), then pages.
        let mut items = self.command_suggestions(&typed);
        let pages = library::with_library(|library| {
            library.suggestions(
                &typed,
                library::now(),
                address_suggestions::MAXIMUM_SUGGESTIONS,
            )
        })
        .unwrap_or_default();
        items.extend(pages);
        items.truncate(address_suggestions::MAXIMUM_SUGGESTIONS);
        if let Some(suggestions) = self.ivars().suggestions.borrow_mut().as_mut() {
            suggestions.show(items, field, window, self);
        }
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
        let titles: Vec<String> = entries.iter().map(|entry| entry.title.clone()).collect();
        crate::model::command_palette::best_matches(typed, &titles)
            .into_iter()
            .map(|index| {
                let entry = &entries[index];
                let shortcut = entry
                    .current
                    .as_ref()
                    .map(|shortcut| format!("  {}", shortcut.display()))
                    .unwrap_or_default();
                library::Suggestion {
                    title: entry.title.clone(),
                    detail: format!("{}{shortcut}", entry.menu),
                    command: Some(entry.command.clone()),
                    ..library::Suggestion::default()
                }
            })
            .collect()
    }

    /// A suggestion was chosen: a page opens, a command runs (with the
    /// address field put back and the page focused, so the command acts
    /// on the window as a menu would).
    pub(super) fn choose_suggestion(&self, item: &library::Suggestion) {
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

    pub(super) fn hide_suggestions(&self) {
        self.ivars().command_entries.borrow_mut().take();
        if let Some(suggestions) = self.ivars().suggestions.borrow_mut().as_mut() {
            suggestions.hide();
        }
    }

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
                suggestions.move_selection(step, self);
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
            if let Some(item) = chosen {
                self.choose_suggestion(&item);
                return true;
            }
            return false;
        }
        if command == sel!(cancelOperation:) {
            self.hide_suggestions();
            return true;
        }
        false
    }

    /// Moves keyboard focus to the address field and selects its text, so
    /// typing replaces the current address.
    /// ⌘L, new tabs: edit the address in the floating address bar.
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
        for constraint in ivars.address_width_constraints.get().into_iter().flatten() {
            constraint.setActive(false);
        }
        palette.open(container);
        field.setFont(Some(&controls::font(
            address_palette::FLOATING_FONT_SIZE,
            Weight::Regular,
        )));
        field.setAlignment(objc2_app_kit::NSTextAlignment::Natural);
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
        palette.close();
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

    pub(super) fn refresh_address_field(&self) {
        let Some(field) = self.ivars().address_field.get() else {
            return;
        };
        let placeholder = match self.ivars().mode {
            BrowsingMode::Standard => text(Text::AddressPlaceholder),
            BrowsingMode::Private => text(Text::AddressPlaceholderPrivate),
        };
        field.setPlaceholderString(Some(&NSString::from_str(placeholder)));
        // Do not overwrite text the user is in the middle of typing.
        if field.currentEditor().is_some() {
            return;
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
        self.refresh_address_shield();
    }

    /// The shield badge in the address field: the protection state's
    /// symbol and its menu.
    pub(super) fn refresh_address_shield(&self) {
        let Some(shield) = self.ivars().address_shield.get() else {
            return;
        };
        let status = self.protection_status();
        if let Some(field) = self.ivars().address_field.get().and_then(|field| {
            field
                .downcast_ref::<address_field::AddressField>()
                .map(|f| f.retain())
        }) {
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
