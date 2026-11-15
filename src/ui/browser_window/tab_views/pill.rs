//! The tab view used by both layouts (the "pill"): its row class, the
//! title button that tells clicks from drags, and the tab's context menu.

use super::*;
use crate::model::media_capture::{CaptureIndicator, Device};

/// How a tab's surface shows that it is selected or under the pointer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SurfaceLook {
    /// A row or a pill: clear, the field fill under the pointer, the
    /// selected fill with a hairline when selected.
    Row,
    /// A tile of the pinned grid or the icon rail: always the field fill;
    /// the active tile is outlined in the accent and its fill does not
    /// change (decision 55).
    Tile,
}

/// State of one tab row: whether it is the selected tab and its close
/// button, which is only visible on the selected row and under the pointer.
pub struct TabRowIvars {
    is_selected: std::cell::Cell<bool>,
    look: SurfaceLook,
    /// The window's accent, for the active tile's outline.
    accent: Retained<NSColor>,
    /// The tab this row shows, for working out where a dragged tab lands.
    pub(in crate::ui::browser_window) tab_index: usize,
    close: std::cell::OnceCell<Retained<NSButton>>,
    /// Essentials (decision 42) are tiles with a hairline round them.
    is_essential: bool,
}

define_class!(
    /// The surface of one tab (see `SurfaceLook`): a row is the neutral
    /// selected fill with a hairline when selected (decision 55: selected
    /// rows carry no accent) and the field fill under the pointer, showing
    /// its close button only then; a tile is outlined in the accent when
    /// it is the active one.
    // SAFETY: NSBox allows subclassing; no Drop impl.
    #[unsafe(super(NSBox, NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongTabRow"]
    #[ivars = TabRowIvars]
    pub struct TabRow;

    impl TabRow {
        #[unsafe(method(updateTrackingAreas))]
        fn update_tracking_areas(&self) {
            for area in self.trackingAreas().iter() {
                self.removeTrackingArea(&area);
            }
            let options = objc2_app_kit::NSTrackingAreaOptions::MouseEnteredAndExited
                | objc2_app_kit::NSTrackingAreaOptions::ActiveInActiveApp
                | objc2_app_kit::NSTrackingAreaOptions::InVisibleRect;
            let area = unsafe {
                objc2_app_kit::NSTrackingArea::initWithRect_options_owner_userInfo(
                    objc2_app_kit::NSTrackingArea::alloc(),
                    objc2_foundation::NSRect::ZERO,
                    options,
                    Some(self),
                    None,
                )
            };
            self.addTrackingArea(&area);
            let _: () = unsafe { msg_send![super(self), updateTrackingAreas] };
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _event: &NSEvent) {
            self.show_hover(true);
            self.tell_window_about_hover(sel!(tabHoverBegan:));
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.show_hover(false);
            self.tell_window_about_hover(sel!(tabHoverEnded:));
        }
    }
);

impl TabRow {
    fn new(
        is_selected: bool,
        tab_index: usize,
        look: SurfaceLook,
        tab: &TabSummary,
        mtm: MainThreadMarker,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(TabRowIvars {
            is_selected: std::cell::Cell::new(is_selected),
            look,
            accent: tab.accent.clone(),
            is_essential: tab.is_essential,
            tab_index,
            close: std::cell::OnceCell::new(),
        });
        let row: Retained<Self> = unsafe { msg_send![super(this), init] };
        row.show_hover(false);
        row
    }

    /// Tells the window's controller (its delegate) that the pointer
    /// entered or left this tab, for the hover preview
    /// (`browser_window::tab_preview`). `message` takes this row.
    fn tell_window_about_hover(&self, message: objc2::runtime::Sel) {
        let Some(delegate) = self.window().and_then(|window| window.delegate()) else {
            return;
        };
        let delegate: &AnyObject = (*delegate).as_ref();
        let answers: bool = unsafe { msg_send![delegate, respondsToSelector: message] };
        if answers {
            // Sent directly: the handlers return nothing, and
            // `performSelector:withObject:` would hand back whatever was
            // left in the return register as if it were an object (that
            // crashed when a row was left while the list changed).
            let _: () = unsafe {
                objc2::runtime::MessageReceiver::send_message(delegate, message, (self,))
            };
        }
    }

    fn set_close_button(&self, close: &NSButton) {
        let _ = self.ivars().close.set(close.retain());
        self.show_hover(false);
    }

    fn show_hover(&self, hovered: bool) {
        let ivars = self.ivars();
        let selected = ivars.is_selected.get();
        let (fill, outline) = match ivars.look {
            SurfaceLook::Row if selected => (
                colors::SELECTED_ROW.color(),
                Some((colors::HAIRLINE.color(), colors::HAIRLINE_WIDTH)),
            ),
            SurfaceLook::Row if hovered => (colors::FIELD.color(), None),
            SurfaceLook::Row => (NSColor::clearColor(), None),
            SurfaceLook::Tile => {
                let fill = if hovered {
                    colors::SELECTED_ROW.color()
                } else {
                    colors::FIELD.color()
                };
                let outline = if selected {
                    Some((ivars.accent.clone(), ACTIVE_TILE_OUTLINE_WIDTH))
                } else if ivars.is_essential {
                    Some((colors::HAIRLINE.color(), colors::HAIRLINE_WIDTH))
                } else {
                    None
                };
                (fill, outline)
            }
        };
        self.setFillColor(&fill);
        match outline {
            Some((color, width)) => {
                self.setBorderColor(&color);
                self.setBorderWidth(width);
            }
            None => self.setBorderWidth(0.0),
        }
        if let Some(close) = self.ivars().close.get() {
            close.setAlphaValue(if selected || hovered { 1.0 } else { 0.0 });
        }
    }
}

/// State of a tab's title button: what its menu is built from.
pub struct TabTitleButtonIvars {
    menu_source: std::cell::RefCell<Option<(TabSummary, usize)>>,
}

/// How strongly a tab is drawn while it is dragged: at rest, like a
/// sleeping tab's icon.
const DRAGGED_OPACITY: f64 = SLEEPING_ICON_OPACITY;

/// How far (in points) the mouse must move before a press becomes a drag.
pub(super) const DRAG_THRESHOLD: f64 = 4.0;

define_class!(
    /// A tab's title. A click selects the tab (through the normal button
    /// action, so keyboard and VoiceOver "press" keep working); dragging it
    /// along the strip or the sidebar list moves the tab, and the controller
    /// receives `moveTabFrom:to:` when the mouse is released.
    // SAFETY: NSButton allows subclassing; the ivars hold plain Rust data.
    #[unsafe(super(NSButton, NSControl, NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongTabTitleButton"]
    #[ivars = TabTitleButtonIvars]
    pub struct TabTitleButton;

    impl TabTitleButton {
        /// Right-click: the tab menu, built now rather than for every row
        /// on every rebuild of the tab list.
        #[unsafe(method_id(menuForEvent:))]
        fn menu_for_event(&self, _event: &NSEvent) -> Option<Retained<objc2_app_kit::NSMenu>> {
            self.tab_menu()
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            // Control-click is a right click on the Mac: show the tab menu.
            let flags = event.modifierFlags();
            let control = flags.contains(objc2_app_kit::NSEventModifierFlags::Control);
            let command = flags.contains(objc2_app_kit::NSEventModifierFlags::Command);
            let shift = flags.contains(objc2_app_kit::NSEventModifierFlags::Shift);
            match self.tab_menu() {
                Some(menu) if control => {
                    objc2_app_kit::NSMenu::popUpContextMenu_withEvent_forView(&menu, event, self);
                }
                // ⌘-click and ⇧-click select several tabs (decision 39).
                _ if command => self.send_to_target(sel!(toggleTabSelectionFromButton:)),
                _ if shift => self.send_to_target(sel!(extendTabSelectionFromButton:)),
                // Double-click renames the tab (decision 39).
                _ if event.clickCount() == 2 => {
                    if let Some(target) = self.target() {
                        let _: () = unsafe { msg_send![&*target, renameTabFromButton: self] };
                    }
                }
                _ => self.track_click_or_drag(event),
            }
        }
    }
);

impl TabTitleButton {
    /// Sends `action` to the button's target with the button as sender.
    fn send_to_target(&self, action: objc2::runtime::Sel) {
        if let Some(target) = self.target() {
            // The actions return nothing; taking the result as a plain
            // pointer keeps it from being treated as an object to retain.
            let _: *mut AnyObject =
                unsafe { msg_send![&*target, performSelector: action, withObject: self] };
        }
    }

    fn new(title: &str, target: &AnyObject, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(TabTitleButtonIvars {
            menu_source: std::cell::RefCell::new(None),
        });
        let button: Retained<Self> = unsafe { msg_send![super(this), init] };
        button.setTitle(&NSString::from_str(title));
        unsafe {
            button.setTarget(Some(target));
            button.setAction(Some(sel!(selectTabFromButton:)));
        }
        button
    }

    /// Remembers what the tab menu shows, for building it when asked.
    fn set_menu_source(&self, tab: TabSummary, index: usize) {
        *self.ivars().menu_source.borrow_mut() = Some((tab, index));
    }

    /// The tab's menu, built from what `set_menu_source` remembered.
    fn tab_menu(&self) -> Option<Retained<objc2_app_kit::NSMenu>> {
        let target = self.target()?;
        let source = self.ivars().menu_source.borrow();
        let (tab, index) = source.as_ref()?;
        Some(tab_menu(tab, *index, &target, self.mtm()))
    }

    /// Runs the mouse loop: a release without moving is a click; moving
    /// past the threshold drags the tab.
    fn track_click_or_drag(&self, down: &NSEvent) {
        let Some(window) = self.window() else { return };
        let start = down.locationInWindow();
        let pill = self.enclosing_pill();
        let mut dragging = false;
        let mut over_page = false;
        let mut last = start;
        loop {
            let Some(event) = window
                .nextEventMatchingMask(NSEventMask::LeftMouseDragged | NSEventMask::LeftMouseUp)
            else {
                break;
            };
            last = event.locationInWindow();
            if event.r#type() == NSEventType::LeftMouseUp {
                break;
            }
            let moved = (last.x - start.x).hypot(last.y - start.y);
            if !dragging && moved > DRAG_THRESHOLD {
                dragging = true;
                NSCursor::closedHandCursor().set();
                if let Some((pill, _)) = &pill {
                    pill.setAlphaValue(DRAGGED_OPACITY);
                }
            }
            if dragging && let Some(target) = self.target() {
                // Over the page, a drop splits (decision 39).
                over_page = unsafe { msg_send![&*target, tabDragMovedTo: last] };
            }
        }
        if let Some(target) = self.target() {
            let _: () = unsafe { msg_send![&*target, tabDragFinished] };
        }
        NSCursor::arrowCursor().set();
        if !dragging {
            unsafe { self.performClick(None) };
            return;
        }
        let Some((pill, stack)) = pill else { return };
        pill.setAlphaValue(1.0);
        // Let go over anything but this window: the tab may move to the
        // window under the pointer or get a window of its own
        // (decision 57, `tab_moving`).
        let screen_point = window.convertPointToScreen(last);
        let window_under_pointer =
            objc2_app_kit::NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(
                screen_point,
                0,
                self.mtm(),
            );
        if window_under_pointer != window.windowNumber() {
            if let Some(target) = self.target() {
                let _: () = unsafe {
                    msg_send![&*target, tabDroppedOutsideFrom: self.tag(), at: screen_point]
                };
            }
            return;
        }
        if over_page {
            if let Some(target) = self.target() {
                let _: () = unsafe { msg_send![&*target, splitTabFromDrag: self] };
            }
            return;
        }
        let from = self.tag();
        // The stack may start at any tab (the sidebar list starts after the
        // pinned grid; a grid row after the rows above it).
        let first_in_stack = stack
            .arrangedSubviews()
            .iter()
            .filter_map(|view| crate::ui::browser_window::folder_views::first_tab_index(&view))
            .min()
            .unwrap_or(0);
        let position = drop_index(&stack, &pill, stack.convertPoint_fromView(last, None));
        let to = (first_in_stack + position) as isize;
        if let Some(target) = self.target() {
            unsafe {
                let _: () = msg_send![&*target, moveTabFrom: from, to: to];
            }
        }
    }

    /// The tab pill containing this title and the stack of tabs it sits in.
    fn enclosing_pill(&self) -> Option<(Retained<NSView>, Retained<NSStackView>)> {
        let this: &NSView = self;
        let mut current: Retained<NSView> = this.retain();
        while let Some(parent) = unsafe { current.superview() } {
            if let Ok(stack) = parent.clone().downcast::<NSStackView>()
                && stack
                    .arrangedSubviews()
                    .iter()
                    .any(|view| std::ptr::eq(&*view, &*current))
                && current.downcast_ref::<NSBox>().is_some()
            {
                return Some((current, stack));
            }
            current = parent;
        }
        None
    }
}

/// The tab title button with tag `index` somewhere inside `root`.
pub fn find_title_button(root: &NSView, index: usize) -> Option<Retained<NSButton>> {
    for child in root.subviews().iter() {
        if let Some(button) = child.downcast_ref::<TabTitleButton>()
            && button.tag() == index as isize
        {
            return Some(Retained::into_super(button.retain()));
        }
        if let Some(found) = find_title_button(&child, index) {
            return Some(found);
        }
    }
    None
}

/// How many tabs come before `point` in `stack`, not counting `dragged`.
/// A folder block counts as all of its tabs (`folder_views::tab_weight`).
pub(super) fn drop_index(
    stack: &NSStackView,
    dragged: &NSView,
    point: objc2_foundation::NSPoint,
) -> usize {
    let horizontal = stack.orientation() == NSUserInterfaceLayoutOrientation::Horizontal;
    stack
        .arrangedSubviews()
        .iter()
        .filter(|view| !std::ptr::eq(&**view, dragged))
        .filter(|view| {
            let frame = view.frame();
            if horizontal {
                frame.origin.x + frame.size.width / 2.0 < point.x
            } else if stack.isFlipped() {
                frame.origin.y + frame.size.height / 2.0 < point.y
            } else {
                frame.origin.y + frame.size.height / 2.0 > point.y
            }
        })
        .map(|view| crate::ui::browser_window::folder_views::tab_weight(&view))
        .sum()
}

/// Where `point` (in `stack`'s coordinates) falls in the tab list that
/// `stack` shows, counted in tabs from the start of the window's list:
/// the place a tab from another window lands when dropped there.
/// `first_if_empty` is the index the stack's first tab would have while
/// it shows none.
pub fn tab_position_at(
    stack: &NSStackView,
    point: objc2_foundation::NSPoint,
    first_if_empty: usize,
) -> usize {
    let first_in_stack = stack
        .arrangedSubviews()
        .iter()
        .filter_map(|view| crate::ui::browser_window::folder_views::first_tab_index(&view))
        .min()
        .unwrap_or(first_if_empty);
    // No row of this list is being dragged, so none is left out.
    first_in_stack + drop_index(stack, stack, point)
}

/// "Always Open This Site In": one item per workspace (the current route
/// checked) and "Any Workspace" to remove the route. Tags are the tab
/// index; identifiers the workspace id (empty for any).
pub(super) fn route_menu(
    tab: &TabSummary,
    index: usize,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<objc2_app_kit::NSMenu> {
    let menu = objc2_app_kit::NSMenu::new(mtm);
    let any = (String::new(), text(Text::RouteAnywhere).to_string());
    for (id, name) in std::iter::once(&any).chain(tab.route_choices.iter()) {
        let item = unsafe {
            objc2_app_kit::NSMenuItem::initWithTitle_action_keyEquivalent(
                objc2_app_kit::NSMenuItem::alloc(mtm),
                &NSString::from_str(name),
                Some(sel!(routeSiteFromMenu:)),
                &NSString::new(),
            )
        };
        unsafe { item.setTarget(Some(target)) };
        item.setTag(index as isize);
        objc2_app_kit::NSUserInterfaceItemIdentification::setIdentifier(
            &*item,
            Some(&NSString::from_str(id)),
        );
        let checked = tab.routed_to.as_deref().unwrap_or("") == id.as_str();
        item.setState(if checked {
            objc2_app_kit::NSControlStateValueOn
        } else {
            objc2_app_kit::NSControlStateValueOff
        });
        menu.addItem(&item);
        if id.is_empty() {
            menu.addItem(&objc2_app_kit::NSMenuItem::separatorItem(mtm));
        }
    }
    menu
}

/// The "Move to Workspace" submenu: one item per other workspace; the tag
/// is the tab index and the identifier the workspace id.
pub(super) fn move_to_workspace_menu(
    targets: &[(String, String)],
    index: usize,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<objc2_app_kit::NSMenu> {
    let menu = objc2_app_kit::NSMenu::new(mtm);
    for (id, name) in targets {
        let item = unsafe {
            objc2_app_kit::NSMenuItem::initWithTitle_action_keyEquivalent(
                objc2_app_kit::NSMenuItem::alloc(mtm),
                &NSString::from_str(name),
                Some(sel!(moveTabToWorkspace:)),
                &NSString::new(),
            )
        };
        unsafe { item.setTarget(Some(target)) };
        item.setTag(index as isize);
        objc2_app_kit::NSUserInterfaceItemIdentification::setIdentifier(
            &*item,
            Some(&NSString::from_str(id)),
        );
        menu.addItem(&item);
    }
    menu
}

/// Where a pill is shown, which decides its size and what it contains.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PillStyle {
    /// In the strip under the toolbar (top-tabs layout).
    TopStrip,
    /// A row in the sidebar's tab list.
    SidebarList,
    /// A tile in the sidebar's pinned grid: icon (or initial) only.
    PinnedTile,
}

pub(super) fn make_pill(
    tab: &TabSummary,
    index: usize,
    style: PillStyle,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let look = if style == PillStyle::PinnedTile {
        SurfaceLook::Tile
    } else {
        SurfaceLook::Row
    };
    // Tabs selected together look selected too.
    let surface = TabRow::new(
        tab.is_selected || tab.selection_count > 1,
        index,
        look,
        tab,
        mtm,
    );
    surface.setBoxType(NSBoxType::Custom);
    surface.setCornerRadius(TAB_CORNER_RADIUS);
    surface.setTitlePosition(objc2_app_kit::NSTitlePosition::NoTitle);
    surface.setContentViewMargins(NSSize::new(0.0, 0.0));
    // The colour tokens follow light and dark mode by themselves; the row
    // picks its fill and outline (selected, under the pointer, plain)
    // itself.
    surface.setTranslatesAutoresizingMaskIntoConstraints(false);

    // Compact: an icon or an initial alone (a tile, or a pinned tab in
    // the top strip). Everything else is a row: icon, then the title,
    // left-aligned, in the sidebar list and in the top strip alike.
    let compact = style == PillStyle::PinnedTile || (tab.is_pinned && style == PillStyle::TopStrip);
    let height = match style {
        PillStyle::PinnedTile => pinned_tile_height(),
        PillStyle::SidebarList if tab.is_pinned => pinned_pill_height_sidebar(),
        PillStyle::SidebarList => tab_pill_height_sidebar(),
        PillStyle::TopStrip => tab_pill_height_top(),
    };
    surface
        .heightAnchor()
        .constraintEqualToConstant(height)
        .setActive(true);
    // Tiles get their width from the grid row.
    if compact && style == PillStyle::TopStrip {
        let mut width = PINNED_PILL_WIDTH;
        if tab.audio != AudioIndicator::None {
            width += PINNED_PILL_INDICATOR_WIDTH;
        }
        match tab.capture.indicator() {
            CaptureIndicator::None => {}
            CaptureIndicator::Camera | CaptureIndicator::Microphone => {
                width += PINNED_PILL_INDICATOR_WIDTH;
            }
            CaptureIndicator::CameraAndMicrophone => {
                width += PINNED_PILL_INDICATOR_WIDTH + PINNED_PILL_PAIR_EXTRA_WIDTH;
            }
        }
        surface
            .widthAnchor()
            .constraintEqualToConstant(width)
            .setActive(true);
    }

    // A row always leads with an icon (the site's, or the neutral
    // placeholder), so titles line up down the list and every pill of
    // the strip reads the same way. A compact tab without an icon shows
    // its initial alone.
    let icon = match (&tab.icon, compact) {
        (icon, false) => Some(row_icon(icon.as_ref())),
        (Some(icon), true) => Some(row_icon(Some(icon))),
        (None, true) => None,
    };
    // A sleeping tab keeps its icon, at rest like its title.
    let icon = icon.map(|icon| {
        if tab.is_sleeping {
            faded(&icon, SLEEPING_ICON_OPACITY)
        } else {
            icon
        }
    });
    let shown_title = match (&icon, compact) {
        // A compact pinned tab with an icon shows only the icon.
        (Some(_), true) => "",
        (None, true) => tab.badge.as_str(),
        (_, false) => tab.title.as_str(),
    };
    // NSButton puts no gap between image and title; a leading space gives
    // the icon room to breathe. VoiceOver ignores it.
    let shown_title = if icon.is_some() && !compact {
        format!(" {shown_title}")
    } else {
        shown_title.to_string()
    };
    let title = TabTitleButton::new(&shown_title, target, mtm);
    title.set_menu_source(tab.clone(), index);
    if compact {
        // VoiceOver reads the page title, not the initial.
        title.setAccessibilityLabel(Some(&NSString::from_str(&tab.title)));
    }
    if let Some(icon) = &icon {
        title.setImage(Some(icon));
        title.setImagePosition(if compact {
            objc2_app_kit::NSCellImagePosition::ImageOnly
        } else {
            objc2_app_kit::NSCellImagePosition::ImageLeading
        });
        // Icon right before the text, not at the far edge.
        title.setImageHugsTitle(true);
    }
    title.setBordered(false);
    title.setTag(index as isize);
    title.setAlignment(if compact {
        NSTextAlignment::Center
    } else {
        NSTextAlignment::Left
    });
    if let Some(cell) = title.cell() {
        cell.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    }
    let weight = if tab.is_selected {
        Weight::Medium
    } else {
        Weight::Regular
    };
    title.setFont(Some(&controls::font(
        crate::ui::browser_window::sidebar_metrics::TITLE_SIZE,
        weight,
    )));
    // Sleeping tabs are at rest; every other title is primary, and the
    // selected one is set apart by its fill and weight, not by colour.
    let title_color = if tab.is_sleeping && !tab.is_selected {
        colors::TEXT_SECONDARY.color()
    } else {
        colors::TEXT_PRIMARY.color()
    };
    title.setContentTintColor(Some(&title_color));
    // The hover preview already names the tab; a tooltip on top of it
    // would say the same thing twice, over the card.
    if !crate::services::settings::tab_previews() {
        title.setToolTip(Some(&NSString::from_str(&tab.title)));
    }
    // The title takes all free width (pushing the close button to the
    // edge) and shrinks for long titles instead of widening the pill.
    title.setContentHuggingPriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityDefaultLow,
        NSLayoutConstraintOrientation::Horizontal,
    );
    title.setContentCompressionResistancePriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityDefaultLow,
        NSLayoutConstraintOrientation::Horizontal,
    );

    let close = unsafe {
        NSButton::buttonWithImage_target_action(
            &controls::symbol_image("xmark", symbol_size::EXTRA_SMALL, Weight::Semibold, None),
            Some(target),
            Some(sel!(closeTabFromButton:)),
            mtm,
        )
    };
    close.setBordered(false);
    close.setTag(index as isize);
    close.setControlSize(NSControlSize::Small);
    close.setContentTintColor(Some(&colors::TEXT_SECONDARY.color()));
    close.setToolTip(Some(&NSString::from_str(text(Text::CloseTab))));
    // Every tab has one; the spoken label names the tab it closes.
    close.setAccessibilityLabel(Some(&NSString::from_str(&format!(
        "{}: {}",
        text(Text::CloseTab),
        tab.title
    ))));
    close.setContentHuggingPriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityRequired,
        NSLayoutConstraintOrientation::Horizontal,
    );

    let row = NSStackView::new(mtm);
    row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    // Fill (not the default gravity areas) so the title stretches and the
    // close button sits at the trailing edge.
    row.setDistribution(NSStackViewDistribution::Fill);
    row.setSpacing(space::EXTRA_SMALL);
    let side_inset = if compact {
        space::EXTRA_SMALL
    } else {
        crate::ui::browser_window::sidebar_metrics::ROW_INSET
    };
    row.setEdgeInsets(NSEdgeInsets {
        top: 0.0,
        left: side_inset,
        bottom: 0.0,
        right: side_inset,
    });
    row.addArrangedSubview(&title);
    if let Some(capture) = capture_button(tab, index, target, mtm) {
        row.addArrangedSubview(&capture);
    }
    if let Some(speaker) = speaker_button(tab, index, target, mtm) {
        row.addArrangedSubview(&speaker);
    }
    // Pinned tabs have no close button: they are meant to stay, and the
    // tab menu still offers Close Tab. Tiles (the pinned grid and the icon
    // rail) have no room for one either.
    if !tab.is_pinned && style != PillStyle::PinnedTile {
        row.addArrangedSubview(&close);
        surface.set_close_button(&close);
    }
    surface.setContentView(Some(&row));

    // TabRow is an NSBox, which is an NSView; hand it back as one.
    Retained::into_super(Retained::into_super(surface))
}

/// The speaker on a tab playing sound or muted; clicking it toggles mute.
/// The tag is the tab index.
pub(super) fn speaker_button(
    tab: &TabSummary,
    index: usize,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Option<Retained<NSButton>> {
    let (symbol, description, action) = match tab.audio {
        AudioIndicator::None => return None,
        AudioIndicator::Playing => (
            "speaker.wave.2.fill",
            Text::TabPlayingSound,
            Text::MenuMuteTab,
        ),
        AudioIndicator::Muted => ("speaker.slash.fill", Text::TabMuted, Text::MenuUnmuteTab),
    };
    let button = unsafe {
        NSButton::buttonWithImage_target_action(
            &controls::symbol_image(symbol, symbol_size::SMALL, Weight::Semibold, None),
            Some(target),
            Some(sel!(toggleMuteFromTab:)),
            mtm,
        )
    };
    button.setBordered(false);
    button.setTag(index as isize);
    button.setControlSize(NSControlSize::Small);
    button.setContentTintColor(Some(&colors::TEXT_SECONDARY.color()));
    button.setToolTip(Some(&NSString::from_str(&format!(
        "{} — {}",
        text(description),
        text(action)
    ))));
    button.setAccessibilityLabel(Some(&NSString::from_str(&format!(
        "{}: {}",
        text(action),
        tab.title
    ))));
    button.setContentHuggingPriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityRequired,
        NSLayoutConstraintOrientation::Horizontal,
    );
    Some(button)
}

/// The camera or microphone (or both) on a tab whose page holds one
/// (decision 57); clicking it stops the capture. Drawn in red, the one
/// coloured mark a tab row has besides its site icon. The tag is the tab
/// index.
pub(super) fn capture_button(
    tab: &TabSummary,
    index: usize,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Option<Retained<NSButton>> {
    use crate::ui::browser_window::tab_capture;
    let indicator = tab.capture.indicator();
    let image = tab_capture::indicator_image(indicator, symbol_size::SMALL)?;
    let label = tab_capture::indicator_label(indicator)?;
    let button = unsafe {
        NSButton::buttonWithImage_target_action(
            &image,
            Some(target),
            Some(sel!(stopCaptureFromTab:)),
            mtm,
        )
    };
    button.setBordered(false);
    button.setTag(index as isize);
    button.setControlSize(NSControlSize::Small);
    button.setContentTintColor(Some(&tab_capture::indicator_color()));
    button.setToolTip(Some(&NSString::from_str(&label)));
    button.setAccessibilityLabel(Some(&NSString::from_str(&format!(
        "{label}: {}",
        tab.title
    ))));
    button.setContentHuggingPriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityRequired,
        NSLayoutConstraintOrientation::Horizontal,
    );
    Some(button)
}

/// The tab's context menu: Pin/Unpin, Mute/Unmute, Close Tab, and Stop
/// Camera / Stop Microphone while the tab's page holds one. Every item's
/// tag is the tab index.
pub(super) fn tab_menu(
    tab: &TabSummary,
    index: usize,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<objc2_app_kit::NSMenu> {
    let menu = objc2_app_kit::NSMenu::new(mtm);
    let pin = if tab.is_pinned {
        Text::MenuUnpinTab
    } else {
        Text::MenuPinTab
    };
    let mute = if tab.audio == AudioIndicator::Muted {
        Text::MenuUnmuteTab
    } else {
        Text::MenuMuteTab
    };
    let move_menu = (!tab.move_targets.is_empty())
        .then(|| move_to_workspace_menu(&tab.move_targets, index, target, mtm));
    for entry in [
        Some((pin, sel!(togglePinFromTab:))),
        Some((mute, sel!(toggleMuteFromTab:))),
        None,
        Some((Text::MenuCloseTab, sel!(closeTabFromMenu:))),
    ] {
        let Some((title, action)) = entry else {
            menu.addItem(&objc2_app_kit::NSMenuItem::separatorItem(mtm));
            continue;
        };
        let item = unsafe {
            objc2_app_kit::NSMenuItem::initWithTitle_action_keyEquivalent(
                objc2_app_kit::NSMenuItem::alloc(mtm),
                &NSString::from_str(text(title)),
                Some(action),
                &NSString::new(),
            )
        };
        unsafe { item.setTarget(Some(target)) };
        item.setTag(index as isize);
        menu.addItem(&item);
    }
    {
        let item = unsafe {
            objc2_app_kit::NSMenuItem::initWithTitle_action_keyEquivalent(
                objc2_app_kit::NSMenuItem::alloc(mtm),
                &NSString::from_str(text(Text::MenuRenameTab)),
                Some(sel!(renameTabFromMenu:)),
                &NSString::new(),
            )
        };
        unsafe { item.setTarget(Some(target)) };
        item.setTag(index as isize);
        menu.insertItem_atIndex(&item, 2);
    }
    // Right after Pin and Mute: what the page holds can be taken away.
    for device in tab.capture.held_devices().into_iter().rev() {
        let action = match device {
            Device::Camera => sel!(stopCameraFromTab:),
            Device::Microphone => sel!(stopMicrophoneFromTab:),
        };
        menu.insertItem_atIndex(
            &crate::ui::browser_window::folder_views::menu_item(
                text(device.stop_title()),
                action,
                "",
                index as isize,
                target,
                mtm,
            ),
            2,
        );
    }
    if tab.selection_count > 1 {
        let count = tab.selection_count.to_string();
        let mut entries = vec![(Text::MenuCloseTabs, sel!(closeSelectedTabs:))];
        if tab.selection_count <= 4 {
            entries.insert(0, (Text::MenuSplitTabs, sel!(splitSelectedTabs:)));
        }
        for (position, (title, action)) in entries.into_iter().enumerate() {
            let item = unsafe {
                objc2_app_kit::NSMenuItem::initWithTitle_action_keyEquivalent(
                    objc2_app_kit::NSMenuItem::alloc(mtm),
                    &NSString::from_str(&text(title).replace("{count}", &count)),
                    Some(action),
                    &NSString::new(),
                )
            };
            unsafe { item.setTarget(Some(target)) };
            menu.insertItem_atIndex(&item, position as isize);
        }
        menu.insertItem_atIndex(&objc2_app_kit::NSMenuItem::separatorItem(mtm), 2);
    }
    if !tab.is_selected && !tab.is_sleeping {
        let item = unsafe {
            objc2_app_kit::NSMenuItem::initWithTitle_action_keyEquivalent(
                objc2_app_kit::NSMenuItem::alloc(mtm),
                &NSString::from_str(text(Text::MenuSleepTab)),
                Some(sel!(sleepTabFromMenu:)),
                &NSString::new(),
            )
        };
        unsafe { item.setTarget(Some(target)) };
        item.setTag(index as isize);
        menu.insertItem_atIndex(&item, 2);
    }
    if tab.can_split {
        let item = unsafe {
            objc2_app_kit::NSMenuItem::initWithTitle_action_keyEquivalent(
                objc2_app_kit::NSMenuItem::alloc(mtm),
                &NSString::from_str(text(Text::MenuOpenInSplitView)),
                Some(sel!(openTabInSplitView:)),
                &NSString::new(),
            )
        };
        unsafe { item.setTarget(Some(target)) };
        item.setTag(index as isize);
        menu.insertItem_atIndex(&item, 2);
    }
    if !tab.route_choices.is_empty() {
        let item = objc2_app_kit::NSMenuItem::new(mtm);
        item.setTitle(&NSString::from_str(text(Text::MenuRouteSite)));
        item.setSubmenu(Some(&route_menu(tab, index, target, mtm)));
        menu.insertItem_atIndex(&item, 2);
    }
    if tab.can_go_home {
        menu.insertItem_atIndex(
            &crate::ui::browser_window::folder_views::menu_item(
                text(Text::MenuGoToPinnedHome),
                sel!(goToPinnedHome:),
                "",
                index as isize,
                target,
                mtm,
            ),
            0,
        );
    }
    if tab.offers_essentials {
        let title = if tab.is_essential {
            Text::MenuRemoveFromEssentials
        } else {
            Text::MenuAddToEssentials
        };
        menu.insertItem_atIndex(
            &crate::ui::browser_window::folder_views::menu_item(
                text(title),
                sel!(toggleEssentialFromTab:),
                "",
                index as isize,
                target,
                mtm,
            ),
            2,
        );
    }
    if let Some(choices) = &tab.folder_choices {
        let own = tab.folder.as_ref().map(|folder| folder.id.as_str());
        if own.is_some() {
            menu.insertItem_atIndex(
                &crate::ui::browser_window::folder_views::menu_item(
                    text(Text::FolderRemoveTab),
                    sel!(removeTabFromFolder:),
                    "",
                    index as isize,
                    target,
                    mtm,
                ),
                2,
            );
        }
        let item = objc2_app_kit::NSMenuItem::new(mtm);
        item.setTitle(&NSString::from_str(text(Text::FolderAddTo)));
        item.setSubmenu(Some(
            &crate::ui::browser_window::folder_views::add_to_folder_menu(
                choices, own, index, target, mtm,
            ),
        ));
        menu.insertItem_atIndex(&item, 2);
        if tab.selection_count > 1 {
            let title =
                text(Text::FolderNewWithTabs).replace("{count}", &tab.selection_count.to_string());
            menu.insertItem_atIndex(
                &crate::ui::browser_window::folder_views::menu_item(
                    &title,
                    sel!(newFolderFromTab:),
                    "",
                    index as isize,
                    target,
                    mtm,
                ),
                2,
            );
        }
    }
    if tab.can_move_to_new_window {
        // Above the separator, after Pin and Mute: the tab keeps its
        // page and gets a window of its own (decision 57).
        menu.insertItem_atIndex(
            &crate::ui::browser_window::folder_views::menu_item(
                text(Text::TabMenuMoveToNewWindow),
                sel!(moveTabToNewWindowFromMenu:),
                "",
                index as isize,
                target,
                mtm,
            ),
            2,
        );
    }
    if let Some(move_menu) = move_menu {
        // Above the separator, after Pin and Mute.
        let item = objc2_app_kit::NSMenuItem::new(mtm);
        item.setTitle(&NSString::from_str(text(Text::MenuMoveToWorkspace)));
        item.setSubmenu(Some(&move_menu));
        menu.insertItem_atIndex(&item, 2);
    }
    menu
}
