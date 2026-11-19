//! The Settings window's frame (decision 65/1A, ADR 0040), after
//! LookAway: a floating, inset, translucent sidebar with grouped panes on
//! ramp-coloured tiles; the back and forward capsule and the pane's title
//! at the top; and the pane's sections in a scrolling column beside the
//! sidebar.
//!
//! [`PaneContent`] is what a pane fills: section headers and cards, with
//! LookAway's spacing between them.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool};
use objc2::sel;
use objc2_app_kit::{
    NSAccessibility, NSBezierPath, NSButton, NSColor, NSImage, NSImageResizingMode,
    NSLayoutConstraint, NSScrollView, NSStackView, NSUserInterfaceLayoutOrientation, NSView,
    NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView,
};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSRect, NSSize, NSString};

use super::panes::{Pane, SIDEBAR};
use crate::localization::{Text, text};
use crate::ui::design::controls::{self, Weight};
use crate::ui::design::flipped_view::FlippedView;
use crate::ui::design::shape::{Corners, Fill, ShapeView};
use crate::ui::design::{colors, grouped, icon_tiles, palette, radius, space, type_size};

/// The window's width (LookAway's Settings window is 860 points wide).
pub const WINDOW_WIDTH: f64 = 860.0;
/// The least height, so the sidebar always fits.
pub const MINIMUM_HEIGHT: f64 = 600.0;
/// The most height before the pane scrolls (also bounded by the screen).
pub const MAXIMUM_HEIGHT: f64 = 820.0;
/// From the window's edge to the floating sidebar.
const SIDEBAR_INSET: f64 = 8.0;
/// The floating sidebar's width.
const SIDEBAR_WIDTH: f64 = 208.0;
/// The top band that holds the traffic lights, the capsule and the
/// title; the pane scrolls below it.
pub const HEADER_HEIGHT: f64 = 60.0;
/// The vertical centre of the header's capsule and title, level with the
/// traffic lights of a window with a toolbar.
const HEADER_CENTRE: f64 = 26.0;
/// Above the pane's first section, under the header.
const CONTENT_TOP: f64 = 12.0;
/// From the sidebar to the content column.
const CONTENT_LEADING_GAP: f64 = 22.0;
/// The back and forward capsule's size.
const CAPSULE_WIDTH: f64 = 70.0;
const CAPSULE_HEIGHT: f64 = 36.0;
/// The chevrons' point size in the capsule.
const CHEVRON_SIZE: f64 = 15.0;
/// A sidebar row: 36 points high, 38 apart.
const SIDEBAR_ROW_HEIGHT: f64 = 36.0;
const SIDEBAR_ROW_GAP: f64 = 2.0;
/// The sidebar rows' inset from the sidebar's edge.
const SIDEBAR_ROW_INSET: f64 = 12.0;
/// Above the first sidebar row: the traffic lights sit in this band.
const SIDEBAR_TOP: f64 = 60.0;
/// Above a group header and between it and its first row.
const GROUP_GAP_ABOVE: f64 = 18.0;
const GROUP_GAP_BELOW: f64 = 6.0;

/// The content column's width: the window less the sidebar and margins.
pub const CONTENT_WIDTH: f64 =
    WINDOW_WIDTH - SIDEBAR_INSET - SIDEBAR_WIDTH - CONTENT_LEADING_GAP - space::PANE_MARGIN;

/// What a pane fills: section headers and cards in one column,
/// [`CONTENT_WIDTH`] wide.
pub struct PaneContent {
    column: Retained<NSStackView>,
    mtm: MainThreadMarker,
}

impl PaneContent {
    /// An empty column.
    pub fn new(mtm: MainThreadMarker) -> PaneContent {
        let column = NSStackView::new(mtm);
        column.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        column.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
        column.setSpacing(space::CARD_INSET);
        column.setTranslatesAutoresizingMaskIntoConstraints(false);
        PaneContent { column, mtm }
    }

    /// Starts a section titled `title` (a label's colon is dropped).
    pub fn section(&mut self, title: &str) {
        self.section_with(title, Vec::new());
    }

    /// Starts a section with `accessories` (filled buttons) at the
    /// header's far end.
    pub fn section_with(&mut self, title: &str, accessories: Vec<Retained<NSView>>) {
        let header = grouped::section_header(
            title.trim_end_matches(':'),
            accessories,
            CONTENT_WIDTH,
            self.mtm,
        );
        if let Some(previous) = self.column.arrangedSubviews().lastObject() {
            self.column
                .setCustomSpacing_afterView(space::SECTION_GAP, &previous);
        }
        self.push(&header);
    }

    /// Adds a card of `rows` (built [`CONTENT_WIDTH`] wide).
    pub fn card(&mut self, rows: Vec<Retained<NSView>>) {
        let card = grouped::card(rows, CONTENT_WIDTH, self.mtm);
        self.push(&card);
    }

    /// Adds a view of its own (a line of words outside any card).
    pub fn view(&mut self, view: &NSView) {
        self.push(view);
    }

    fn push(&mut self, view: &NSView) {
        self.column.addArrangedSubview(view);
    }

    /// The filled column, for `window_content`.
    pub fn into_view(self) -> Retained<NSStackView> {
        self.column
    }
}

/// The window's content: the sidebar, the header and `pane_column` in a
/// scroll view. Returns the root view and the scroll view (to keep its
/// offset across rebuilds).
pub fn window_content(
    shown: Pane,
    history: (bool, bool),
    pane_column: &NSStackView,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> (Retained<NSView>, Retained<NSScrollView>) {
    let root = NSView::new(mtm);
    let sidebar = sidebar(shown, target, mtm);
    let header = header(shown, history, target, mtm);
    let scroll = content_scroll(pane_column, mtm);
    for view in [&*scroll as &NSView, &*sidebar, &*header] {
        view.setTranslatesAutoresizingMaskIntoConstraints(false);
        root.addSubview(view);
    }
    let sidebar_end = SIDEBAR_INSET + SIDEBAR_WIDTH;
    activate(&[
        sidebar
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&root.leadingAnchor(), SIDEBAR_INSET),
        sidebar
            .topAnchor()
            .constraintEqualToAnchor_constant(&root.topAnchor(), SIDEBAR_INSET),
        sidebar
            .bottomAnchor()
            .constraintEqualToAnchor_constant(&root.bottomAnchor(), -SIDEBAR_INSET),
        sidebar
            .widthAnchor()
            .constraintEqualToConstant(SIDEBAR_WIDTH),
        header
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&root.leadingAnchor(), sidebar_end + space::MEDIUM),
        header
            .centerYAnchor()
            .constraintEqualToAnchor_constant(&root.topAnchor(), HEADER_CENTRE),
        header
            .trailingAnchor()
            .constraintLessThanOrEqualToAnchor_constant(
                &root.trailingAnchor(),
                -space::PANE_MARGIN,
            ),
        scroll
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&root.leadingAnchor(), sidebar_end),
        scroll
            .trailingAnchor()
            .constraintEqualToAnchor(&root.trailingAnchor()),
        scroll
            .topAnchor()
            .constraintEqualToAnchor_constant(&root.topAnchor(), HEADER_HEIGHT),
        scroll
            .bottomAnchor()
            .constraintEqualToAnchor(&root.bottomAnchor()),
    ]);
    (root, scroll)
}

/// The height the window wants for a pane column of `column_height`:
/// the header, the column with its margins, within the window's bounds
/// and `screen_limit`.
pub fn window_height(column_height: f64, screen_limit: f64) -> f64 {
    let wanted = HEADER_HEIGHT + CONTENT_TOP + column_height + space::PANE_MARGIN;
    wanted
        .min(MAXIMUM_HEIGHT.min(screen_limit))
        .max(MINIMUM_HEIGHT)
}

/// The scroll view the pane's column lives in, at the column's width
/// with the content margins round it.
fn content_scroll(pane_column: &NSStackView, mtm: MainThreadMarker) -> Retained<NSScrollView> {
    let document = FlippedView::new(mtm);
    document.setTranslatesAutoresizingMaskIntoConstraints(false);
    document.addSubview(pane_column);
    let scroll = NSScrollView::new(mtm);
    scroll.setHasVerticalScroller(true);
    scroll.setAutohidesScrollers(true);
    scroll.setDrawsBackground(false);
    // The header is part of the layout, not a title bar to scroll under.
    scroll.setAutomaticallyAdjustsContentInsets(false);
    scroll.setHorizontalScrollElasticity(objc2_app_kit::NSScrollElasticity::None);
    scroll.setDocumentView(Some(&document));
    let clip = scroll.contentView();
    activate(&[
        pane_column
            .topAnchor()
            .constraintEqualToAnchor_constant(&document.topAnchor(), CONTENT_TOP),
        pane_column
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&document.leadingAnchor(), CONTENT_LEADING_GAP),
        pane_column
            .bottomAnchor()
            .constraintEqualToAnchor_constant(&document.bottomAnchor(), -space::PANE_MARGIN),
        pane_column
            .widthAnchor()
            .constraintEqualToConstant(CONTENT_WIDTH),
        document
            .topAnchor()
            .constraintEqualToAnchor(&clip.topAnchor()),
        document
            .leadingAnchor()
            .constraintEqualToAnchor(&clip.leadingAnchor()),
        document
            .widthAnchor()
            .constraintEqualToAnchor(&clip.widthAnchor()),
    ]);
    scroll
}

/// The floating sidebar: translucent material masked to a rounded
/// rectangle, the palette's tint and rim over it, and the grouped rows.
fn sidebar(shown: Pane, target: &AnyObject, mtm: MainThreadMarker) -> Retained<NSView> {
    let material = NSVisualEffectView::new(mtm);
    material.setMaterial(NSVisualEffectMaterial::Sidebar);
    material.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    material.setState(NSVisualEffectState::Active);
    material.setMaskImage(Some(&rounded_mask(radius::FLOATING_SIDEBAR)));

    let tint = ShapeView::new(
        Fill::Solid(palette::SIDEBAR_TINT),
        Corners::Radius(radius::FLOATING_SIDEBAR),
        mtm,
    );
    tint.set_rim(Some((palette::SIDEBAR_RIM, colors::HAIRLINE_WIDTH)));
    tint.setTranslatesAutoresizingMaskIntoConstraints(false);
    material.addSubview(&tint);

    let column = NSStackView::new(mtm);
    column.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    column.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
    column.setSpacing(SIDEBAR_ROW_GAP);
    column.setTranslatesAutoresizingMaskIntoConstraints(false);
    let count = Pane::in_sidebar().len();
    let mut position = 0;
    for group in &SIDEBAR {
        if let Some(header) = group.header {
            let label = controls::label(text(header), type_size::BODY, Weight::Semibold, mtm);
            label.setTextColor(Some(&palette::TEXT_SECONDARY.color()));
            if let Some(previous) = column.arrangedSubviews().lastObject() {
                column.setCustomSpacing_afterView(GROUP_GAP_ABOVE, &previous);
            }
            let indented = indented(&label, space::EXTRA_SMALL, mtm);
            column.addArrangedSubview(&indented);
            column.setCustomSpacing_afterView(GROUP_GAP_BELOW, &indented);
        }
        for pane in group.panes {
            column.addArrangedSubview(&sidebar_row(
                *pane,
                position,
                count,
                *pane == shown.sidebar_pane(),
                target,
                mtm,
            ));
            position += 1;
        }
    }
    tint.addSubview(&column);
    activate(&[
        tint.topAnchor()
            .constraintEqualToAnchor(&material.topAnchor()),
        tint.bottomAnchor()
            .constraintEqualToAnchor(&material.bottomAnchor()),
        tint.leadingAnchor()
            .constraintEqualToAnchor(&material.leadingAnchor()),
        tint.trailingAnchor()
            .constraintEqualToAnchor(&material.trailingAnchor()),
        column
            .topAnchor()
            .constraintEqualToAnchor_constant(&tint.topAnchor(), SIDEBAR_TOP),
        column
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&tint.leadingAnchor(), SIDEBAR_ROW_INSET),
        column
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&tint.trailingAnchor(), -SIDEBAR_ROW_INSET),
    ]);
    Retained::into_super(material)
}

/// One sidebar row: the pane's tile in its ramp step, its name, and a
/// see-through button over both whose tag is the pane's sidebar place.
/// The shown pane's row has the neutral selection fill and a faint rim.
fn sidebar_row(
    pane: Pane,
    position: usize,
    count: usize,
    is_selected: bool,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let row = ShapeView::new(
        if is_selected {
            Fill::Solid(palette::SELECTION)
        } else {
            Fill::None
        },
        Corners::Radius(radius::SELECTION),
        mtm,
    );
    if is_selected {
        row.set_rim(Some((palette::SELECTION_RIM, colors::HAIRLINE_WIDTH)));
    }
    let tile = icon_tiles::gradient_tile(pane.symbol(), palette::ramp_step(position, count), mtm);
    let name = controls::label(text(pane.title()), type_size::BODY, Weight::Regular, mtm);
    name.setTextColor(Some(&palette::TEXT_PRIMARY.color()));
    name.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByTruncatingTail);
    name.setAccessibilityElement(false);
    name.setTranslatesAutoresizingMaskIntoConstraints(false);
    let button = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(""),
            Some(target),
            Some(sel!(selectSettingsPane:)),
            mtm,
        )
    };
    button.setTransparent(true);
    button.setTag(position as isize);
    button.setAccessibilityLabel(Some(&NSString::from_str(text(pane.title()))));
    button.setAccessibilitySelected(is_selected);
    button.setTranslatesAutoresizingMaskIntoConstraints(false);
    for view in [&*tile, &*name as &NSView, &*button] {
        row.addSubview(view);
    }
    activate(&[
        row.heightAnchor()
            .constraintEqualToConstant(SIDEBAR_ROW_HEIGHT),
        row.widthAnchor()
            .constraintEqualToConstant(SIDEBAR_WIDTH - 2.0 * SIDEBAR_ROW_INSET),
        tile.leadingAnchor()
            .constraintEqualToAnchor_constant(&row.leadingAnchor(), space::TIGHT),
        tile.centerYAnchor()
            .constraintEqualToAnchor(&row.centerYAnchor()),
        name.leadingAnchor()
            .constraintEqualToAnchor_constant(&tile.trailingAnchor(), space::SMALL),
        name.trailingAnchor()
            .constraintLessThanOrEqualToAnchor_constant(&row.trailingAnchor(), -space::SMALL),
        name.centerYAnchor()
            .constraintEqualToAnchor(&row.centerYAnchor()),
        button.topAnchor().constraintEqualToAnchor(&row.topAnchor()),
        button
            .bottomAnchor()
            .constraintEqualToAnchor(&row.bottomAnchor()),
        button
            .leadingAnchor()
            .constraintEqualToAnchor(&row.leadingAnchor()),
        button
            .trailingAnchor()
            .constraintEqualToAnchor(&row.trailingAnchor()),
    ]);
    Retained::into_super(row)
}

/// The header: the back and forward capsule and the pane's title.
/// `history` says whether back and forward can go anywhere.
fn header(
    shown: Pane,
    history: (bool, bool),
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let capsule = ShapeView::new(
        Fill::Solid(palette::NAVIGATION_CAPSULE),
        Corners::Capsule,
        mtm,
    );
    capsule.set_rim(Some((palette::SIDEBAR_RIM, colors::HAIRLINE_WIDTH)));
    let (can_go_back, can_go_forward) = history;
    let back = capsule_button(
        "chevron.left",
        text(Text::SettingsBack),
        sel!(settingsBack:),
        can_go_back,
        target,
        mtm,
    );
    let forward = capsule_button(
        "chevron.right",
        text(Text::SettingsForward),
        sel!(settingsForward:),
        can_go_forward,
        target,
        mtm,
    );
    capsule.addSubview(&back);
    capsule.addSubview(&forward);
    activate(&[
        capsule
            .widthAnchor()
            .constraintEqualToConstant(CAPSULE_WIDTH),
        capsule
            .heightAnchor()
            .constraintEqualToConstant(CAPSULE_HEIGHT),
        back.leadingAnchor()
            .constraintEqualToAnchor(&capsule.leadingAnchor()),
        back.topAnchor()
            .constraintEqualToAnchor(&capsule.topAnchor()),
        back.bottomAnchor()
            .constraintEqualToAnchor(&capsule.bottomAnchor()),
        back.widthAnchor()
            .constraintEqualToConstant(CAPSULE_WIDTH / 2.0),
        forward
            .trailingAnchor()
            .constraintEqualToAnchor(&capsule.trailingAnchor()),
        forward
            .topAnchor()
            .constraintEqualToAnchor(&capsule.topAnchor()),
        forward
            .bottomAnchor()
            .constraintEqualToAnchor(&capsule.bottomAnchor()),
        forward
            .widthAnchor()
            .constraintEqualToConstant(CAPSULE_WIDTH / 2.0),
    ]);

    let title = controls::label(text(shown.title()), type_size::TITLE, Weight::Bold, mtm);
    title.setTextColor(Some(&palette::TEXT_PRIMARY.color()));
    title.setAccessibilityRole(Some(unsafe {
        objc2_app_kit::NSAccessibilityStaticTextRole
    }));
    let line = NSStackView::new(mtm);
    line.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    line.setAlignment(objc2_app_kit::NSLayoutAttribute::CenterY);
    line.setSpacing(space::LARGE);
    line.addArrangedSubview(&capsule);
    line.addArrangedSubview(&title);
    Retained::into_super(line)
}

/// A chevron in the capsule: secondary and unavailable when there is no
/// pane that way.
fn capsule_button(
    symbol: &str,
    label: &str,
    action: objc2::runtime::Sel,
    enabled: bool,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSButton> {
    let button = controls::symbol_button(symbol, CHEVRON_SIZE, label, action, target, mtm);
    button.setContentTintColor(Some(&palette::TEXT_PRIMARY.color()));
    button.setEnabled(enabled);
    if !enabled {
        button.setAlphaValue(colors::UNAVAILABLE_OPACITY + 0.1);
    }
    button.setTranslatesAutoresizingMaskIntoConstraints(false);
    button
}

/// `view` moved in by `inset` points, for the sidebar's group headers,
/// which start a little inside the rows' edge.
fn indented(view: &NSView, inset: f64, mtm: MainThreadMarker) -> Retained<NSView> {
    let line = NSStackView::new(mtm);
    line.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    line.setEdgeInsets(NSEdgeInsets {
        top: 0.0,
        left: inset,
        bottom: 0.0,
        right: 0.0,
    });
    line.addArrangedSubview(view);
    Retained::into_super(line)
}

/// A mask that rounds a visual effect view's corners to `corner_radius`:
/// a small rounded rectangle whose middle stretches (the documented way
/// to shape the material, which ignores a layer's corner radius when it
/// blends with what is behind the window).
fn rounded_mask(corner_radius: f64) -> Retained<NSImage> {
    let side = 2.0 * corner_radius + 1.0;
    let draw = block2::RcBlock::new(move |bounds: NSRect| {
        NSColor::blackColor().setFill();
        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
            bounds,
            corner_radius,
            corner_radius,
        )
        .fill();
        Bool::YES
    });
    let image =
        NSImage::imageWithSize_flipped_drawingHandler(NSSize::new(side, side), false, &draw);
    image.setCapInsets(NSEdgeInsets {
        top: corner_radius,
        left: corner_radius,
        bottom: corner_radius,
        right: corner_radius,
    });
    image.setResizingMode(NSImageResizingMode::Stretch);
    image
}

/// Turns every one of `constraints` on.
fn activate(constraints: &[Retained<NSLayoutConstraint>]) {
    for constraint in constraints {
        constraint.setActive(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_content_column_matches_lookaway_card_width() {
        // LookAway's cards are about 600 points wide in an 860 window.
        assert!((CONTENT_WIDTH - 602.0).abs() < 1.0, "{CONTENT_WIDTH}");
    }

    #[test]
    fn the_window_height_follows_the_pane_within_bounds() {
        assert_eq!(window_height(10.0, 2000.0), MINIMUM_HEIGHT);
        assert_eq!(window_height(5000.0, 2000.0), MAXIMUM_HEIGHT);
        // A small screen caps it lower, but never below the minimum.
        assert_eq!(window_height(5000.0, 700.0), 700.0);
        assert_eq!(window_height(5000.0, 300.0), MINIMUM_HEIGHT);
        let fitting = window_height(600.0, 2000.0);
        assert!(fitting > MINIMUM_HEIGHT && fitting < MAXIMUM_HEIGHT);
    }
}
