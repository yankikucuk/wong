//! Building a window: its controls, layout and settings, and tearing it down.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use super::*;

impl BrowserWindowController {
    /// Whether this is a private window.
    pub(super) fn is_private(&self) -> bool {
        self.ivars().mode == BrowsingMode::Private
    }

    /// The downloads this window lists: the standard windows' shared
    /// list, or a private window's own.
    pub(super) fn download_list(&self) -> downloads::DownloadList {
        self.ivars().download_list
    }

    /// The surfaces and accent this window is drawn with: the private
    /// tokens in a private window (decision 55).
    pub(super) fn surfaces(&self) -> design::colors::Surfaces {
        design::colors::Surfaces::for_window(self.is_private())
    }

    /// Re-applies the tab layout and language to every open window. Called
    /// after the user changes either setting, and when protection is
    /// switched for a site.
    pub fn apply_settings_to_all_windows() {
        let windows = OPEN_WINDOWS.with_borrow(|windows| windows.clone());
        for controller in windows {
            controller.apply_settings();
        }
    }

    /// A controller for a window in `mode`. `shared_store` is only for
    /// the window a private tab is moved into (`tab_moving`): it uses
    /// the data store of the private window the tab came from. Every
    /// other window gets the store its mode calls for: the standard
    /// one, or a fresh private one of its own.
    pub(super) fn new(
        mode: BrowsingMode,
        shared_store: Option<Retained<WKWebsiteDataStore>>,
        mtm: MainThreadMarker,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(BrowserWindowState {
            mode,
            download_list: match mode {
                BrowsingMode::Standard => downloads::DownloadList::Standard,
                BrowsingMode::Private => downloads::DownloadList::new_private(),
            },
            window_is_closing: Cell::new(false),
            data_store: shared_store
                .unwrap_or_else(|| web_view_configuration::make_data_store(mode, mtm)),
            tabs: RefCell::new(TabList::new()),
            layout: Cell::new(settings::tab_layout()),
            refresh_scheduled: Cell::new(false),
            controls_show_loading: Cell::new(false),
            sidebar_has_keyboard: Cell::new(false),
            bookmarks_stale: Cell::new(true),
            command_entries: RefCell::new(None),
            trusted_internal_loads: RefCell::new(TrustedInternalLoads::default()),
            window: OnceCell::new(),
            window_layout: OnceCell::new(),
            workspace: RefCell::new(String::new()),
            waiting_workspaces: RefCell::new(Vec::new()),
            split_group: RefCell::new(Vec::new()),
            placed_web_views: RefCell::new(Vec::new()),
            glance: RefCell::new(None),
            custom_titles: RefCell::new(std::collections::HashMap::new()),
            renaming: RefCell::new(None),
            recent_tabs: RefCell::new(Vec::new()),
            tab_switcher: RefCell::new(None),
            sleep: RefCell::new(tab_sleeping::SleepBook::default()),
            swipe: RefCell::new(workspace_swipe::Swipe::default()),
            media: RefCell::new(None),
            multi_selection: RefCell::new(Vec::new()),
            split_hint: RefCell::new(None),
            folders: RefCell::new(crate::model::tab_folders::Folders::default()),
            boost_site: RefCell::new(None),
            pinned_book: RefCell::new(essentials::PinnedBook::default()),
            theme_panel: RefCell::new(None),
            library_panel: RefCell::new(None),
            open_panel: RefCell::new(None),
            readable_pages: RefCell::new(std::collections::HashSet::new()),
            address_shield: OnceCell::new(),
            address_capture_badge: OnceCell::new(),
            scrolled_pages: RefCell::new(std::collections::HashSet::new()),
            scroll_edge: OnceCell::new(),
            listed_rows: RefCell::new(std::collections::HashSet::new()),
            focus_mode: Cell::new(false),
            sidebar_before_focus: Cell::new(true),
            address_palette: OnceCell::new(),
            site_icons: RefCell::new(std::collections::HashMap::new()),
            sidebar_shown: Cell::new(true),
            sidebar: OnceCell::new(),
            tab_strip: OnceCell::new(),
            page_container: OnceCell::new(),
            address_width_constraints: OnceCell::new(),
            sidebar_downloads_button: RefCell::new(None),
            waiting_view: OnceCell::new(),
            address_field: OnceCell::new(),
            suggestions: RefCell::new(None),
            sidebar_bookmarks: RefCell::new(Vec::new()),
            built_bookmarks: Cell::new(None),
            built_workspaces: Cell::new(None),
            later_refresh_scheduled: Cell::new(false),
            downloads_item: RefCell::new(None),
            reader_item: RefCell::new(None),
            reader_pages: RefCell::new(GeneratedPages::default()),
            error_pages: RefCell::new(GeneratedPages::default()),
            private_site_choices: RefCell::new(
                crate::model::site_settings::SiteChoicesBook::default(),
            ),
            posted_pages: RefCell::new(std::collections::HashSet::new()),
            pop_up_question_open: Cell::new(false),
            page_menu_click: RefCell::new(None),
            share_picker: RefCell::new(None),
            failed_connections: RefCell::new(std::collections::HashMap::new()),
            shown_connection: RefCell::new(None),
            generated_page_loads: RefCell::new(std::collections::HashMap::new()),
            private_http_hosts: RefCell::new(crate::model::https_only::SessionHosts::default()),
            loading_bar: OnceCell::new(),
            find_bar: OnceCell::new(),
            password_bar: OnceCell::new(),
            passwords: RefCell::new(password_fill::PasswordState::default()),
            extension_buttons: RefCell::new(std::collections::HashMap::new()),
            address_container: OnceCell::new(),
            password_pages: RefCell::new(std::collections::HashSet::new()),
            download_question_open: Cell::new(false),
            tab_preview: RefCell::new(None),
            navigation_alignment_due: Cell::new(false),
            reload_item: RefCell::new(None),
            tab_audio: RefCell::new(tab_audio::TabAudio::default()),
        });
        crate::services::crash_journal::note(format!("window opened ({mode:?})"));
        unsafe { msg_send![super(this), init] }
    }

    // MARK: Building the window
    /// Creates the window and every view the controller keeps (sidebar,
    /// page card, address field, waiting note, loading line, find and
    /// password bars, address palette), then applies the tab layout.
    pub(super) fn build_window(&self, mtm: MainThreadMarker) {
        let ivars = self.ivars();
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), INITIAL_WINDOW_SIZE);
        // Full-size content lets the sidebar run under the glass toolbar.
        let style = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable
            | NSWindowStyleMask::Resizable
            | NSWindowStyleMask::FullSizeContentView;
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                frame,
                style,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        // The controller owns the window; AppKit must not free it on close.
        unsafe { window.setReleasedWhenClosed(false) };
        window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        window.setToolbarStyle(NSWindowToolbarStyle::Unified);
        window.setDelegate(Some(ProtocolObject::from_ref(self)));

        tab_switcher::install_monitor();
        workspace_swipe::install_monitor();
        // A private window is drawn with the private tokens (decision 55).
        let surfaces = self.surfaces();
        let card = page_card::PageCard::new(surfaces.card, mtm);
        let page_container = card.content.clone();
        // The soft top edge shown while a page is scrolled (decision 43).
        let scroll_edge = page_scroll::ScrollEdge::new(mtm);
        page_container.addSubview(&scroll_edge);
        for constraint in [
            scroll_edge
                .topAnchor()
                .constraintEqualToAnchor(&page_container.topAnchor()),
            scroll_edge
                .leadingAnchor()
                .constraintEqualToAnchor(&page_container.leadingAnchor()),
            scroll_edge
                .trailingAnchor()
                .constraintEqualToAnchor(&page_container.trailingAnchor()),
            scroll_edge
                .heightAnchor()
                .constraintEqualToConstant(page_scroll::EDGE_HEIGHT),
        ] {
            constraint.setActive(true);
        }
        let _ = ivars.scroll_edge.set(Retained::into_super(scroll_edge));
        let sidebar = tab_views::make_tab_sidebar(self, self.is_private(), mtm);
        let layout_views = window_layout::WindowLayout::new(
            &sidebar.root,
            &card.frame,
            self,
            surfaces.window,
            mtm,
        );
        window.setContentView(Some(&layout_views.root));
        window.setMinSize(MINIMUM_WINDOW_SIZE);
        // The last size the user gave a window, centred (Yankı,
        // 2026-11-18); the position is not kept.
        let size = opening_window_size(&window);
        window.setFrame_display(NSRect::new(NSPoint::new(0.0, 0.0), size), false);
        window.center();

        let address_field = self.make_address_field(mtm);
        // The insecure-page warning: a symbol inside the field, nothing
        // outside it (decision 56d).
        let warning = design::controls::icon_button(
            address_field::WARNING_SYMBOL,
            text(Text::SecurityNotSecure),
            sel!(showSecurityInfo:),
            self,
            mtm,
        );
        let container = objc2_app_kit::NSStackView::new(mtm);
        container.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        container.setSpacing(space::SMALL);
        let shield = ivars
            .address_shield
            .get()
            .expect("make_address_field creates the shield");
        // The field's trailing end: the camera and microphone indicator
        // (hidden until the selected tab's page captures) and the shield.
        // The indicator stays while the address is edited; the shield
        // makes room then.
        let capture_badge = design::controls::icon_button(
            "video.fill",
            text(Text::TabCameraInUse),
            sel!(stopCaptureOfSelectedTab:),
            self,
            mtm,
        );
        capture_badge.setContentTintColor(Some(&tab_capture::indicator_color()));
        capture_badge.setHidden(true);
        let trailing_badges = objc2_app_kit::NSStackView::new(mtm);
        trailing_badges.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        trailing_badges.setSpacing(0.0);
        trailing_badges.addArrangedSubview(&capture_badge);
        trailing_badges.addArrangedSubview(shield);
        let _ = ivars.address_capture_badge.set(capture_badge);
        container.addArrangedSubview(&address_field::surface(
            &address_field,
            &warning,
            &trailing_badges,
            mtm,
        ));
        let _ = ivars.address_field.set(address_field);
        let _ = ivars.address_container.set(container);
        *ivars.suggestions.borrow_mut() = Some(address_suggestions::AddressSuggestions::new(mtm));
        let waiting = waiting_view::WaitingView::new(surfaces.card, mtm);
        let waiting_root = waiting.view();
        page_container.addSubview(&waiting_root);
        // The card is placed below any toolbar by `window_layout`, so its
        // contents start at its own top edge, not at a safe area.
        let card_top = page_container.topAnchor();
        for constraint in [
            waiting_root.topAnchor().constraintEqualToAnchor(&card_top),
            waiting_root
                .leadingAnchor()
                .constraintEqualToAnchor(&page_container.leadingAnchor()),
            waiting_root
                .trailingAnchor()
                .constraintEqualToAnchor(&page_container.trailingAnchor()),
            waiting_root
                .bottomAnchor()
                .constraintEqualToAnchor(&page_container.bottomAnchor()),
        ] {
            constraint.setActive(true);
        }
        let _ = ivars.waiting_view.set(waiting);

        // A 2-point accent line along the top of the page while it loads.
        let bar = objc2_app_kit::NSBox::new(mtm);
        bar.setBoxType(objc2_app_kit::NSBoxType::Custom);
        bar.setBorderWidth(0.0);
        bar.setTitlePosition(objc2_app_kit::NSTitlePosition::NoTitle);
        bar.setFillColor(&surfaces.accent.color());
        // Takes the workspace's colour with the tint (decision 43).
        bar.setTranslatesAutoresizingMaskIntoConstraints(false);
        bar.setHidden(true);
        page_container.addSubview(&bar);
        let bar_width = bar.widthAnchor().constraintEqualToConstant(0.0);
        for constraint in [
            bar.topAnchor().constraintEqualToAnchor(&card_top),
            bar.leadingAnchor()
                .constraintEqualToAnchor(&page_container.leadingAnchor()),
            bar.heightAnchor().constraintEqualToConstant(2.0),
            bar_width.clone(),
        ] {
            constraint.setActive(true);
        }
        let _ = ivars.loading_bar.set((bar, bar_width));

        let find = find_bar::FindBar::new(self, mtm);
        unsafe { find.field.setDelegate(Some(ProtocolObject::from_ref(self))) };
        find.place(
            &page_container,
            &card_top,
            design::space::MEDIUM,
            design::space::MEDIUM,
        );
        let _ = ivars.find_bar.set(find);
        // The password bar sits centred at the page's top (decision 80).
        let password_bar = password_bar::PasswordBar::new(self, mtm);
        password_bar.place(&page_container, &card_top, design::space::MEDIUM);
        let _ = ivars.password_bar.set(password_bar);
        let _ = ivars.page_container.set(page_container);
        // Added last, so it floats above the card and the sidebar.
        let palette =
            address_palette::AddressPalette::new(&layout_views.root, &card.frame, self, mtm);
        let _ = ivars.address_palette.set(palette);
        let _ = ivars.window_layout.set(layout_views);
        let _ = ivars.sidebar.set(sidebar);
        let _ = ivars.tab_strip.set(tab_views::make_tab_strip(mtm));
        let _ = ivars.window.set(window);

        self.apply_layout(ivars.layout.get());
    }

    /// The address field, with the shield inside it; Enter sends
    /// `navigateFromAddressField:`.
    pub(super) fn make_address_field(&self, mtm: MainThreadMarker) -> Retained<NSTextField> {
        // Shows the site only until focused, with the shield inside
        // (decision 43).
        let custom = address_field::AddressField::new(mtm);
        let shield = design::controls::icon_button(
            "shield",
            text(Text::ToolbarProtection),
            sel!(showButtonMenu:),
            self,
            mtm,
        );
        shield.setBordered(false);
        custom.set_badge(&shield);
        let _ = self.ivars().address_shield.set(shield);
        let field = address_field::as_text_field(custom);
        field.setAlignment(objc2_app_kit::NSTextAlignment::Center);
        unsafe {
            field.setTarget(Some(self));
            field.setAction(Some(sel!(navigateFromAddressField:)));
        }
        unsafe { field.setDelegate(Some(ProtocolObject::from_ref(self))) };
        // Only send the action on Enter, not when focus leaves the field.
        if let Some(cell) = field.cell() {
            cell.setSendsActionOnEndEditing(false);
        }

        let width = field.widthAnchor();
        let minimum = width.constraintGreaterThanOrEqualToConstant(ADDRESS_FIELD_MINIMUM_WIDTH);
        let preferred = width.constraintEqualToConstant(ADDRESS_FIELD_PREFERRED_WIDTH);
        // Lower than "required" so the field shrinks in narrow windows.
        preferred.setPriority(objc2_app_kit::NSLayoutPriorityDefaultHigh);
        // `apply_layout` turns these on for the toolbar only.
        let _ = self
            .ivars()
            .address_width_constraints
            .set([minimum, preferred]);
        field
    }

    // MARK: Settings
    /// Applies the stored tab layout and the language to this window.
    pub(super) fn apply_settings(&self) {
        self.apply_layout(settings::tab_layout());
        if let Some(sidebar) = self.ivars().sidebar.get() {
            sidebar.set_new_tab_title();
        }
    }

    /// Shows the tabs on top or in the sidebar and rebuilds the toolbar (and
    /// with it every localized label).
    pub(super) fn apply_layout(&self, layout: TabLayout) {
        let ivars = self.ivars();
        ivars.layout.set(layout);
        let (Some(window), Some(window_layout), Some(strip)) = (
            ivars.window.get(),
            ivars.window_layout.get(),
            ivars.tab_strip.get(),
        ) else {
            return;
        };

        let strip_is_shown = window
            .titlebarAccessoryViewControllers()
            .iter()
            .any(|accessory| ptr::eq(&*accessory, &*strip.accessory));
        match layout {
            TabLayout::Sidebar if strip_is_shown => {
                strip.accessory.removeFromParentViewController()
            }
            TabLayout::Top if !strip_is_shown => {
                window.addTitlebarAccessoryViewController(&strip.accessory)
            }
            _ => {}
        }
        window_layout.apply(layout, ivars.sidebar_shown.get(), window);
        self.align_navigation_row();
        // The address field moves between the toolbar and the sidebar, so
        // it leaves its current place before either is rebuilt.
        // Layout changes (also from settings and protection becoming ready)
        // must not interrupt typing in the floating address bar: note it,
        // rebuild, then float the field again.
        let was_floating = ivars
            .address_palette
            .get()
            .is_some_and(|palette| palette.is_open());
        let was_editing = ivars
            .address_field
            .get()
            .is_some_and(|field| field.currentEditor().is_some());
        if let Some(palette) = ivars.address_palette.get() {
            palette.close();
        }
        if let Some(container) = ivars.address_container.get() {
            container.removeFromSuperview();
        }
        let width_constraints_active = layout == TabLayout::Top;
        // Centred in the toolbar like Safari; left-aligned in the sidebar,
        // where the field is narrow and the start of the address matters.
        if let Some(field) = ivars.address_field.get() {
            field.setAlignment(if width_constraints_active {
                objc2_app_kit::NSTextAlignment::Center
            } else {
                objc2_app_kit::NSTextAlignment::Natural
            });
        }
        for constraint in ivars.address_width_constraints.get().into_iter().flatten() {
            constraint.setActive(width_constraints_active);
        }
        match layout {
            TabLayout::Top => {
                // The library is a mode of the sidebar, which is going.
                if self.is_library_open() {
                    self.toggle_library();
                }
                *ivars.sidebar_downloads_button.borrow_mut() = None;
                window.setTitlebarAppearsTransparent(false);
                window
                    .setTitlebarSeparatorStyle(objc2_app_kit::NSTitlebarSeparatorStyle::Automatic);
                self.forget_toolbar_items();
                let toolbar = toolbar::make_toolbar(ProtocolObject::from_ref(self), self.mtm());
                window.setToolbar(Some(&toolbar));
            }
            TabLayout::Sidebar => {
                // Single toolbar: the controls live in the sidebar and the
                // page card runs up to the top of the window.
                window.setToolbar(None);
                self.forget_toolbar_items();
                window.setTitlebarAppearsTransparent(true);
                window.setTitlebarSeparatorStyle(objc2_app_kit::NSTitlebarSeparatorStyle::None);
                self.install_sidebar_controls();
            }
        }
        if was_floating {
            self.open_address_palette();
            if was_editing && let Some(field) = ivars.address_field.get() {
                window.makeFirstResponder(Some(field));
                unsafe { field.selectText(None) };
            }
        }
        self.refresh_now();
        // The window buttons move when the toolbar comes or goes, but only
        // in the window's next layout pass; the navigation row is lined up
        // with them again after it (it used to stay where the old toolbar
        // had put them).
        window.layoutIfNeeded();
        self.align_navigation_row();
        ivars.navigation_alignment_due.set(true);
        self.schedule_refresh();
    }

    // MARK: Closing
    /// Detaches every weak reference AppKit and WebKit hold to this
    /// controller, then drops the registry's strong reference. `keep_alive`
    /// stops the object from being freed while this method is still running.
    pub(super) fn tear_down(&self) {
        crate::services::crash_journal::note("window closed");
        let keep_alive = self.retain();
        // The preview's timer holds this controller.
        self.dismiss_tab_preview();
        // Web extensions hear of the tabs first, each closing with its
        // window, and of the window last. They used to be told that the
        // window was gone and then that its tabs closed on their own.
        self.ivars().window_is_closing.set(true);
        // The session falls back to this window while no other one has
        // anything to save; taken before the tabs are released.
        self.remember_as_last_closed_window();
        // A closed window's tabs can be reopened one by one with ⇧⌘T:
        // those of its other workspaces too (they used to be dropped
        // without a trace, ADR 0035 F02), the shown ones last so that
        // they come back first.
        let waiting_addresses = self
            .saved_waiting_workspaces()
            .into_iter()
            .flat_map(|workspace| workspace.tabs)
            .map(|tab| tab.address);
        let shown_addresses: Vec<String> = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .filter_map(|tab| self.address_to_keep(tab))
            .collect();
        for address in waiting_addresses.chain(shown_addresses) {
            self.remember_closed(address);
        }
        let tabs = std::mem::take(&mut *self.ivars().tabs.borrow_mut());
        for web_view in tabs.iter() {
            self.release_web_view(web_view);
        }
        self.release_waiting_workspaces();
        if let Some(glance) = self.ivars().glance.borrow_mut().take() {
            self.release_web_view(&glance.web_view);
        }
        if self.ivars().mode == BrowsingMode::Standard {
            extensions::window_closed(self);
        }
        if let Some(window) = self.ivars().window.get() {
            if let Some(toolbar) = window.toolbar() {
                toolbar.setDelegate(None);
            }
            window.setDelegate(None);
        }
        unsafe {
            let _: () = msg_send![
                objc2::class!(NSObject),
                cancelPreviousPerformRequestsWithTarget: &*keep_alive
            ];
        }
        OPEN_WINDOWS.with_borrow_mut(|windows| {
            windows.retain(|controller| !ptr::eq(&**controller, &*keep_alive));
        });
        // A private window's downloads are not shown in the next private
        // window. After the window left the registry, because the other
        // windows are refreshed by this.
        downloads::close_list(self.download_list(), self.mtm());
        drop(keep_alive);
    }
}

/// The frame size a new browser window opens at: the remembered one (or
/// [`INITIAL_WINDOW_SIZE`]), fitted between [`MINIMUM_WINDOW_SIZE`] and
/// the visible area of the screen it opens on.
fn opening_window_size(window: &NSWindow) -> NSSize {
    use crate::model::window_size::{WindowSize, opening_size};
    let visible = window
        .screen()
        .or_else(|| objc2_app_kit::NSScreen::mainScreen(window.mtm()))
        .map(|screen| screen.visibleFrame().size)
        .unwrap_or(INITIAL_WINDOW_SIZE);
    let size = opening_size(
        crate::services::settings::window_size(),
        WindowSize::new(INITIAL_WINDOW_SIZE.width, INITIAL_WINDOW_SIZE.height),
        WindowSize::new(MINIMUM_WINDOW_SIZE.width, MINIMUM_WINDOW_SIZE.height),
        WindowSize::new(visible.width, visible.height),
    );
    NSSize::new(size.width, size.height)
}
