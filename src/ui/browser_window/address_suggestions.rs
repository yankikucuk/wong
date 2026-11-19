//! The suggestion list of the address field (decision 50 layout; one
//! panel with the address palette since decision 55, ADR 0034 step S4).
//!
//! The list is one view shown in one of two places:
//!
//! - **In the address palette**, under its input row and a hairline, as
//!   part of the same panel (`address_palette`).
//! - **Under the field edited in place** (a click on the field in the
//!   toolbar or the sidebar), in a borderless panel attached to the
//!   browser window as a child window, so it moves with it. The panel is
//!   the same transient surface (`design::transient`, ADR 0042).
//!
//! Neither takes the keyboard: focus stays in the address field, and the
//! window controller forwards ↑, ↓, Enter and Esc here
//! (`control:textView:doCommandBySelector:`).
//!
//! The list comes ordered from `model::suggestion_list`: the first row says
//! what Return does and starts selected, then open tabs, pages and commands,
//! each group under a small label. A row is one line: the site's icon
//! (or a quiet symbol), the title, the detail in the secondary colour
//! and the row's keys as a keycap. The selected row is the Settings
//! sidebar's selection: a neutral step with a faint outline. Rows are buttons whose
//! tag is the suggestion index; clicks go to the controller's
//! `pickSuggestion:`. A footer names the keys in keycaps.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadOnly, Message, sel};
use objc2_app_kit::{
    NSBackingStoreType, NSButton, NSColor, NSImage, NSImageScaling, NSImageView, NSLayoutAttribute,
    NSLayoutConstraintOrientation, NSLineBreakMode, NSPanel, NSStackView, NSStackViewDistribution,
    NSTextField, NSUserInterfaceLayoutOrientation, NSView, NSWindow, NSWindowOrderingMode,
    NSWindowStyleMask,
};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSPoint, NSRect, NSSize, NSString};

use super::address_palette::AddressPalette;
use crate::localization::{Text, text};
use crate::model::suggestion_list::{
    SuggestionKind, goes_to_address, group_starts, moved_selection,
};
use crate::services::library::Suggestion;
use crate::ui::design::controls::{self, Weight};
use crate::ui::design::shape::ShapeView;
use crate::ui::design::transient::{self, Tone, TransientSurface};
use crate::ui::design::{space, symbol_size, type_size};

/// A suggestion row.
const ROW_HEIGHT: f64 = 38.0;
/// From the panel's edge to a row's fill, so the selected row floats
/// inside the panel.
const ROW_MARGIN: f64 = transient::ROW_MARGIN;
/// From a row's fill to its icon and to its last label.
const ROW_PADDING: f64 = 10.0;
/// The icon at the start of a row, in points: a site icon's size.
const ROW_ICON_SIZE: f64 = 16.0;
/// A group's label, which sits at the bottom of this height.
const HEADING_HEIGHT: f64 = 28.0;
/// From the panel's edge to a group's label and to the footer's hints:
/// the line the row icons are on.
const TEXT_INSET: f64 = ROW_MARGIN + ROW_PADDING;
/// The key hints at the bottom.
const FOOTER_HEIGHT: f64 = 34.0;
/// Free space above the first row and between the last row and the
/// footer's hairline.
const LIST_PADDING: f64 = space::TIGHT;
/// Between the field edited in place and the panel under it.
const PANEL_GAP_BELOW_FIELD: f64 = space::TIGHT;
/// The panel under a field edited in place is at least this wide, however
/// narrow the field (the sidebar's).
const PANEL_MINIMUM_WIDTH: f64 = 420.0;

/// Where the list is shown.
pub enum Placement<'a> {
    /// Inside the open address palette, under its input row.
    InPalette(&'a AddressPalette),
    /// In the panel under `field`, which is edited in place in `window`.
    UnderField {
        field: &'a NSTextField,
        window: &'a NSWindow,
    },
}

/// The list, the panel it can float in, and what it currently lists.
pub struct AddressSuggestions {
    panel: Retained<NSPanel>,
    /// The panel's surface; the list fills it while it is there.
    panel_surface: Retained<TransientSurface>,
    /// The rows from top to bottom; moved between the two places.
    list: Retained<NSStackView>,
    /// Whether the list is in the address palette right now.
    in_palette: bool,
    items: Vec<Suggestion>,
    /// The site icon of each item, where one is in memory.
    icons: Vec<Option<Retained<NSImage>>>,
    /// The row of each item, in the same order, so a new highlight
    /// changes two rows instead of building the list again.
    rows: Vec<Retained<ShapeView>>,
    selected: usize,
}

impl AddressSuggestions {
    /// Builds the empty list and its panel; nothing shows yet.
    pub fn new(mtm: MainThreadMarker) -> AddressSuggestions {
        let frame = NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(PANEL_MINIMUM_WIDTH, ROW_HEIGHT),
        );
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(mtm),
            frame,
            NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            false,
        );
        unsafe { panel.setReleasedWhenClosed(false) };
        // Clear round the surface's corners; the window casts the shadow.
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(true);
        let panel_surface = TransientSurface::new(transient::SURFACE_RADIUS, false, mtm);
        panel_surface.setTranslatesAutoresizingMaskIntoConstraints(true);
        panel.setContentView(Some(&panel_surface));

        let list = NSStackView::new(mtm);
        list.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        list.setDistribution(NSStackViewDistribution::Fill);
        list.setSpacing(0.0);
        list.setTranslatesAutoresizingMaskIntoConstraints(false);

        AddressSuggestions {
            panel,
            panel_surface,
            list,
            in_palette: false,
            items: Vec::new(),
            icons: Vec::new(),
            rows: Vec::new(),
            selected: 0,
        }
    }

    /// Whether suggestions are listed, in either place.
    pub fn is_visible(&self) -> bool {
        !self.items.is_empty()
    }

    /// The highlighted row: the first one (what Return does) until the
    /// arrow keys move the highlight.
    pub fn selected(&self) -> Option<&Suggestion> {
        self.items.get(self.selected)
    }

    /// The suggestion of the row with tag `index`.
    pub fn item(&self, index: usize) -> Option<&Suggestion> {
        self.items.get(index)
    }

    /// Lists `items` at `placement`, or hides the list when there are
    /// none. `icons` holds each item's site icon where one is in memory
    /// (same order; missing entries count as none).
    pub fn show(
        &mut self,
        items: Vec<Suggestion>,
        icons: Vec<Option<Retained<NSImage>>>,
        placement: Placement,
        target: &AnyObject,
    ) {
        if items.is_empty() {
            self.hide(placement.palette());
            return;
        }
        self.items = items;
        self.icons = icons;
        self.selected = 0;
        match placement {
            Placement::InPalette(palette) => {
                self.leave_panel();
                self.rebuild_rows(true, target);
                if !self.in_palette {
                    self.list.removeFromSuperview();
                    palette.attach_results(&self.list);
                    self.in_palette = true;
                }
            }
            Placement::UnderField { field, window } => {
                self.rebuild_rows(false, target);
                self.show_in_panel(field, window);
            }
        }
    }

    /// Takes the list away, wherever it is. `palette` is the window's
    /// address palette, which the list may be part of.
    pub fn hide(&mut self, palette: Option<&AddressPalette>) {
        if self.in_palette {
            match palette {
                Some(palette) => palette.detach_results(&self.list),
                None => self.list.removeFromSuperview(),
            }
            self.in_palette = false;
        }
        self.leave_panel();
        self.items.clear();
        self.icons.clear();
        self.rows.clear();
        self.selected = 0;
    }

    /// Moves the highlight by `step` (−1 up, +1 down), staying within the
    /// list. Only the rows losing and gaining the highlight change: the
    /// arrow keys repeat, and building every row again on each press was
    /// the slow part.
    pub fn move_selection(&mut self, step: isize) {
        if self.items.is_empty() {
            return;
        }
        let previous = self.selected;
        self.selected = moved_selection(previous, step, self.items.len());
        for (index, highlighted) in [(previous, false), (self.selected, true)] {
            if let Some(row) = self.rows.get(index) {
                transient::set_row_highlighted(row, highlighted);
            }
        }
    }

    /// Puts the list on the panel's surface and the panel under the
    /// surface `field` sits on.
    fn show_in_panel(&mut self, field: &NSTextField, window: &NSWindow) {
        if self.in_palette {
            // The palette closed without the list being hidden first.
            self.list.removeFromSuperview();
            self.in_palette = false;
        }
        // SAFETY: a plain view hierarchy read on the main thread.
        let on_surface = unsafe { self.list.superview() }
            .is_some_and(|parent| std::ptr::eq(&*parent, &**self.panel_surface as &NSView));
        if !on_surface {
            self.list.removeFromSuperview();
            self.panel_surface.addSubview(&self.list);
            for constraint in super::page_card::fill(&self.list, &self.panel_surface) {
                constraint.setActive(true);
            }
        }
        // The field's surface (`address_field::surface`) is the visible
        // shape; the panel lines up with it.
        let anchor: Retained<NSView> =
            unsafe { field.superview().and_then(|content| content.superview()) }
                .unwrap_or_else(|| field.retain().into_super().into_super());
        let anchor_in_window = anchor.convertRect_toView(anchor.bounds(), None);
        let anchor_on_screen = window.convertRectToScreen(anchor_in_window);
        let width = anchor_on_screen.size.width.max(PANEL_MINIMUM_WIDTH);
        let height = self.list.fittingSize().height;
        let origin = NSPoint::new(
            anchor_on_screen.origin.x + (anchor_on_screen.size.width - width) / 2.0,
            anchor_on_screen.origin.y - PANEL_GAP_BELOW_FIELD - height,
        );
        self.panel
            .setFrame_display(NSRect::new(origin, NSSize::new(width, height)), true);
        // The shadow follows the surface's shape, which just changed.
        self.panel.invalidateShadow();
        if !self.panel.isVisible() {
            unsafe { window.addChildWindow_ordered(&self.panel, NSWindowOrderingMode::Above) };
        }
    }

    /// Closes the panel under a field edited in place.
    fn leave_panel(&self) {
        if let Some(parent) = self.panel.parentWindow() {
            parent.removeChildWindow(&self.panel);
        }
        self.panel.orderOut(None);
    }

    /// Builds the rows again. `under_input` says the list hangs under the
    /// palette's input row, which a hairline separates it from.
    fn rebuild_rows(&mut self, under_input: bool, target: &AnyObject) {
        let mtm = self.panel.mtm();
        for old in self.list.arrangedSubviews().iter() {
            self.list.removeArrangedSubview(&old);
            old.removeFromSuperview();
        }
        if under_input {
            self.add_full_width(&controls::hairline(mtm), 0.0);
        }
        self.add_full_width(&spacer(LIST_PADDING, mtm), 0.0);
        let starts = group_starts(&self.items);
        let mut rows = Vec::with_capacity(self.items.len());
        for (index, item) in self.items.iter().enumerate() {
            if let Some((_, kind)) = starts.iter().find(|(start, _)| *start == index) {
                self.add_full_width(&heading(*kind, mtm), 0.0);
            }
            let icon = self.icons.get(index).and_then(|icon| icon.as_ref());
            let row = make_row(item, icon, index, index == self.selected, target, mtm);
            self.add_full_width(&row, ROW_MARGIN);
            rows.push(row);
        }
        self.rows = rows;
        self.add_full_width(&spacer(LIST_PADDING, mtm), 0.0);
        self.add_full_width(&controls::hairline(mtm), 0.0);
        self.add_full_width(&footer(mtm), 0.0);
    }

    /// Adds `view` to the bottom of the list, as wide as the list less
    /// `margin` on each side.
    fn add_full_width(&self, view: &NSView, margin: f64) {
        self.list.addArrangedSubview(view);
        view.widthAnchor()
            .constraintEqualToAnchor_constant(&self.list.widthAnchor(), -2.0 * margin)
            .setActive(true);
    }
}

impl Placement<'_> {
    /// The address palette the list would go into, if that is the place.
    fn palette(&self) -> Option<&AddressPalette> {
        match self {
            Placement::InPalette(palette) => Some(palette),
            Placement::UnderField { .. } => None,
        }
    }
}

/// Empty space of `height` between parts of the list.
fn spacer(height: f64, mtm: MainThreadMarker) -> Retained<NSView> {
    let space = NSView::new(mtm);
    space.setTranslatesAutoresizingMaskIntoConstraints(false);
    space
        .heightAnchor()
        .constraintEqualToConstant(height)
        .setActive(true);
    space
}

/// A horizontal line of views of `height`, inset `TEXT_INSET` at both ends.
fn line(height: f64, mtm: MainThreadMarker) -> Retained<NSStackView> {
    let line = NSStackView::new(mtm);
    line.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    line.setEdgeInsets(NSEdgeInsets {
        top: 0.0,
        left: TEXT_INSET,
        bottom: 0.0,
        right: TEXT_INSET,
    });
    line.setTranslatesAutoresizingMaskIntoConstraints(false);
    line.heightAnchor()
        .constraintEqualToConstant(height)
        .setActive(true);
    line
}

/// A group's small label ("Open tabs", "Bookmarks and
/// history", "Commands"), at the bottom of its space so it sits close to
/// its rows.
fn heading(kind: SuggestionKind, mtm: MainThreadMarker) -> Retained<NSView> {
    let title = match kind {
        SuggestionKind::OpenTab => Text::SuggestOpenTabs,
        SuggestionKind::Command => Text::SuggestCommands,
        SuggestionKind::Page | SuggestionKind::Action => Text::SuggestPages,
    };
    let label = transient::label(
        text(title),
        type_size::CAPTION,
        Weight::Semibold,
        Tone::Secondary,
        mtm,
    );
    let holder = line(HEADING_HEIGHT, mtm);
    holder.setAlignment(NSLayoutAttribute::Bottom);
    holder.setEdgeInsets(NSEdgeInsets {
        top: 0.0,
        left: TEXT_INSET,
        bottom: space::EXTRA_SMALL,
        right: TEXT_INSET,
    });
    holder.addArrangedSubview(&label);
    Retained::into_super(holder)
}

/// The keys that work in the list, each as a keycap with what it does
/// (↑↓ select, ↩ open, ⌘↩ new tab, esc close).
fn footer(mtm: MainThreadMarker) -> Retained<NSView> {
    let hints = [
        ("↑↓", text(Text::SuggestHintSelect)),
        ("↩", text(Text::SuggestHintOpen)),
        ("⌘↩", text(Text::SuggestHintNewTab)),
        ("esc", text(Text::SuggestHintClose)),
    ];
    transient::key_hints(&hints, FOOTER_HEIGHT, TEXT_INSET, mtm)
}

/// The symbol a row shows when it has no site icon.
fn row_symbol(item: &Suggestion) -> &'static str {
    match item.kind {
        SuggestionKind::Action if goes_to_address(item) => "globe",
        SuggestionKind::Action => "magnifyingglass",
        SuggestionKind::Command => "command",
        // The neutral placeholder the sidebar's rows use too.
        SuggestionKind::OpenTab | SuggestionKind::Page => "globe",
    }
}

/// The start of a row: the site's `icon`, or a quiet symbol for the row's
/// kind, in a square of `ROW_ICON_SIZE` so titles line up down the list.
fn row_icon(
    item: &Suggestion,
    icon: Option<&Retained<NSImage>>,
    mtm: MainThreadMarker,
) -> Retained<NSImageView> {
    let view = match icon {
        Some(icon) => {
            let view = NSImageView::imageViewWithImage(icon, mtm);
            view.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
            view
        }
        None => {
            let symbol = controls::symbol_image(
                row_symbol(item),
                symbol_size::MEDIUM,
                Weight::Regular,
                None,
            );
            let view = NSImageView::imageViewWithImage(&symbol, mtm);
            view.setContentTintColor(Some(&Tone::Secondary.token().color()));
            view
        }
    };
    view.setTranslatesAutoresizingMaskIntoConstraints(false);
    for constraint in [
        view.widthAnchor().constraintEqualToConstant(ROW_ICON_SIZE),
        view.heightAnchor().constraintEqualToConstant(ROW_ICON_SIZE),
    ] {
        constraint.setActive(true);
    }
    view
}

/// One row: the icon, the title, the detail and the keys at the end, with
/// a transparent button on top that reports the click. The selected row
/// is the neutral highlight (`transient::set_row_highlighted`), not the
/// system's selection colour.
fn make_row(
    item: &Suggestion,
    icon: Option<&Retained<NSImage>>,
    index: usize,
    is_selected: bool,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<ShapeView> {
    let surface = transient::list_row(ROW_HEIGHT, mtm);
    transient::set_row_highlighted(&surface, is_selected);

    let title_text = if item.title.trim().is_empty() {
        &item.url
    } else {
        &item.title
    };
    let title = label(title_text, type_size::BODY, Tone::Primary, mtm);
    let detail = label(&item.detail, type_size::CALLOUT, Tone::Secondary, mtm);
    // The title gives way first when space runs out.
    detail.setContentCompressionResistancePriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityDefaultHigh - 1.0,
        NSLayoutConstraintOrientation::Horizontal,
    );

    let row = NSStackView::new(mtm);
    row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    row.setAlignment(NSLayoutAttribute::CenterY);
    row.setSpacing(ROW_PADDING);
    row.setEdgeInsets(NSEdgeInsets {
        top: 0.0,
        left: ROW_PADDING,
        bottom: 0.0,
        right: ROW_PADDING,
    });
    row.setTranslatesAutoresizingMaskIntoConstraints(false);
    row.addArrangedSubview(&row_icon(item, icon, mtm));
    row.addArrangedSubview(&title);
    row.addArrangedSubview(&NSView::new(mtm));
    row.addArrangedSubview(&detail);
    if let Some(keys) = item.keys.as_deref().filter(|keys| !keys.is_empty()) {
        row.addArrangedSubview(&transient::keycap(keys, mtm));
    }
    surface.addSubview(&row);
    for constraint in super::page_card::fill(&row, &surface) {
        constraint.setActive(true);
    }

    let click_area = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(""),
            Some(target),
            Some(sel!(pickSuggestion:)),
            mtm,
        )
    };
    click_area.setTransparent(true);
    // In the palette the rows are in the browser window itself: a click
    // must not take the keyboard from the address field.
    click_area.setRefusesFirstResponder(true);
    click_area.setTag(index as isize);
    click_area.setTranslatesAutoresizingMaskIntoConstraints(false);
    surface.addSubview(&click_area);
    for constraint in super::page_card::fill(&click_area, &surface) {
        constraint.setActive(true);
    }
    surface
}

/// A one-line label in `tone` that truncates at its end and
/// gives way when the row is narrow.
fn label(text: &str, size: f64, tone: Tone, mtm: MainThreadMarker) -> Retained<NSTextField> {
    let label = transient::label(text, size, Weight::Regular, tone, mtm);
    label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    label.setContentCompressionResistancePriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityDefaultLow,
        NSLayoutConstraintOrientation::Horizontal,
    );
    label
}
