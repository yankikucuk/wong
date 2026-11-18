//! The sidebar layout (decision 55, ADR 0034), from top to bottom:
//!
//! - a header row of fixed height: the window buttons and, beside them,
//!   back, forward and reload (`sidebar_controls`);
//! - the address field;
//! - a scrolling list in three zones: the pinned grid (four columns), the
//!   shown workspace's tabs under a label with "Clear" at its end and with
//!   "New Tab" as a quiet last row, and the bookmarks under a hairline;
//! - a one-line footer above a hairline: the library button, the
//!   workspace switcher in the middle, the downloads button.
//!
//! The library (`library_panel`) is a mode of this sidebar: it takes the
//! place of the address field and the list, between the same header and
//! footer ([`TabSidebar::show_library`]), and builds its rows with the
//! `list_*` functions here so they match the tab rows.

use super::*;
use crate::ui::browser_window::sidebar_metrics::{
    self, FOOTER_TOP_PADDING, HEADING_SIZE, PINNED_TILE_GAP, ROW_GAP, ROW_INSET, SECTION_GAP,
    SECTION_LABEL_HEIGHT, TITLE_SIZE,
};
use crate::ui::design::control_size;

/// Space between the sidebar edges and its rows.
pub(super) fn sidebar_padding() -> f64 {
    sidebar_metrics::side_padding()
}

/// Room for the close, minimise and zoom buttons at the top left, until
/// the window controller measures the real buttons (`align_navigation_row`).
pub(super) const WINDOW_BUTTONS_WIDTH: f64 = 78.0;

/// The window buttons' centre line below the top, until measured.
pub(super) const NAVIGATION_ROW_CENTRE: f64 = 16.0;

/// The workspace switcher's marks: a dot per workspace, a short bar for
/// the shown one, and the room around each that makes it easy to hit.
const WORKSPACE_DOT: f64 = 6.0;
const WORKSPACE_BAR_WIDTH: f64 = 16.0;
const WORKSPACE_MARK_GAP: f64 = space::SMALL;
/// How strongly the dots of the workspaces not shown are drawn.
const WORKSPACE_DOT_OPACITY: f64 = 0.5;

/// The sidebar layout's views.
pub struct TabSidebar {
    pub root: Retained<NSView>,
    /// Pinned tabs as tiles, above the list; hidden when none are pinned.
    pub pinned_grid: Retained<NSStackView>,
    /// The shown workspace's tabs (and its live folders above them).
    pub stack: Retained<NSStackView>,
    pub new_tab_button: Retained<NSButton>,
    /// The label row above the tabs: the workspace's name and "Clear".
    section_row: Retained<NSView>,
    /// The shown workspace's name (decision 37) in that row.
    workspace_title: Retained<NSTextField>,
    /// "Clear" at the row's end: closes the workspace's unpinned tabs.
    clear_button: Retained<NSButton>,
    /// The hairline and "Bookmarks" label above the top-level bookmarks;
    /// hidden when there are none.
    bookmarks_divider: Retained<NSBox>,
    bookmarks_heading_row: Retained<NSView>,
    bookmarks_heading: Retained<NSTextField>,
    bookmarks_stack: Retained<NSStackView>,
    /// Navigation and address rows and the footer's buttons.
    pub controls: crate::ui::browser_window::sidebar_controls::SidebarControls,
    /// The middle of the footer: one mark per workspace, or the
    /// "Private" label in a private window.
    workspace_switcher: Retained<NSStackView>,
    /// A private window has no workspaces.
    is_private: bool,
    /// The "Private" label of a private window while the sidebar is the
    /// icon rail, which hides the footer the label otherwise stands in.
    rail_private_label: std::cell::RefCell<Option<Retained<NSView>>>,
    /// The one-line footer under its hairline.
    footer: Retained<NSView>,
    /// Holds the media card when a hidden tab plays sound (decision 39).
    pub media_slot: Retained<NSStackView>,
    /// The tab list's scroll view (up-down swipes are handed to it by
    /// `workspace_swipe`).
    pub scroll: Retained<NSScrollView>,
    /// Where the navigation row sits beside the window buttons.
    pub navigation_centre: Retained<objc2_app_kit::NSLayoutConstraint>,
    pub navigation_leading: Retained<objc2_app_kit::NSLayoutConstraint>,
    /// Whether the sidebar is the icon rail (`set_rail`).
    pub rail: std::cell::Cell<bool>,
}

impl TabSidebar {
    /// Shows the sidebar as the icon rail (decision 50) or in full: the
    /// rail keeps only the tab icons (and New Tab's "+"); the header,
    /// address, labels, bookmarks and footer wait until the sidebar is
    /// full again. The address is reached with ⌘L, which opens the
    /// floating address bar. The labels and the bookmarks are hidden by
    /// the next rebuild (`rebuild_workspaces`, `rebuild_bookmarks`), which
    /// the caller schedules.
    pub fn set_rail(&self, on: bool) {
        self.rail.set(on);
        for view in [
            &*self.controls.navigation_row as &NSView,
            &self.controls.address_row,
            &self.media_slot,
            &self.footer,
        ] {
            view.setHidden(on);
        }
        if on {
            self.controls.address_slot.setHidden(true);
        }
        self.set_new_tab_title();
    }

    /// Puts the sidebar into library mode: `library` takes the place of
    /// the address field, the tab list and the media card, between the
    /// header row and the footer, which both stay as they are. Nothing of
    /// the tab list is on screen meanwhile.
    pub fn show_library(&self, library: &NSView) {
        self.set_tabs_hidden(true);
        library.setTranslatesAutoresizingMaskIntoConstraints(false);
        self.root.addSubview(library);
        activate(&[
            library.topAnchor().constraintEqualToAnchor_constant(
                &self.root.topAnchor(),
                sidebar_metrics::header_height(),
            ),
            library
                .leadingAnchor()
                .constraintEqualToAnchor(&self.root.leadingAnchor()),
            library
                .trailingAnchor()
                .constraintEqualToAnchor(&self.root.trailingAnchor()),
            library
                .bottomAnchor()
                .constraintEqualToAnchor_constant(&self.footer.topAnchor(), -space::TIGHT),
        ]);
    }

    /// Leaves library mode: `library` goes and the tabs are back.
    pub fn hide_library(&self, library: &NSView) {
        library.removeFromSuperview();
        self.set_tabs_hidden(false);
    }

    /// Hides or shows what the library stands in for.
    fn set_tabs_hidden(&self, hidden: bool) {
        for view in [
            &*self.controls.address_row as &NSView,
            &self.scroll,
            &self.media_slot,
        ] {
            view.setHidden(hidden);
        }
        if hidden {
            self.controls.address_slot.setHidden(true);
        }
    }

    /// The New Tab row's title in the current language; the rail shows the
    /// "+" alone, with the title as its tooltip.
    pub fn set_new_tab_title(&self) {
        let name = text(Text::MenuNewTab);
        let rail = self.rail.get();
        let title = if rail {
            String::new()
        } else {
            spaced_title(name)
        };
        self.new_tab_button.setTitle(&NSString::from_str(&title));
        // Alone, the "+" sits in the middle like the rail's tab icons.
        self.new_tab_button.setImagePosition(if rail {
            objc2_app_kit::NSCellImagePosition::ImageOnly
        } else {
            objc2_app_kit::NSCellImagePosition::ImageLeading
        });
        self.new_tab_button
            .setToolTip(rail.then(|| NSString::from_str(name)).as_deref());
    }
}

/// A row's title after its icon. NSButton puts no gap between image and
/// title; a leading space gives the icon room. VoiceOver ignores it.
fn spaced_title(title: &str) -> String {
    format!(" {title}")
}

pub fn make_tab_sidebar(target: &AnyObject, is_private: bool, mtm: MainThreadMarker) -> TabSidebar {
    let root = NSView::new(mtm);
    root.setFrameSize(NSSize::new(240.0, 600.0));

    // Zone 1: pinned tabs, four tiles to a row.
    let pinned_grid = NSStackView::new(mtm);
    pinned_grid.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    pinned_grid.setSpacing(PINNED_TILE_GAP);
    pinned_grid.setHidden(true);

    // Zone 2: the workspace's label with "Clear", its tabs, New Tab.
    let workspace_title = section_label("", mtm);
    let clear_button = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(text(Text::SidebarClear)),
            Some(target),
            Some(sel!(clearWorkspaceTabs:)),
            mtm,
        )
    };
    clear_button.setBordered(false);
    clear_button.setFont(Some(&controls::font(HEADING_SIZE, Weight::Medium)));
    clear_button.setContentTintColor(Some(&colors::TEXT_SECONDARY.color()));
    let section_row = make_section_row(&workspace_title, Some(&clear_button), mtm);

    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setSpacing(ROW_GAP);
    stack.setTranslatesAutoresizingMaskIntoConstraints(false);

    // New Tab is the last row of the tab list (decision 43), as in Zen and
    // Arc: quiet, in the secondary colour, its "+" where the icons are.
    let new_tab_button = row_button(
        text(Text::MenuNewTab),
        &icon_sized(&controls::symbol_image(
            "plus",
            symbol_size::MEDIUM,
            Weight::Regular,
            None,
        )),
        sel!(newTab:),
        target,
        mtm,
    );
    new_tab_button.setContentTintColor(Some(&colors::TEXT_SECONDARY.color()));
    // Otherwise VoiceOver reads the symbol's built-in English name ("add").
    new_tab_button.setAccessibilityLabel(Some(&NSString::from_str(text(Text::MenuNewTab))));
    let new_tab_row = inset_row(&new_tab_button, mtm);

    // Zone 3: bookmarks, under a hairline.
    let bookmarks_divider = hairline(mtm);
    let bookmarks_heading = section_label(text(Text::MenuBookmarks), mtm);
    let bookmarks_heading_row = make_section_row(&bookmarks_heading, None, mtm);
    let bookmarks_stack = NSStackView::new(mtm);
    bookmarks_stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    bookmarks_stack.setSpacing(ROW_GAP);

    let content = NSStackView::new(mtm);
    content.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    // Every part is as wide as the list except the hairline, which is
    // inset on both sides and so sits in the middle.
    content.setAlignment(NSLayoutAttribute::CenterX);
    content.setSpacing(0.0);
    content.setTranslatesAutoresizingMaskIntoConstraints(false);
    let parts: [(&NSView, f64, f64); 7] = [
        (&pinned_grid, 0.0, SECTION_GAP),
        (&section_row, 0.0, space::HAIRLINE),
        (&stack, 0.0, ROW_GAP),
        (&new_tab_row, 0.0, SECTION_GAP),
        (&bookmarks_divider, 2.0 * ROW_INSET, SECTION_GAP),
        (&bookmarks_heading_row, 0.0, space::HAIRLINE),
        (&bookmarks_stack, 0.0, 0.0),
    ];
    for (part, inset, gap_below) in parts {
        content.addArrangedSubview(part);
        content.setCustomSpacing_afterView(gap_below, part);
        part.widthAnchor()
            .constraintEqualToAnchor_constant(&content.widthAnchor(), -inset)
            .setActive(true);
    }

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

    let controls = crate::ui::browser_window::sidebar_controls::SidebarControls::new(target, mtm);

    // The footer: one line under a hairline.
    let workspace_switcher = NSStackView::new(mtm);
    workspace_switcher.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    workspace_switcher.setSpacing(0.0);
    workspace_switcher.setTranslatesAutoresizingMaskIntoConstraints(false);
    workspace_switcher
        .setAccessibilityLabel(Some(&NSString::from_str(text(Text::SidebarWorkspaces))));
    let footer = NSView::new(mtm);
    footer.setTranslatesAutoresizingMaskIntoConstraints(false);
    let footer_line = hairline(mtm);
    footer.addSubview(&footer_line);
    footer.addSubview(&controls.accessory_row);
    footer.addSubview(&workspace_switcher);
    footer.addSubview(&controls.downloads);

    let media_slot = NSStackView::new(mtm);
    media_slot.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    media_slot.setTranslatesAutoresizingMaskIntoConstraints(false);

    root.addSubview(&controls.navigation_row);
    // Under the address row, and exactly its size: seen only while the
    // field is away in the address palette.
    root.addSubview(&controls.address_slot);
    root.addSubview(&controls.address_row);
    for constraint in
        crate::ui::browser_window::page_card::fill(&controls.address_slot, &controls.address_row)
    {
        constraint.setActive(true);
    }
    root.addSubview(&scroll);
    root.addSubview(&media_slot);
    root.addSubview(&footer);

    // The window has no toolbar in this layout: the navigation row shares
    // the header with the window buttons, on their centre line and right
    // of them (decision 43; adjusted to the measured buttons).
    let navigation_centre = controls
        .navigation_row
        .centerYAnchor()
        .constraintEqualToAnchor_constant(&root.topAnchor(), NAVIGATION_ROW_CENTRE);
    let navigation_leading = controls
        .navigation_row
        .leadingAnchor()
        .constraintEqualToAnchor_constant(&root.leadingAnchor(), WINDOW_BUTTONS_WIDTH);
    // The switcher stays in the middle unless the buttons beside it need
    // the room.
    let switcher_centred = workspace_switcher
        .centerXAnchor()
        .constraintEqualToAnchor(&footer.centerXAnchor());
    switcher_centred.setPriority(objc2_app_kit::NSLayoutPriorityDefaultHigh);
    let padding = sidebar_padding();
    let clip = scroll.contentView();
    activate(&[
        navigation_centre.clone(),
        navigation_leading.clone(),
        controls
            .navigation_row
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&root.trailingAnchor(), -padding),
        // The header's height is fixed, so the address field never moves,
        // wherever the navigation row is measured to sit inside it.
        controls
            .address_row
            .topAnchor()
            .constraintEqualToAnchor_constant(&root.topAnchor(), sidebar_metrics::header_height()),
        // The row is as high as the field whether the field is in it or
        // floating in the address palette, so the list below never jumps.
        controls
            .address_row
            .heightAnchor()
            .constraintEqualToConstant(control_size::field()),
        controls
            .address_row
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&root.leadingAnchor(), padding),
        controls
            .address_row
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&root.trailingAnchor(), -padding),
        scroll
            .topAnchor()
            .constraintEqualToAnchor_constant(&controls.address_row.bottomAnchor(), SECTION_GAP),
        scroll
            .leadingAnchor()
            .constraintEqualToAnchor(&root.leadingAnchor()),
        scroll
            .trailingAnchor()
            .constraintEqualToAnchor(&root.trailingAnchor()),
        scroll
            .bottomAnchor()
            .constraintEqualToAnchor_constant(&media_slot.topAnchor(), -space::TIGHT),
        media_slot
            .bottomAnchor()
            .constraintEqualToAnchor_constant(&footer.topAnchor(), -space::TIGHT),
        media_slot
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&root.leadingAnchor(), padding),
        media_slot
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&root.trailingAnchor(), -padding),
        // One-line footer: library and extensions at the leading end,
        // workspaces in the middle, downloads at the trailing end.
        footer
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&root.leadingAnchor(), padding),
        footer
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&root.trailingAnchor(), -padding),
        footer
            .bottomAnchor()
            .constraintEqualToAnchor_constant(&root.bottomAnchor(), -padding),
        footer
            .heightAnchor()
            .constraintEqualToConstant(FOOTER_TOP_PADDING + control_size::icon_button()),
        footer_line
            .topAnchor()
            .constraintEqualToAnchor(&footer.topAnchor()),
        footer_line
            .widthAnchor()
            .constraintEqualToAnchor(&footer.widthAnchor()),
        footer_line
            .centerXAnchor()
            .constraintEqualToAnchor(&footer.centerXAnchor()),
        controls
            .accessory_row
            .leadingAnchor()
            .constraintEqualToAnchor(&footer.leadingAnchor()),
        controls
            .accessory_row
            .bottomAnchor()
            .constraintEqualToAnchor(&footer.bottomAnchor()),
        controls
            .accessory_row
            .heightAnchor()
            .constraintEqualToConstant(control_size::icon_button()),
        switcher_centred,
        workspace_switcher
            .centerYAnchor()
            .constraintEqualToAnchor(&controls.accessory_row.centerYAnchor()),
        workspace_switcher
            .leadingAnchor()
            .constraintGreaterThanOrEqualToAnchor_constant(
                &controls.accessory_row.trailingAnchor(),
                space::EXTRA_SMALL,
            ),
        controls
            .downloads
            .trailingAnchor()
            .constraintEqualToAnchor(&footer.trailingAnchor()),
        controls
            .downloads
            .centerYAnchor()
            .constraintEqualToAnchor(&controls.accessory_row.centerYAnchor()),
        controls
            .downloads
            .leadingAnchor()
            .constraintGreaterThanOrEqualToAnchor_constant(
                &workspace_switcher.trailingAnchor(),
                space::EXTRA_SMALL,
            ),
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
            .constraintEqualToAnchor_constant(&document.leadingAnchor(), padding),
        content
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&document.trailingAnchor(), -padding),
    ]);

    TabSidebar {
        root,
        pinned_grid,
        stack,
        new_tab_button,
        section_row,
        workspace_title,
        clear_button,
        bookmarks_divider,
        bookmarks_heading_row,
        bookmarks_heading,
        bookmarks_stack,
        controls,
        workspace_switcher,
        is_private,
        rail_private_label: std::cell::RefCell::new(None),
        footer,
        media_slot,
        scroll,
        navigation_centre,
        navigation_leading,
        rail: std::cell::Cell::new(false),
    }
}

/// A section's label: small, semibold, in the secondary colour.
fn section_label(content: &str, mtm: MainThreadMarker) -> Retained<NSTextField> {
    let label = controls::label(content, HEADING_SIZE, Weight::Semibold, mtm);
    label.setTextColor(Some(&colors::TEXT_SECONDARY.color()));
    label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    label
}

/// A section's label row: `label` where the rows' icons start and, when
/// given, `action` at the row's end.
fn make_section_row(
    label: &NSTextField,
    action: Option<&NSButton>,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let row = NSView::new(mtm);
    row.setTranslatesAutoresizingMaskIntoConstraints(false);
    label.setTranslatesAutoresizingMaskIntoConstraints(false);
    // A long name gives way to the action instead of pushing it out.
    label.setContentCompressionResistancePriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityDefaultLow,
        NSLayoutConstraintOrientation::Horizontal,
    );
    row.addSubview(label);
    let mut constraints = vec![
        row.heightAnchor()
            .constraintEqualToConstant(SECTION_LABEL_HEIGHT),
        label
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&row.leadingAnchor(), ROW_INSET),
        label
            .centerYAnchor()
            .constraintEqualToAnchor(&row.centerYAnchor()),
    ];
    match action {
        Some(action) => {
            action.setTranslatesAutoresizingMaskIntoConstraints(false);
            row.addSubview(action);
            constraints.extend([
                action
                    .trailingAnchor()
                    .constraintEqualToAnchor_constant(&row.trailingAnchor(), -ROW_INSET),
                action
                    .firstBaselineAnchor()
                    .constraintEqualToAnchor(&label.firstBaselineAnchor()),
                label
                    .trailingAnchor()
                    .constraintLessThanOrEqualToAnchor_constant(
                        &action.leadingAnchor(),
                        -space::SMALL,
                    ),
            ]);
        }
        None => constraints.push(
            label
                .trailingAnchor()
                .constraintLessThanOrEqualToAnchor_constant(&row.trailingAnchor(), -ROW_INSET),
        ),
    }
    activate(&constraints);
    row
}

/// A one-point line in the hairline colour.
fn hairline(mtm: MainThreadMarker) -> Retained<NSBox> {
    let line = NSBox::new(mtm);
    line.setBoxType(NSBoxType::Custom);
    line.setTitlePosition(objc2_app_kit::NSTitlePosition::NoTitle);
    line.setBorderWidth(0.0);
    line.setFillColor(&colors::HAIRLINE.color());
    line.setTranslatesAutoresizingMaskIntoConstraints(false);
    line.heightAnchor()
        .constraintEqualToConstant(colors::HAIRLINE_WIDTH)
        .setActive(true);
    line
}

/// A quiet row that is not a tab (New Tab, a bookmark): a borderless
/// button with its image where the tabs' icons are and its title after it.
fn row_button(
    title: &str,
    image: &NSImage,
    action: objc2::runtime::Sel,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSButton> {
    let button = unsafe {
        NSButton::buttonWithTitle_image_target_action(
            &NSString::from_str(&spaced_title(title)),
            image,
            Some(target),
            Some(action),
            mtm,
        )
    };
    button.setBordered(false);
    button.setImagePosition(objc2_app_kit::NSCellImagePosition::ImageLeading);
    button.setImageHugsTitle(true);
    button.setAlignment(NSTextAlignment::Left);
    button.setFont(Some(&controls::font(TITLE_SIZE, Weight::Regular)));
    button.setContentTintColor(Some(&colors::TEXT_PRIMARY.color()));
    if let Some(cell) = button.cell() {
        cell.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    }
    // The button fills its row and shortens a long title instead of
    // widening the sidebar.
    button.setContentCompressionResistancePriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityDefaultLow,
        NSLayoutConstraintOrientation::Horizontal,
    );
    button
}

/// `button` in a row as high as a tab row, inset like the tabs' content,
/// so the whole row is the click target.
fn inset_row(button: &NSButton, mtm: MainThreadMarker) -> Retained<NSView> {
    let row = NSView::new(mtm);
    row.setTranslatesAutoresizingMaskIntoConstraints(false);
    button.setTranslatesAutoresizingMaskIntoConstraints(false);
    row.addSubview(button);
    activate(&[
        row.heightAnchor()
            .constraintEqualToConstant(sidebar_metrics::tab_row_height()),
        button
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&row.leadingAnchor(), ROW_INSET),
        button
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&row.trailingAnchor(), -ROW_INSET),
        button.topAnchor().constraintEqualToAnchor(&row.topAnchor()),
        button
            .bottomAnchor()
            .constraintEqualToAnchor(&row.bottomAnchor()),
    ]);
    row
}

/// A row for a list that stands in the sidebar in place of the tabs (the
/// library): as high as a tab row, `image` where the tabs' icons are,
/// `title` after it, and an optional quiet `detail` at the far end.
/// `indent` moves the row in (a bookmark inside a folder). A click sends
/// `action` to `target`; the returned button is the sender, for a tag or
/// an identifier.
pub fn list_row(
    title: &str,
    image: &NSImage,
    detail: Option<&str>,
    indent: f64,
    action: objc2::runtime::Sel,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> (Retained<NSView>, Retained<NSButton>) {
    list_row_with_controls(title, image, detail, None, indent, action, target, mtm)
}

/// A [`list_row`] with `controls` (a download's pause and stop buttons)
/// after the detail, clickable by themselves.
#[allow(clippy::too_many_arguments)]
pub fn list_row_with_controls(
    title: &str,
    image: &NSImage,
    detail: Option<&str>,
    controls: Option<&NSView>,
    indent: f64,
    action: objc2::runtime::Sel,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> (Retained<NSView>, Retained<NSButton>) {
    let button = row_button(title, image, action, target, mtm);
    button.setAccessibilityLabel(Some(&NSString::from_str(title)));
    button.setTranslatesAutoresizingMaskIntoConstraints(false);
    let row = NSView::new(mtm);
    row.setTranslatesAutoresizingMaskIntoConstraints(false);
    row.addSubview(&button);
    let mut constraints = vec![
        row.heightAnchor()
            .constraintEqualToConstant(sidebar_metrics::tab_row_height()),
        button
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&row.leadingAnchor(), ROW_INSET + indent),
        button.topAnchor().constraintEqualToAnchor(&row.topAnchor()),
        button
            .bottomAnchor()
            .constraintEqualToAnchor(&row.bottomAnchor()),
    ];
    // What stands at the far end, last first: the controls, then the
    // detail before them. The title's button ends where they begin.
    let mut far_end = row.trailingAnchor();
    let mut gap = ROW_INSET;
    let detail = detail.map(|detail| {
        let detail = controls::label(detail, HEADING_SIZE, Weight::Regular, mtm);
        detail.setTextColor(Some(&colors::TEXT_SECONDARY.color()));
        Retained::into_super(Retained::into_super(detail))
    });
    for view in [controls, detail.as_deref()].into_iter().flatten() {
        view.setTranslatesAutoresizingMaskIntoConstraints(false);
        // The title shortens; what is at the far end stays whole.
        view.setContentCompressionResistancePriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityRequired,
            NSLayoutConstraintOrientation::Horizontal,
        );
        view.setContentHuggingPriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityRequired,
            NSLayoutConstraintOrientation::Horizontal,
        );
        row.addSubview(view);
        constraints.extend([
            view.trailingAnchor()
                .constraintEqualToAnchor_constant(&far_end, -gap),
            view.centerYAnchor()
                .constraintEqualToAnchor(&row.centerYAnchor()),
        ]);
        far_end = view.leadingAnchor();
        gap = space::SMALL;
    }
    constraints.push(
        button
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&far_end, -gap),
    );
    activate(&constraints);
    (row, button)
}

/// A label row for such a list (a day, a bookmark folder), like the
/// sidebar's own section labels, moved in by `indent`.
pub fn list_heading(title: &str, indent: f64, mtm: MainThreadMarker) -> Retained<NSView> {
    let label = section_label(title, mtm);
    let row = NSView::new(mtm);
    row.setTranslatesAutoresizingMaskIntoConstraints(false);
    label.setTranslatesAutoresizingMaskIntoConstraints(false);
    label.setContentCompressionResistancePriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityDefaultLow,
        NSLayoutConstraintOrientation::Horizontal,
    );
    row.addSubview(&label);
    activate(&[
        row.heightAnchor()
            .constraintEqualToConstant(SECTION_LABEL_HEIGHT),
        label
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&row.leadingAnchor(), ROW_INSET + indent),
        label
            .trailingAnchor()
            .constraintLessThanOrEqualToAnchor_constant(&row.trailingAnchor(), -ROW_INSET),
        label
            .centerYAnchor()
            .constraintEqualToAnchor(&row.centerYAnchor()),
    ]);
    row
}

/// A quiet line for such a list when it has nothing to show.
pub fn list_note(content: &str, mtm: MainThreadMarker) -> Retained<NSView> {
    let label = controls::label(content, TITLE_SIZE, Weight::Regular, mtm);
    label.setTextColor(Some(&colors::TEXT_SECONDARY.color()));
    label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    label.setTranslatesAutoresizingMaskIntoConstraints(false);
    label.setContentCompressionResistancePriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityDefaultLow,
        NSLayoutConstraintOrientation::Horizontal,
    );
    let row = NSView::new(mtm);
    row.setTranslatesAutoresizingMaskIntoConstraints(false);
    row.addSubview(&label);
    activate(&[
        row.heightAnchor()
            .constraintEqualToConstant(sidebar_metrics::tab_row_height()),
        label
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&row.leadingAnchor(), ROW_INSET),
        label
            .trailingAnchor()
            .constraintLessThanOrEqualToAnchor_constant(&row.trailingAnchor(), -ROW_INSET),
        label
            .centerYAnchor()
            .constraintEqualToAnchor(&row.centerYAnchor()),
    ]);
    row
}

/// What leads a row of such a list for a site: its icon at row size, or
/// the neutral globe when `icon` is `None`.
pub fn list_site_icon(icon: Option<&Retained<NSImage>>) -> Retained<NSImage> {
    row_icon(icon)
}

/// A symbol in the secondary colour where a row's icon goes, on a canvas
/// as large as a site icon so titles line up.
pub fn list_symbol(name: &str) -> Retained<NSImage> {
    quiet_row_symbol(name)
}

/// A picture (a downloaded image's preview) at the size of a row's icon.
pub fn list_picture(picture: &NSImage) -> Retained<NSImage> {
    picture.setSize(NSSize::new(SITE_ICON_SIZE, SITE_ICON_SIZE));
    picture.retain()
}

/// Refills the sidebar's workspace parts: the label row above the tabs
/// (the shown workspace's name, and "Clear" when `can_clear`) and the
/// switcher in the footer, one mark per workspace: a short bar in `accent`
/// for the shown one, a dot for each of the others. A mark's menu adds a
/// workspace; the shown one's also edits or deletes it. Private windows,
/// which have no workspaces, have no label row, and their "Private" label
/// where the switcher would be; on the icon rail, which hides the footer,
/// the label stands alone in the footer's place.
pub fn rebuild_workspaces(
    sidebar: &TabSidebar,
    workspaces: &[crate::model::workspaces::Workspace],
    shown: Option<&str>,
    accent: &Retained<NSColor>,
    can_clear: bool,
    target: &AnyObject,
    mtm: MainThreadMarker,
) {
    let switcher = &sidebar.workspace_switcher;
    for old in switcher.arrangedSubviews().iter() {
        switcher.removeArrangedSubview(&old);
        old.removeFromSuperview();
    }
    if let Some(old) = sidebar.rail_private_label.borrow_mut().take() {
        old.removeFromSuperview();
    }
    let Some(shown) = shown else {
        sidebar.section_row.setHidden(true);
        if sidebar.is_private {
            // Where a standard window says which workspace it shows, a
            // private window says that it is private. The footer has
            // room for the whole word at every sidebar width, which the
            // header did not.
            let label = crate::ui::browser_window::sidebar_controls::private_label(mtm);
            if sidebar.rail.get() {
                // The rail hides the footer; the word still fits the
                // rail (54 of 76 points), so it stands where the footer
                // is, alone.
                sidebar.root.addSubview(&label);
                activate(&[
                    label
                        .centerXAnchor()
                        .constraintEqualToAnchor(&sidebar.root.centerXAnchor()),
                    label
                        .centerYAnchor()
                        .constraintEqualToAnchor(&switcher.centerYAnchor()),
                ]);
                *sidebar.rail_private_label.borrow_mut() = Some(label);
            } else {
                switcher.addArrangedSubview(&label);
            }
        }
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
    // The icon rail has no room for labels.
    sidebar.section_row.setHidden(sidebar.rail.get());
    let clear = &sidebar.clear_button;
    clear.setTitle(&NSString::from_str(text(Text::SidebarClear)));
    clear.setToolTip(Some(&NSString::from_str(text(Text::SidebarClearTip))));
    clear.setHidden(!can_clear);

    for workspace in workspaces {
        let is_shown = workspace.id == shown;
        let mark = if is_shown {
            workspace_mark(accent.clone(), WORKSPACE_BAR_WIDTH, 1.0)
        } else {
            workspace_mark(
                colors::TEXT_SECONDARY.color(),
                WORKSPACE_DOT,
                WORKSPACE_DOT_OPACITY,
            )
        };
        let button = unsafe {
            NSButton::buttonWithImage_target_action(
                &mark,
                Some(target),
                Some(sel!(switchWorkspaceFromButton:)),
                mtm,
            )
        };
        button.setBordered(false);
        button.setTranslatesAutoresizingMaskIntoConstraints(false);
        objc2_app_kit::NSUserInterfaceItemIdentification::setIdentifier(
            &*button,
            Some(&NSString::from_str(&workspace.id)),
        );
        button.setToolTip(Some(&NSString::from_str(&workspace.name)));
        button.setAccessibilityLabel(Some(&NSString::from_str(&workspace.name)));
        unsafe { button.setMenu(Some(&workspace_menu(is_shown, target, mtm))) };
        activate(&[
            button
                .widthAnchor()
                .constraintEqualToConstant(mark.size().width + WORKSPACE_MARK_GAP),
            button
                .heightAnchor()
                .constraintEqualToConstant(control_size::icon_button()),
        ]);
        switcher.addArrangedSubview(&button);
    }
}

/// A workspace's mark in the switcher: a capsule `width` wide in `color`
/// at `opacity` (a dot when it is as wide as it is high). Drawn when
/// shown, so a colour token follows the appearance.
fn workspace_mark(color: Retained<NSColor>, width: f64, opacity: f64) -> Retained<NSImage> {
    let draw = block2::RcBlock::new(move |bounds: objc2_foundation::NSRect| {
        color.colorWithAlphaComponent(opacity).setFill();
        let radius = radius::capsule(bounds.size.height);
        objc2_app_kit::NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
            bounds, radius, radius,
        )
        .fill();
        objc2::runtime::Bool::YES
    });
    NSImage::imageWithSize_flipped_drawingHandler(NSSize::new(width, WORKSPACE_DOT), false, &draw)
}

/// "Name" or "Name  ◆ Container", where ◆ is the container's mark: its
/// icon in its colour, or a dot in that colour when it has no icon
/// (`container_ui::mark`, decision 60 b). The mark is centred on the
/// heading's capital letters, as the dot character was.
pub(super) fn workspace_heading(
    name: &str,
    container: Option<&crate::model::containers::Container>,
) -> Retained<objc2_foundation::NSAttributedString> {
    use objc2_foundation::{NSMutableAttributedString, NSRange};
    let font = controls::font(HEADING_SIZE, Weight::Semibold);
    let heading = NSMutableAttributedString::initWithString(
        NSMutableAttributedString::alloc(),
        &NSString::from_str(name),
    );
    if let Some(container) = container {
        let attachment = objc2_app_kit::NSTextAttachment::new();
        let mark = crate::ui::dialogs::container_ui::mark(container);
        let side = crate::ui::dialogs::container_ui::MARK_SIZE;
        attachment.setImage(Some(&mark));
        attachment.setBounds(objc2_foundation::NSRect::new(
            objc2_foundation::NSPoint::new(0.0, ((font.capHeight() - side) / 2.0).round()),
            NSSize::new(side, side),
        ));
        use objc2_app_kit::NSAttributedStringAttachmentConveniences;
        let with_mark =
            objc2_foundation::NSAttributedString::attributedStringWithAttachment(&attachment);
        let plain = |content: &str| {
            objc2_foundation::NSAttributedString::initWithString(
                objc2_foundation::NSAttributedString::alloc(),
                &NSString::from_str(content),
            )
        };
        heading.appendAttributedString(&plain("  "));
        heading.appendAttributedString(&with_mark);
        heading.appendAttributedString(&plain(&format!(" {}", container.name)));
    }
    let whole = NSRange::new(0, heading.length());
    unsafe {
        heading.addAttribute_value_range(objc2_app_kit::NSFontAttributeName, &font, whole);
        heading.addAttribute_value_range(
            objc2_app_kit::NSForegroundColorAttributeName,
            &colors::TEXT_SECONDARY.color(),
            whole,
        );
    }
    Retained::into_super(heading)
}

/// Right-click menu of a workspace's mark: New Workspace, and for the
/// shown workspace (`is_shown`) Edit and Delete before it.
pub(super) fn workspace_menu(
    is_shown: bool,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<objc2_app_kit::NSMenu> {
    let menu = objc2_app_kit::NSMenu::new(mtm);
    let own = [
        (Text::MenuEditWorkspace, sel!(editWorkspace:)),
        (Text::MenuDeleteWorkspace, sel!(deleteWorkspace:)),
    ];
    let entries = own
        .into_iter()
        .filter(|_| is_shown)
        .map(Some)
        .chain(is_shown.then_some(None))
        .chain([Some((Text::MenuNewWorkspace, sel!(newWorkspace:)))]);
    for entry in entries {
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
        menu.addItem(&item);
    }
    menu
}

/// Replaces the sidebar's bookmark rows with one per top-level bookmark or
/// folder. A bookmark shows its site's icon when `icon_of` has one (the
/// window loaded it, or it is kept on disk) and the neutral placeholder
/// otherwise; a
/// folder shows a folder. Each row is a button whose tag is the node id;
/// clicks go to the controller's `openSidebarBookmark:`.
pub fn rebuild_bookmarks(
    sidebar: &TabSidebar,
    nodes: &[BookmarkNode],
    icon_of: &dyn Fn(&BookmarkNode) -> Option<Retained<NSImage>>,
    target: &AnyObject,
    mtm: MainThreadMarker,
) {
    let stack = &sidebar.bookmarks_stack;
    for old in stack.arrangedSubviews().iter() {
        stack.removeArrangedSubview(&old);
        old.removeFromSuperview();
    }
    // The icon rail shows tabs only.
    let hidden = nodes.is_empty() || sidebar.rail.get();
    sidebar.bookmarks_divider.setHidden(hidden);
    sidebar.bookmarks_heading_row.setHidden(hidden);
    stack.setHidden(hidden);
    sidebar
        .bookmarks_heading
        .setStringValue(&NSString::from_str(text(Text::MenuBookmarks)));
    if hidden {
        return;
    }
    for node in nodes {
        let image = match node.kind {
            NodeKind::Folder => quiet_row_symbol("folder"),
            NodeKind::Bookmark => row_icon(icon_of(node).as_ref()),
        };
        let button = row_button(&node.title, &image, sel!(openSidebarBookmark:), target, mtm);
        button.setTag(node.id as isize);
        button.setAccessibilityLabel(Some(&NSString::from_str(&node.title)));
        if let Some(url) = &node.url {
            button.setToolTip(Some(&NSString::from_str(url)));
        }
        let row = inset_row(&button, mtm);
        stack.addArrangedSubview(&row);
        row.widthAnchor()
            .constraintEqualToAnchor(&stack.widthAnchor())
            .setActive(true);
    }
}

/// Fills the sidebar's tab list: one row per tab, and a block with a
/// header for each run of tabs in the same folder (`folder_views`). A
/// closed folder shows only its tab that is on screen.
pub(super) fn rebuild_sidebar_list(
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
        crate::ui::browser_window::folder_views::add_folder_block(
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

/// The icon rail's list: every tab as an icon tile, folders flattened
/// (there is no room for their headers).
pub fn rebuild_rail_list(
    stack: &NSStackView,
    tabs: &[TabSummary],
    first_index: usize,
    target: &AnyObject,
    mtm: MainThreadMarker,
) {
    for (offset, tab) in tabs.iter().enumerate() {
        let tile = make_pill(
            tab,
            first_index + offset,
            PillStyle::PinnedTile,
            target,
            mtm,
        );
        stack.addArrangedSubview(&tile);
        tile.widthAnchor()
            .constraintEqualToAnchor(&stack.widthAnchor())
            .setActive(true);
    }
}

/// Replaces the sidebar's pinned-tab grid with one tile per pinned tab,
/// `columns` to a row ([`PINNED_GRID_COLUMNS`], or 1 in the icon rail). `tabs` are the pinned tabs, which are
/// always the first tabs, so their indices start at 0. The grid hides when
/// there are none.
pub fn rebuild_pinned_grid(
    grid: &NSStackView,
    tabs: &[TabSummary],
    columns: usize,
    target: &AnyObject,
    mtm: MainThreadMarker,
) {
    for old in grid.arrangedSubviews().iter() {
        grid.removeArrangedSubview(&old);
        old.removeFromSuperview();
    }
    grid.setHidden(tabs.is_empty());
    let columns = columns.max(1);
    for (row_number, row_tabs) in tabs.chunks(columns).enumerate() {
        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setDistribution(NSStackViewDistribution::FillEqually);
        row.setSpacing(PINNED_TILE_GAP);
        for (column, tab) in row_tabs.iter().enumerate() {
            let index = row_number * columns + column;
            row.addArrangedSubview(&make_pill(tab, index, PillStyle::PinnedTile, target, mtm));
        }
        // Empty places keep the tiles of a short last row the same width.
        for _ in row_tabs.len()..columns {
            row.addArrangedSubview(&NSView::new(mtm));
        }
        grid.addArrangedSubview(&row);
        row.widthAnchor()
            .constraintEqualToAnchor(&grid.widthAnchor())
            .setActive(true);
    }
}
