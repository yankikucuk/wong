//! The views that show a window's tabs: the horizontal strip under the
//! toolbar (top layout) and the vertical list in the sidebar (sidebar layout).
//!
//! Both are rebuilt from the tab list on every change. A window rarely holds
//! more than a few dozen tabs, so recreating a handful of buttons is cheaper
//! to reason about than diffing. Every tab is the same "pill" view in both
//! layouts: a rounded surface (tinted when selected), the page title and a
//! close button. Clicks go to the window controller with the tab index in the
//! button's tag.
//!
//! Rows are slim (decision 36): the selected tab is a filled surface,
//! others light up under the pointer, and the close button only shows on
//! the selected tab and under the pointer (it keeps its space, so titles do
//! not move). Tabs show the site's icon when one was loaded
//! (`site_icons`).
//!
//! Pinned tabs (decision 35, 10c) are compact: in the top strip a narrow
//! pill with the site's initial, in the sidebar a shorter row; neither has
//! a close button. A speaker button appears on tabs playing sound and on
//! muted tabs. Right-click (or Control-click) on a tab opens its menu: pin,
//! mute, close.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AllocAnyThread, DefinedClass, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSBox, NSBoxType, NSButton, NSColor, NSControl, NSControlSize, NSCursor,
    NSEvent, NSEventMask, NSEventType, NSFont, NSFontWeightMedium, NSFontWeightRegular,
    NSFontWeightSemibold, NSImage, NSImageSymbolConfiguration, NSLayoutAttribute,
    NSLayoutConstraintOrientation, NSLineBreakMode, NSScrollView, NSStackView,
    NSStackViewDistribution, NSTextAlignment, NSTextField, NSTitlebarAccessoryViewController,
    NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSSize, NSString};

use super::tab_audio::AudioIndicator;
use crate::localization::{Text, text};
use crate::services::library::{BookmarkNode, NodeKind};

/// Height of the strip under the toolbar in the top layout.
const TAB_STRIP_HEIGHT: f64 = 36.0;
const TAB_PILL_HEIGHT_TOP: f64 = 28.0;
const TAB_PILL_HEIGHT_SIDEBAR: f64 = super::sidebar_metrics::TAB_ROW_HEIGHT;
const TAB_CORNER_RADIUS: f64 = 8.0;
/// Width of a pinned tab in the top strip, without and with a speaker.
const PINNED_PILL_WIDTH: f64 = 40.0;
const PINNED_PILL_WIDTH_WITH_SPEAKER: f64 = 60.0;
/// Pinned rows in the sidebar are a little shorter than ordinary ones.
const PINNED_PILL_HEIGHT_SIDEBAR: f64 = super::sidebar_metrics::PINNED_ROW_HEIGHT;
/// Pinned tabs in the sidebar are tiles in a grid above the tab list
/// (decision 36, like Zen's "Essentials").
const PINNED_GRID_COLUMNS: usize = 4;
const PINNED_TILE_HEIGHT: f64 = 40.0;
const PINNED_TILE_ICON_SIZE: f64 = 20.0;
/// Site icons in tab rows, in points.
const SITE_ICON_SIZE: f64 = 16.0;

/// How strongly the workspace colour fills the selected row.
const SELECTED_ACCENT_ALPHA: f64 = 0.24;

/// State of one tab row: whether it is the selected tab and its close
/// button, which is only visible on the selected row and under the pointer.
pub struct TabRowIvars {
    is_selected: std::cell::Cell<bool>,
    /// The tab this row shows, for working out where a dragged tab lands.
    pub(super) tab_index: usize,
    close: std::cell::OnceCell<Retained<NSButton>>,
    /// The shown workspace's colour for the selected fill (decision 43);
    /// `None` keeps the system's quiet grey.
    accent: Option<Retained<NSColor>>,
}

define_class!(
    /// The surface of one tab: tinted when selected, lighter under the
    /// pointer, showing its close button only then.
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
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.show_hover(false);
        }
    }
);

impl TabRow {
    fn new(
        is_selected: bool,
        tab_index: usize,
        accent: Option<Retained<NSColor>>,
        mtm: MainThreadMarker,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(TabRowIvars {
            is_selected: std::cell::Cell::new(is_selected),
            tab_index,
            close: std::cell::OnceCell::new(),
            accent,
        });
        let row: Retained<Self> = unsafe { msg_send![super(this), init] };
        row.show_hover(false);
        row
    }

    fn set_close_button(&self, close: &NSButton) {
        let _ = self.ivars().close.set(close.retain());
        self.show_hover(false);
    }

    fn show_hover(&self, hovered: bool) {
        let selected = self.ivars().is_selected.get();
        let fill = if selected {
            match &self.ivars().accent {
                Some(accent) => accent.colorWithAlphaComponent(SELECTED_ACCENT_ALPHA),
                None => NSColor::unemphasizedSelectedContentBackgroundColor(),
            }
        } else if hovered {
            NSColor::quaternarySystemFillColor()
        } else {
            NSColor::clearColor()
        };
        self.setFillColor(&fill);
        if let Some(close) = self.ivars().close.get() {
            close.setAlphaValue(if selected || hovered { 1.0 } else { 0.0 });
        }
    }
}

/// What one tab pill shows.
pub struct TabSummary {
    pub title: String,
    pub is_selected: bool,
    pub is_pinned: bool,
    /// Shared by every workspace (decision 42); outlined in the grid.
    pub is_essential: bool,
    /// The shown workspace's colour, when it has one (decision 43).
    pub accent: Option<Retained<NSColor>>,
    /// A pinned tab away from the address it was pinned on.
    pub can_go_home: bool,
    /// Whether the menu offers Essentials (standard windows only).
    pub offers_essentials: bool,
    /// How many tabs are selected together when this one is among them
    /// (⌘/⇧-click; decision 39), else 0.
    pub selection_count: usize,
    /// Asleep (decision 39): shown dimmed; selecting it loads it again.
    pub is_sleeping: bool,
    /// Whether the tab menu offers Open in Split View (not the selected
    /// tab, not already in its group, group not full).
    pub can_split: bool,
    /// The site's initial, shown instead of the title on compact pinned
    /// tabs without a site icon (see `pinned_badge`).
    pub badge: String,
    pub audio: AudioIndicator,
    /// The site's icon, once loaded.
    pub icon: Option<Retained<NSImage>>,
    /// Workspaces this tab can move to (id, name), shared by all tabs of a
    /// window; empty in private windows and with one workspace.
    pub move_targets: std::rc::Rc<Vec<(String, String)>>,
    /// Workspaces the tab's site can be routed to (id, name); empty when
    /// routing does not apply (private window, one workspace, no site).
    pub route_choices: std::rc::Rc<Vec<(String, String)>>,
    /// The workspace the tab's site is routed to now.
    pub routed_to: Option<String>,
    /// The tab's folder (decision 39), shared by the folder's tabs.
    pub folder: Option<std::rc::Rc<super::folder_views::FolderSummary>>,
    /// Folders of the shown workspace (id, name) for Add to Folder; `None`
    /// where folders do not apply (pinned tabs, the top layout).
    pub folder_choices: Option<std::rc::Rc<Vec<(String, String)>>>,
}

/// The letter a pinned tab shows while it has no site icon: the first
/// letter or digit of the host without a leading "www.", or of the title
/// when there is no host.
pub fn pinned_badge(host: Option<&str>, title: &str) -> String {
    let source = host
        .map(|host| host.strip_prefix("www.").unwrap_or(host))
        .filter(|host| !host.is_empty())
        .unwrap_or(title);
    source
        .chars()
        .find(|character| character.is_alphanumeric())
        .map(|character| character.to_uppercase().collect())
        .unwrap_or_else(|| "•".to_string())
}

define_class!(
    /// A view whose origin is at the top left, so a stack view inside a
    /// scroll view starts at the top instead of the bottom.
    // SAFETY: NSView allows subclassing and FlippedView adds no state.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongFlippedView"]
    pub struct FlippedView;

    impl FlippedView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }
    }
);

impl FlippedView {
    pub(super) fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}

/// How far (in points) the mouse must move before a press becomes a drag.
const DRAG_THRESHOLD: f64 = 4.0;

define_class!(
    /// A tab's title. A click selects the tab (through the normal button
    /// action, so keyboard and VoiceOver "press" keep working); dragging it
    /// along the strip or the sidebar list moves the tab, and the controller
    /// receives `moveTabFrom:to:` when the mouse is released.
    // SAFETY: NSButton allows subclassing; the class adds no state.
    #[unsafe(super(NSButton, NSControl, NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongTabTitleButton"]
    pub struct TabTitleButton;

    impl TabTitleButton {
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            // Control-click is a right click on the Mac: show the tab menu.
            let flags = event.modifierFlags();
            let control = flags.contains(objc2_app_kit::NSEventModifierFlags::Control);
            let command = flags.contains(objc2_app_kit::NSEventModifierFlags::Command);
            let shift = flags.contains(objc2_app_kit::NSEventModifierFlags::Shift);
            match self.menu() {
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
            let _: Option<Retained<AnyObject>> =
                unsafe { msg_send![&*target, performSelector: action, withObject: self] };
        }
    }

    fn new(title: &str, target: &AnyObject, mtm: MainThreadMarker) -> Retained<Self> {
        let button: Retained<Self> = unsafe { msg_send![Self::alloc(mtm), init] };
        button.setTitle(&NSString::from_str(title));
        unsafe {
            button.setTarget(Some(target));
            button.setAction(Some(sel!(selectTabFromButton:)));
        }
        button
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
                    pill.setAlphaValue(0.55);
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
            .filter_map(|view| super::folder_views::first_tab_index(&view))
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

/// Where a dragged pill lands: the number of other pills before the drop
/// point along the stack's direction.
/// How many tabs come before `point` in `stack`, not counting `dragged`.
/// A folder block counts as all of its tabs (`folder_views::tab_weight`).
fn drop_index(stack: &NSStackView, dragged: &NSView, point: objc2_foundation::NSPoint) -> usize {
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
        .map(|view| super::folder_views::tab_weight(&view))
        .sum()
}

/// The top layout's tab strip, hosted as a titlebar accessory so it sits
/// inside the window's glass titlebar area right under the toolbar.
pub struct TabStrip {
    pub accessory: Retained<NSTitlebarAccessoryViewController>,
    pub stack: Retained<NSStackView>,
}

/// Where the New Tab row's symbol starts, matching tab titles.
const NEW_TAB_INSET: f64 = 8.0;
/// Space between the sidebar edges and its rows.
const SIDEBAR_PADDING: f64 = 10.0;
/// Room for the close, minimise and zoom buttons at the top left, until
/// the window controller measures the real buttons (`align_navigation_row`).
const WINDOW_BUTTONS_WIDTH: f64 = 78.0;
/// The window buttons' centre line below the top, until measured.
const NAVIGATION_ROW_CENTRE: f64 = 16.0;

pub fn make_tab_strip(mtm: MainThreadMarker) -> TabStrip {
    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    // Unpinned tabs get equal widths from constraints made in `rebuild`
    // (one tab fills the strip, many share it, like Safari); pinned tabs
    // keep their compact width, which FillEqually would not allow.
    stack.setDistribution(NSStackViewDistribution::Fill);
    stack.setSpacing(4.0);
    stack.setEdgeInsets(NSEdgeInsets {
        top: 2.0,
        left: 8.0,
        bottom: 6.0,
        right: 8.0,
    });
    stack.setFrameSize(NSSize::new(800.0, TAB_STRIP_HEIGHT));

    let accessory = NSTitlebarAccessoryViewController::new(mtm);
    accessory.setView(&stack);
    accessory.setLayoutAttribute(NSLayoutAttribute::Bottom);
    TabStrip { accessory, stack }
}

/// The sidebar layout's tab list: a scrolling vertical stack with a "New Tab"
/// button underneath.
pub struct TabSidebar {
    pub root: Retained<NSView>,
    /// Pinned tabs as tiles, above the list; hidden when none are pinned.
    pub pinned_grid: Retained<NSStackView>,
    pub stack: Retained<NSStackView>,
    pub new_tab_button: Retained<NSButton>,
    /// "Bookmarks" heading above the top-level bookmarks; hidden when there
    /// are none.
    pub bookmarks_heading: Retained<NSTextField>,
    pub bookmarks_stack: Retained<NSStackView>,
    /// Navigation, address and accessory rows (the single toolbar).
    pub controls: super::sidebar_controls::SidebarControls,
    /// The shown workspace's name, above the tabs (decision 37).
    pub workspace_title: Retained<NSTextField>,
    /// One button per workspace and "+", above New Tab.
    pub workspace_switcher: Retained<NSStackView>,
    /// Holds the media card when a hidden tab plays sound (decision 39).
    pub media_slot: Retained<NSStackView>,
    /// The tab list's scroll view (up-down swipes are handed to it by
    /// `workspace_swipe`).
    pub scroll: Retained<NSScrollView>,
    /// Where the navigation row sits beside the window buttons.
    pub navigation_centre: Retained<objc2_app_kit::NSLayoutConstraint>,
    pub navigation_leading: Retained<objc2_app_kit::NSLayoutConstraint>,
}

pub fn make_tab_sidebar(target: &AnyObject, mtm: MainThreadMarker) -> TabSidebar {
    let root = NSView::new(mtm);
    root.setFrameSize(NSSize::new(240.0, 600.0));

    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setSpacing(super::sidebar_metrics::ROW_GAP);
    stack.setTranslatesAutoresizingMaskIntoConstraints(false);

    let bookmarks_heading =
        NSTextField::labelWithString(&NSString::from_str(text(Text::MenuBookmarks)), mtm);
    bookmarks_heading.setFont(Some(&NSFont::systemFontOfSize_weight(
        super::sidebar_metrics::HEADING_SIZE,
        unsafe { NSFontWeightSemibold },
    )));
    bookmarks_heading.setTextColor(Some(&NSColor::tertiaryLabelColor()));

    let bookmarks_stack = NSStackView::new(mtm);
    bookmarks_stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    bookmarks_stack.setAlignment(NSLayoutAttribute::Leading);
    bookmarks_stack.setSpacing(0.0);
    // Lines the heading and rows up with the tab titles.
    bookmarks_stack.setEdgeInsets(NSEdgeInsets {
        top: 0.0,
        left: 10.0,
        bottom: 0.0,
        right: 0.0,
    });
    bookmarks_stack.addArrangedSubview(&bookmarks_heading);
    bookmarks_stack.setCustomSpacing_afterView(4.0, &bookmarks_heading);

    let pinned_grid = NSStackView::new(mtm);
    pinned_grid.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    pinned_grid.setSpacing(6.0);
    pinned_grid.setHidden(true);

    let workspace_title = NSTextField::labelWithString(&NSString::new(), mtm);
    workspace_title.setFont(Some(&NSFont::systemFontOfSize_weight(
        super::sidebar_metrics::HEADING_SIZE,
        unsafe { NSFontWeightSemibold },
    )));
    workspace_title.setTextColor(Some(&NSColor::secondaryLabelColor()));
    workspace_title.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);

    // Workspace name, pinned tiles, tabs, then the bookmarks section.
    let content = NSStackView::new(mtm);
    content.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    content.setAlignment(NSLayoutAttribute::Leading);
    content.setSpacing(6.0);
    content.setTranslatesAutoresizingMaskIntoConstraints(false);
    content.addArrangedSubview(&workspace_title);
    content.setCustomSpacing_afterView(8.0, &workspace_title);
    content.addArrangedSubview(&pinned_grid);
    content.addArrangedSubview(&stack);
    content.addArrangedSubview(&bookmarks_stack);
    content.setCustomSpacing_afterView(12.0, &pinned_grid);
    pinned_grid
        .widthAnchor()
        .constraintEqualToAnchor(&content.widthAnchor())
        .setActive(true);
    content.setCustomSpacing_afterView(18.0, &stack);
    stack
        .widthAnchor()
        .constraintEqualToAnchor(&content.widthAnchor())
        .setActive(true);
    bookmarks_stack
        .widthAnchor()
        .constraintEqualToAnchor(&content.widthAnchor())
        .setActive(true);

    let document = FlippedView::new(mtm);
    document.setTranslatesAutoresizingMaskIntoConstraints(false);
    document.addSubview(&content);

    let scroll = NSScrollView::new(mtm);
    scroll.setDrawsBackground(false);
    scroll.setHasVerticalScroller(true);
    scroll.setAutohidesScrollers(true);
    // Nothing scrolls sideways here; without the rubber band, sideways
    // swipes go on to the sidebar root (workspace switching).
    scroll.setHorizontalScrollElasticity(objc2_app_kit::NSScrollElasticity::None);
    scroll.setTranslatesAutoresizingMaskIntoConstraints(false);
    scroll.setDocumentView(Some(&document));

    let new_tab_button = unsafe {
        NSButton::buttonWithTitle_image_target_action(
            &NSString::from_str(text(Text::MenuNewTab)),
            &symbol_image("plus", 12.0, mtm),
            Some(target),
            Some(sel!(newTab:)),
            mtm,
        )
    };
    new_tab_button.setBordered(false);
    // Otherwise VoiceOver reads the symbol's built-in English name ("add").
    new_tab_button.setAccessibilityLabel(Some(&NSString::from_str(text(Text::MenuNewTab))));
    new_tab_button.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
    new_tab_button.setImagePosition(objc2_app_kit::NSCellImagePosition::ImageLeading);
    new_tab_button.setTranslatesAutoresizingMaskIntoConstraints(false);
    // New Tab is the last row of the tab list (decision 43), as in Zen and
    // Arc, which keeps the footer to one line.
    // Its symbol lines up with the tabs' titles (a tab row's inner inset).
    let new_tab_row = NSView::new(mtm);
    new_tab_row.addSubview(&new_tab_button);
    activate(&[
        new_tab_row
            .heightAnchor()
            .constraintEqualToConstant(super::sidebar_metrics::TAB_ROW_HEIGHT),
        new_tab_button
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&new_tab_row.leadingAnchor(), NEW_TAB_INSET),
        new_tab_button
            .centerYAnchor()
            .constraintEqualToAnchor(&new_tab_row.centerYAnchor()),
    ]);
    content.insertArrangedSubview_atIndex(&new_tab_row, 3);
    content.setCustomSpacing_afterView(super::sidebar_metrics::ROW_GAP, &stack);
    content.setCustomSpacing_afterView(18.0, &new_tab_row);

    let controls = super::sidebar_controls::SidebarControls::new(target, mtm);
    let workspace_switcher = NSStackView::new(mtm);
    workspace_switcher.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    workspace_switcher.setSpacing(4.0);
    workspace_switcher.setTranslatesAutoresizingMaskIntoConstraints(false);
    root.addSubview(&workspace_switcher);
    let media_slot = NSStackView::new(mtm);
    media_slot.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    media_slot.setTranslatesAutoresizingMaskIntoConstraints(false);
    root.addSubview(&media_slot);
    root.addSubview(&controls.navigation_row);
    root.addSubview(&controls.address_row);
    root.addSubview(&controls.accessory_row);
    root.addSubview(&scroll);

    // The window has no toolbar in this layout: the navigation row shares
    // the title bar with the window buttons, on their centre line and right
    // of them (decision 43; adjusted to the measured buttons).
    let navigation_centre = controls
        .navigation_row
        .centerYAnchor()
        .constraintEqualToAnchor_constant(&root.topAnchor(), NAVIGATION_ROW_CENTRE);
    let navigation_leading = controls
        .navigation_row
        .leadingAnchor()
        .constraintEqualToAnchor_constant(&root.leadingAnchor(), WINDOW_BUTTONS_WIDTH);
    let clip = scroll.contentView();
    activate(&[
        navigation_centre.clone(),
        navigation_leading.clone(),
        controls
            .navigation_row
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&root.trailingAnchor(), -SIDEBAR_PADDING),
        controls
            .address_row
            .topAnchor()
            .constraintEqualToAnchor_constant(&controls.navigation_row.bottomAnchor(), 8.0),
        controls
            .address_row
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&root.leadingAnchor(), SIDEBAR_PADDING),
        controls
            .address_row
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&root.trailingAnchor(), -SIDEBAR_PADDING),
        // One-line footer (decision 43): downloads and extensions on the
        // left, workspaces in the middle.
        controls
            .accessory_row
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&root.leadingAnchor(), SIDEBAR_PADDING),
        controls
            .accessory_row
            .centerYAnchor()
            .constraintEqualToAnchor(&workspace_switcher.centerYAnchor()),
        scroll
            .topAnchor()
            .constraintEqualToAnchor_constant(&controls.address_row.bottomAnchor(), 10.0),
        scroll
            .leadingAnchor()
            .constraintEqualToAnchor(&root.leadingAnchor()),
        scroll
            .trailingAnchor()
            .constraintEqualToAnchor(&root.trailingAnchor()),
        scroll
            .bottomAnchor()
            .constraintEqualToAnchor_constant(&media_slot.topAnchor(), -6.0),
        media_slot
            .bottomAnchor()
            .constraintEqualToAnchor_constant(&workspace_switcher.topAnchor(), -6.0),
        media_slot
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&root.leadingAnchor(), SIDEBAR_PADDING),
        media_slot
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&root.trailingAnchor(), -SIDEBAR_PADDING),
        workspace_switcher
            .bottomAnchor()
            .constraintEqualToAnchor_constant(&root.bottomAnchor(), -12.0),
        workspace_switcher
            .centerXAnchor()
            .constraintEqualToAnchor(&root.centerXAnchor()),
        // The document view is as wide as the visible area and as tall as
        // its tabs.
        document
            .topAnchor()
            .constraintEqualToAnchor(&clip.topAnchor()),
        document
            .leadingAnchor()
            .constraintEqualToAnchor(&clip.leadingAnchor()),
        document
            .widthAnchor()
            .constraintEqualToAnchor(&clip.widthAnchor()),
        content
            .topAnchor()
            .constraintEqualToAnchor(&document.topAnchor()),
        content
            .bottomAnchor()
            .constraintEqualToAnchor(&document.bottomAnchor()),
        content
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&document.leadingAnchor(), 10.0),
        content
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&document.trailingAnchor(), -10.0),
    ]);

    TabSidebar {
        root,
        pinned_grid,
        stack,
        new_tab_button,
        bookmarks_heading,
        bookmarks_stack,
        controls,
        workspace_title,
        workspace_switcher,
        media_slot,
        scroll,
        navigation_centre,
        navigation_leading,
    }
}

/// Refills the sidebar's workspace parts: the shown workspace's name above
/// the tabs, and at the bottom one button per workspace (the shown one
/// highlighted; right-click to edit or delete) plus "+". Private windows,
/// which have no workspaces, get neither.
pub fn rebuild_workspaces(
    sidebar: &TabSidebar,
    workspaces: &[crate::model::workspaces::Workspace],
    shown: Option<&str>,
    target: &AnyObject,
    mtm: MainThreadMarker,
) {
    let switcher = &sidebar.workspace_switcher;
    for old in switcher.arrangedSubviews().iter() {
        switcher.removeArrangedSubview(&old);
        old.removeFromSuperview();
    }
    let Some(shown) = shown else {
        sidebar.workspace_title.setHidden(true);
        return;
    };
    let shown_workspace = workspaces.iter().find(|workspace| workspace.id == shown);
    let title = shown_workspace
        .map(|workspace| workspace.name.as_str())
        .unwrap_or_default();
    // The workspace's container, if it has one (decision 38).
    let containers = crate::services::settings::containers();
    let container = shown_workspace.and_then(|workspace| containers.get(&workspace.container));
    sidebar
        .workspace_title
        .setAttributedStringValue(&workspace_heading(title, container));
    // One workspace without a container needs no heading.
    sidebar
        .workspace_title
        .setHidden(workspaces.len() < 2 && container.is_none());

    for workspace in workspaces {
        let is_shown = workspace.id == shown;
        let button = unsafe {
            NSButton::buttonWithImage_target_action(
                &symbol_image(&workspace.symbol, 12.0, mtm),
                Some(target),
                Some(sel!(switchWorkspaceFromButton:)),
                mtm,
            )
        };
        button.setBordered(is_shown);
        button.setBezelStyle(objc2_app_kit::NSBezelStyle::Glass);
        objc2_app_kit::NSUserInterfaceItemIdentification::setIdentifier(
            &*button,
            Some(&NSString::from_str(&workspace.id)),
        );
        button.setToolTip(Some(&NSString::from_str(&workspace.name)));
        button.setAccessibilityLabel(Some(&NSString::from_str(&workspace.name)));
        // A coloured workspace's icon is its colour (decision 39).
        let tint = match (workspace.color.is_empty(), is_shown) {
            (false, true) => crate::ui::dialogs::container_ui::color(&workspace.color),
            (false, false) => crate::ui::dialogs::container_ui::color(&workspace.color)
                .colorWithAlphaComponent(0.6),
            (true, true) => NSColor::labelColor(),
            (true, false) => NSColor::tertiaryLabelColor(),
        };
        button.setContentTintColor(Some(&tint));
        if is_shown {
            unsafe { button.setMenu(Some(&workspace_menu(target, mtm))) };
        }
        switcher.addArrangedSubview(&button);
    }
    let add = unsafe {
        NSButton::buttonWithImage_target_action(
            &symbol_image("plus", 11.0, mtm),
            Some(target),
            Some(sel!(newWorkspace:)),
            mtm,
        )
    };
    add.setBordered(false);
    add.setContentTintColor(Some(&NSColor::tertiaryLabelColor()));
    add.setToolTip(Some(&NSString::from_str(text(Text::MenuNewWorkspace))));
    add.setAccessibilityLabel(Some(&NSString::from_str(text(Text::MenuNewWorkspace))));
    switcher.addArrangedSubview(&add);
}

/// "Always Open This Site In": one item per workspace (the current route
/// checked) and "Any Workspace" to remove the route. Tags are the tab
/// index; identifiers the workspace id (empty for any).
fn route_menu(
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
fn move_to_workspace_menu(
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

/// "Name" or "Name  ●  Container", the dot in the container's colour.
fn workspace_heading(
    name: &str,
    container: Option<&crate::model::containers::Container>,
) -> Retained<objc2_foundation::NSAttributedString> {
    use objc2_foundation::{NSMutableAttributedString, NSRange};
    let prefix = format!("{name}  ");
    let text = match container {
        Some(container) => format!("{prefix}●  {}", container.name),
        None => name.to_string(),
    };
    let heading = NSMutableAttributedString::initWithString(
        NSMutableAttributedString::alloc(),
        &NSString::from_str(&text),
    );
    let whole = NSRange::new(0, text.encode_utf16().count());
    unsafe {
        heading.addAttribute_value_range(
            objc2_app_kit::NSFontAttributeName,
            &NSFont::systemFontOfSize_weight(
                super::sidebar_metrics::HEADING_SIZE,
                NSFontWeightSemibold,
            ),
            whole,
        );
        heading.addAttribute_value_range(
            objc2_app_kit::NSForegroundColorAttributeName,
            &NSColor::secondaryLabelColor(),
            whole,
        );
        if let Some(container) = container {
            heading.addAttribute_value_range(
                objc2_app_kit::NSForegroundColorAttributeName,
                &crate::ui::dialogs::container_ui::color(&container.color),
                NSRange::new(prefix.encode_utf16().count(), 1),
            );
        }
    }
    Retained::into_super(heading)
}

/// Right-click menu of the shown workspace's button: edit, delete.
fn workspace_menu(target: &AnyObject, mtm: MainThreadMarker) -> Retained<objc2_app_kit::NSMenu> {
    let menu = objc2_app_kit::NSMenu::new(mtm);
    for (title, action) in [
        (Text::MenuEditWorkspace, sel!(editWorkspace:)),
        (Text::MenuDeleteWorkspace, sel!(deleteWorkspace:)),
    ] {
        let item = unsafe {
            objc2_app_kit::NSMenuItem::initWithTitle_action_keyEquivalent(
                objc2_app_kit::NSMenuItem::alloc(mtm),
                &NSString::from_str(text(title)),
                Some(action),
                &NSString::new(),
            )
        };
        unsafe { item.setTarget(Some(target)) };
        menu.addItem(&item);
    }
    menu
}

/// Replaces the sidebar's bookmark rows with one per top-level bookmark or
/// folder. Each row is a button whose tag is the node id; clicks go to the
/// controller's `openSidebarBookmark:`.
pub fn rebuild_bookmarks(
    sidebar: &TabSidebar,
    nodes: &[BookmarkNode],
    target: &AnyObject,
    mtm: MainThreadMarker,
) {
    let stack = &sidebar.bookmarks_stack;
    // The first arranged view is the heading; the rest are rows.
    for old in stack.arrangedSubviews().iter().skip(1) {
        stack.removeArrangedSubview(&old);
        old.removeFromSuperview();
    }
    sidebar.bookmarks_heading.setHidden(nodes.is_empty());
    sidebar
        .bookmarks_heading
        .setStringValue(&NSString::from_str(text(Text::MenuBookmarks)));
    for node in nodes {
        let symbol = match node.kind {
            NodeKind::Folder => "folder",
            NodeKind::Bookmark => "star",
        };
        let button = unsafe {
            NSButton::buttonWithTitle_image_target_action(
                &NSString::from_str(&node.title),
                &symbol_image(symbol, 11.0, mtm),
                Some(target),
                Some(sel!(openSidebarBookmark:)),
                mtm,
            )
        };
        button.setBordered(false);
        button.setTag(node.id as isize);
        button.setImagePosition(objc2_app_kit::NSCellImagePosition::ImageLeading);
        button.setAlignment(NSTextAlignment::Left);
        button.setFont(Some(&NSFont::systemFontOfSize(
            super::sidebar_metrics::ENTRY_SIZE,
        )));
        button.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        if let Some(cell) = button.cell() {
            cell.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        }
        if let Some(url) = &node.url {
            button.setToolTip(Some(&NSString::from_str(url)));
        }
        button
            .heightAnchor()
            .constraintEqualToConstant(26.0)
            .setActive(true);
        stack.addArrangedSubview(&button);
        button
            .widthAnchor()
            .constraintEqualToAnchor_constant(&stack.widthAnchor(), -16.0)
            .setActive(true);
    }
}

/// Replaces the pills in `stack` with one per tab.
/// `first_index` is the tab index of `tabs[0]` (the sidebar list starts
/// after the pinned tabs, which have their own grid).
pub fn rebuild(
    stack: &NSStackView,
    tabs: &[TabSummary],
    orientation: NSUserInterfaceLayoutOrientation,
    first_index: usize,
    target: &AnyObject,
    mtm: MainThreadMarker,
) {
    for old in stack.arrangedSubviews().iter() {
        stack.removeArrangedSubview(&old);
        old.removeFromSuperview();
    }
    let horizontal = orientation == NSUserInterfaceLayoutOrientation::Horizontal;
    let style = if horizontal {
        PillStyle::TopStrip
    } else {
        PillStyle::SidebarList
    };
    // Unpinned tabs share the strip's free width equally (like Safari);
    // pinned ones keep their compact width.
    let mut first_unpinned: Option<Retained<NSView>> = None;
    if !horizontal {
        rebuild_sidebar_list(stack, tabs, first_index, target, mtm);
        return;
    }
    for (offset, tab) in tabs.iter().enumerate() {
        let pill = make_pill(tab, first_index + offset, style, target, mtm);
        stack.addArrangedSubview(&pill);
        if !horizontal {
            pill.widthAnchor()
                .constraintEqualToAnchor_constant(&stack.widthAnchor(), 0.0)
                .setActive(true);
        } else if !tab.is_pinned {
            match &first_unpinned {
                Some(first) => pill
                    .widthAnchor()
                    .constraintEqualToAnchor(&first.widthAnchor())
                    .setActive(true),
                None => first_unpinned = Some(pill.clone()),
            }
        }
    }
    if horizontal && first_unpinned.is_none() {
        // Only pinned tabs: an empty view takes the rest of the strip so
        // the compact pills keep their width.
        let filler = NSView::new(mtm);
        filler.setContentHuggingPriority_forOrientation(
            1.0,
            NSLayoutConstraintOrientation::Horizontal,
        );
        stack.addArrangedSubview(&filler);
    }
}

/// Fills the sidebar's tab list: one row per tab, and a block with a
/// header for each run of tabs in the same folder (`folder_views`). A
/// closed folder shows only its tab that is on screen.
fn rebuild_sidebar_list(
    stack: &NSStackView,
    tabs: &[TabSummary],
    first_index: usize,
    target: &AnyObject,
    mtm: MainThreadMarker,
) {
    let mut offset = 0;
    while offset < tabs.len() {
        let tab = &tabs[offset];
        let Some(folder) = tab.folder.clone() else {
            let pill = make_pill(
                tab,
                first_index + offset,
                PillStyle::SidebarList,
                target,
                mtm,
            );
            stack.addArrangedSubview(&pill);
            pill.widthAnchor()
                .constraintEqualToAnchor(&stack.widthAnchor())
                .setActive(true);
            offset += 1;
            continue;
        };
        let run = tabs[offset..]
            .iter()
            .take_while(|other| other.folder.as_ref().is_some_and(|f| f.id == folder.id))
            .count();
        let pills: Vec<Retained<NSView>> = (offset..offset + run)
            .filter(|position| !folder.collapsed || tabs[*position].is_selected)
            .map(|position| {
                make_pill(
                    &tabs[position],
                    first_index + position,
                    PillStyle::SidebarList,
                    target,
                    mtm,
                )
            })
            .collect();
        super::folder_views::add_folder_block(
            stack,
            &folder,
            first_index + offset,
            run,
            pills,
            target,
            mtm,
        );
        offset += run;
    }
}

/// Replaces the sidebar's pinned-tab grid with one tile per pinned tab,
/// [`PINNED_GRID_COLUMNS`] to a row. `tabs` are the pinned tabs, which are
/// always the first tabs, so their indices start at 0. The grid hides when
/// there are none.
pub fn rebuild_pinned_grid(
    grid: &NSStackView,
    tabs: &[TabSummary],
    target: &AnyObject,
    mtm: MainThreadMarker,
) {
    for old in grid.arrangedSubviews().iter() {
        grid.removeArrangedSubview(&old);
        old.removeFromSuperview();
    }
    grid.setHidden(tabs.is_empty());
    for (row_number, row_tabs) in tabs.chunks(PINNED_GRID_COLUMNS).enumerate() {
        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setDistribution(NSStackViewDistribution::FillEqually);
        row.setSpacing(6.0);
        for (column, tab) in row_tabs.iter().enumerate() {
            let index = row_number * PINNED_GRID_COLUMNS + column;
            row.addArrangedSubview(&make_pill(tab, index, PillStyle::PinnedTile, target, mtm));
        }
        // Empty places keep the tiles of a short last row the same width.
        for _ in row_tabs.len()..PINNED_GRID_COLUMNS {
            row.addArrangedSubview(&NSView::new(mtm));
        }
        grid.addArrangedSubview(&row);
        row.widthAnchor()
            .constraintEqualToAnchor(&grid.widthAnchor())
            .setActive(true);
    }
}

/// Where a pill is shown, which decides its size and what it contains.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PillStyle {
    /// In the strip under the toolbar (top-tabs layout).
    TopStrip,
    /// A row in the sidebar's tab list.
    SidebarList,
    /// A tile in the sidebar's pinned grid: icon (or initial) only.
    PinnedTile,
}

fn make_pill(
    tab: &TabSummary,
    index: usize,
    style: PillStyle,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    // Tabs selected together look selected too.
    let surface = TabRow::new(
        tab.is_selected || tab.selection_count > 1,
        index,
        tab.accent.clone(),
        mtm,
    );
    surface.setBoxType(NSBoxType::Custom);
    surface.setBorderWidth(0.0);
    surface.setCornerRadius(TAB_CORNER_RADIUS);
    surface.setTitlePosition(objc2_app_kit::NSTitlePosition::NoTitle);
    surface.setContentViewMargins(NSSize::new(0.0, 0.0));
    // Dynamic system colours follow light and dark mode automatically; the
    // row picks its fill (selected, under the pointer, plain) itself.
    surface.setTranslatesAutoresizingMaskIntoConstraints(false);
    if tab.is_essential {
        // Essentials (decision 42) are outlined all round in the accent
        // colour, so they read as shared by every workspace.
        surface.setBorderWidth(1.0);
        let outline = tab
            .accent
            .clone()
            .unwrap_or_else(NSColor::controlAccentColor);
        surface.setBorderColor(&outline.colorWithAlphaComponent(0.6));
    }

    // Centred text and compact content everywhere but the sidebar list.
    let horizontal = style != PillStyle::SidebarList;
    let compact = style == PillStyle::PinnedTile || (tab.is_pinned && style == PillStyle::TopStrip);
    let height = match style {
        PillStyle::PinnedTile => PINNED_TILE_HEIGHT,
        PillStyle::SidebarList if tab.is_pinned => PINNED_PILL_HEIGHT_SIDEBAR,
        PillStyle::SidebarList => TAB_PILL_HEIGHT_SIDEBAR,
        PillStyle::TopStrip => TAB_PILL_HEIGHT_TOP,
    };
    surface
        .heightAnchor()
        .constraintEqualToConstant(height)
        .setActive(true);
    // Tiles get their width from the grid row.
    if compact && style == PillStyle::TopStrip {
        let width = if tab.audio == AudioIndicator::None {
            PINNED_PILL_WIDTH
        } else {
            PINNED_PILL_WIDTH_WITH_SPEAKER
        };
        surface
            .widthAnchor()
            .constraintEqualToConstant(width)
            .setActive(true);
    }

    let shown_title = match (&tab.icon, compact) {
        // A compact pinned tab with an icon shows only the icon.
        (Some(_), true) => "",
        (None, true) => tab.badge.as_str(),
        (_, false) => tab.title.as_str(),
    };
    // NSButton puts no gap between image and title; a leading space gives
    // the icon room to breathe. VoiceOver ignores it.
    let shown_title = if tab.icon.is_some() && !compact {
        format!(" {shown_title}")
    } else {
        shown_title.to_string()
    };
    let title = TabTitleButton::new(&shown_title, target, mtm);
    unsafe { title.setMenu(Some(&tab_menu(tab, index, target, mtm))) };
    if compact {
        // VoiceOver reads the page title, not the initial.
        title.setAccessibilityLabel(Some(&NSString::from_str(&tab.title)));
    }
    if let Some(icon) = &tab.icon {
        let size = if style == PillStyle::PinnedTile {
            PINNED_TILE_ICON_SIZE
        } else {
            SITE_ICON_SIZE
        };
        icon.setSize(NSSize::new(size, size));
        title.setImage(Some(icon));
        title.setImagePosition(if compact {
            objc2_app_kit::NSCellImagePosition::ImageOnly
        } else {
            objc2_app_kit::NSCellImagePosition::ImageLeading
        });
        // Icon right before the text, not at the far edge.
        title.setImageHugsTitle(true);
    } else if tab.is_pinned && !horizontal {
        title.setImage(Some(&symbol_image("pin.fill", 9.0, mtm)));
        title.setImagePosition(objc2_app_kit::NSCellImagePosition::ImageLeading);
    }
    title.setBordered(false);
    title.setTag(index as isize);
    title.setAlignment(if horizontal {
        NSTextAlignment::Center
    } else {
        NSTextAlignment::Left
    });
    if let Some(cell) = title.cell() {
        cell.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    }
    let weight = if tab.is_selected {
        unsafe { NSFontWeightMedium }
    } else {
        unsafe { NSFontWeightRegular }
    };
    title.setFont(Some(&NSFont::systemFontOfSize_weight(
        super::sidebar_metrics::TITLE_SIZE,
        weight,
    )));
    let title_color = if tab.is_selected {
        NSColor::labelColor()
    } else if tab.is_sleeping {
        NSColor::tertiaryLabelColor()
    } else {
        NSColor::secondaryLabelColor()
    };
    title.setContentTintColor(Some(&title_color));
    title.setToolTip(Some(&NSString::from_str(&tab.title)));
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
            &symbol_image("xmark", 9.0, mtm),
            Some(target),
            Some(sel!(closeTabFromButton:)),
            mtm,
        )
    };
    close.setBordered(false);
    close.setTag(index as isize);
    close.setControlSize(NSControlSize::Small);
    close.setContentTintColor(Some(&NSColor::tertiaryLabelColor()));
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
    row.setSpacing(4.0);
    let side_inset = if compact { 4.0 } else { 10.0 };
    row.setEdgeInsets(NSEdgeInsets {
        top: 0.0,
        left: side_inset,
        bottom: 0.0,
        right: if compact { 4.0 } else { 8.0 },
    });
    row.addArrangedSubview(&title);
    if let Some(speaker) = speaker_button(tab, index, target, mtm) {
        row.addArrangedSubview(&speaker);
    }
    // Pinned tabs have no close button: they are meant to stay, and the
    // tab menu still offers Close Tab.
    if !tab.is_pinned {
        row.addArrangedSubview(&close);
        surface.set_close_button(&close);
    }
    surface.setContentView(Some(&row));

    // TabRow is an NSBox, which is an NSView; hand it back as one.
    Retained::into_super(Retained::into_super(surface))
}

/// The speaker on a tab playing sound or muted; clicking it toggles mute.
/// The tag is the tab index.
fn speaker_button(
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
            &symbol_image(symbol, 10.0, mtm),
            Some(target),
            Some(sel!(toggleMuteFromTab:)),
            mtm,
        )
    };
    button.setBordered(false);
    button.setTag(index as isize);
    button.setControlSize(NSControlSize::Small);
    button.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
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

/// The tab's context menu: Pin/Unpin, Mute/Unmute, Close Tab. Every item's
/// tag is the tab index.
fn tab_menu(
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
            &super::folder_views::menu_item(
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
            &super::folder_views::menu_item(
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
                &super::folder_views::menu_item(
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
        item.setSubmenu(Some(&super::folder_views::add_to_folder_menu(
            choices, own, index, target, mtm,
        )));
        menu.insertItem_atIndex(&item, 2);
        if tab.selection_count > 1 {
            let title =
                text(Text::FolderNewWithTabs).replace("{count}", &tab.selection_count.to_string());
            menu.insertItem_atIndex(
                &super::folder_views::menu_item(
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
    if let Some(move_menu) = move_menu {
        // Above the separator, after Pin and Mute.
        let item = objc2_app_kit::NSMenuItem::new(mtm);
        item.setTitle(&NSString::from_str(text(Text::MenuMoveToWorkspace)));
        item.setSubmenu(Some(&move_menu));
        menu.insertItem_atIndex(&item, 2);
    }
    menu
}

/// An SF Symbol at `point_size`, semibold, for compact controls.
fn symbol_image(name: &str, point_size: f64, _mtm: MainThreadMarker) -> Retained<NSImage> {
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(name),
        None,
    )
    .expect("SF Symbols ship with macOS");
    let configuration =
        NSImageSymbolConfiguration::configurationWithPointSize_weight(point_size, unsafe {
            NSFontWeightSemibold
        });
    image
        .imageWithSymbolConfiguration(&configuration)
        .unwrap_or(image)
}

fn activate(constraints: &[Retained<objc2_app_kit::NSLayoutConstraint>]) {
    for constraint in constraints {
        constraint.setActive(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_badges_use_the_site_initial() {
        assert_eq!(pinned_badge(Some("www.github.com"), "GitHub"), "G");
        assert_eq!(pinned_badge(Some("mail.example.org"), "Inbox"), "M");
        assert_eq!(pinned_badge(Some("ılık.com.tr"), ""), "I");
        assert_eq!(pinned_badge(None, "  9gag"), "9");
        assert_eq!(pinned_badge(Some(""), "New Tab"), "N");
        assert_eq!(pinned_badge(None, "…"), "•");
    }
}
