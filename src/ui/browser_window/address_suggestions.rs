//! The suggestion list under the address field (decision 50 layout).
//!
//! A borderless glass panel attached to the browser window as a child
//! window, so it moves with it. It never becomes key: keyboard focus stays
//! in the address field, and the window controller forwards ↑, ↓, Enter and
//! Esc here (`control:textView:doCommandBySelector:`).
//!
//! The list comes ordered from `model::suggestion_list`: the first row says
//! what Return does and starts selected, then open tabs, pages and commands,
//! each group under a small heading. Rows are one line (title, with the
//! site, "Switch to Tab" or the shortcut at the end) and are buttons whose
//! tag is the suggestion index; clicks go to the controller's
//! `pickSuggestion:`. A footer lists the keys.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadOnly, Message, sel};
use objc2_app_kit::{
    NSBackingStoreType, NSBox, NSBoxType, NSButton, NSColor, NSImageView,
    NSLayoutConstraintOrientation, NSLineBreakMode, NSPanel, NSStackView, NSTextField,
    NSUserInterfaceLayoutOrientation, NSView, NSWindow, NSWindowOrderingMode, NSWindowStyleMask,
};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSPoint, NSRect, NSSize, NSString};

use crate::localization::{Text, text};
use crate::model::suggestion_list::{SuggestionKind, group_starts};
use crate::services::library::Suggestion;
use crate::ui::design::controls::{self, Weight};
use crate::ui::design::{radius, space, symbol_size, type_size};

/// A suggestion row.
const ROW_HEIGHT: f64 = 36.0;
/// A group heading.
const HEADING_HEIGHT: f64 = 24.0;
/// The key hints at the bottom.
const FOOTER_HEIGHT: f64 = 28.0;
const PANEL_PADDING: f64 = space::SMALL;
const PANEL_GAP_BELOW_FIELD: f64 = space::TIGHT;
const PANEL_MINIMUM_WIDTH: f64 = 420.0;
const PANEL_CORNER_RADIUS: f64 = radius::PANEL;

/// The panel and what it currently lists.
pub struct AddressSuggestions {
    panel: Retained<NSPanel>,
    stack: Retained<NSStackView>,
    items: Vec<Suggestion>,
    selected: usize,
}

impl AddressSuggestions {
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
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(true);

        let stack = NSStackView::new(mtm);
        stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        stack.setSpacing(0.0);
        stack.setEdgeInsets(NSEdgeInsets {
            top: PANEL_PADDING,
            left: PANEL_PADDING,
            bottom: 0.0,
            right: PANEL_PADDING,
        });

        let glass = controls::glass_surface(PANEL_CORNER_RADIUS, mtm);
        glass.setContentView(Some(&stack));
        panel.setContentView(Some(&glass));

        AddressSuggestions {
            panel,
            stack,
            items: Vec::new(),
            selected: 0,
        }
    }

    pub fn is_visible(&self) -> bool {
        self.panel.isVisible()
    }

    /// The highlighted row: the first one (what Return does) until the
    /// arrow keys move the highlight.
    pub fn selected(&self) -> Option<&Suggestion> {
        self.items.get(self.selected)
    }

    pub fn item(&self, index: usize) -> Option<&Suggestion> {
        self.items.get(index)
    }

    /// Lists `items` under `field` (or under the surface the field sits on),
    /// or hides the panel when there are none.
    pub fn show(
        &mut self,
        items: Vec<Suggestion>,
        field: &NSTextField,
        window: &NSWindow,
        target: &AnyObject,
    ) {
        if items.is_empty() {
            self.hide();
            return;
        }
        self.items = items;
        self.selected = 0;
        self.rebuild_rows(target);

        // The field's surface (`address_field::surface`) is the visible
        // shape; the panel lines up with it.
        let anchor: Retained<NSView> =
            unsafe { field.superview().and_then(|content| content.superview()) }
                .unwrap_or_else(|| field.retain().into_super().into_super());
        let anchor_in_window = anchor.convertRect_toView(anchor.bounds(), None);
        let anchor_on_screen = window.convertRectToScreen(anchor_in_window);
        let width = anchor_on_screen.size.width.max(PANEL_MINIMUM_WIDTH);
        let headings = group_starts(&self.items).len() as f64;
        let height = self.items.len() as f64 * ROW_HEIGHT
            + headings * HEADING_HEIGHT
            + FOOTER_HEIGHT
            + PANEL_PADDING;
        let origin = NSPoint::new(
            anchor_on_screen.origin.x + (anchor_on_screen.size.width - width) / 2.0,
            anchor_on_screen.origin.y - PANEL_GAP_BELOW_FIELD - height,
        );
        self.panel
            .setFrame_display(NSRect::new(origin, NSSize::new(width, height)), true);
        if !self.is_visible() {
            unsafe { window.addChildWindow_ordered(&self.panel, NSWindowOrderingMode::Above) };
        }
    }

    pub fn hide(&mut self) {
        if let Some(parent) = self.panel.parentWindow() {
            parent.removeChildWindow(&self.panel);
        }
        self.panel.orderOut(None);
        self.items.clear();
        self.selected = 0;
    }

    /// Moves the highlight by `step` (−1 up, +1 down), staying within the
    /// list.
    pub fn move_selection(&mut self, step: isize, target: &AnyObject) {
        if self.items.is_empty() {
            return;
        }
        let last = self.items.len() as isize - 1;
        self.selected = (self.selected as isize + step).clamp(0, last) as usize;
        self.rebuild_rows(target);
    }

    fn rebuild_rows(&self, target: &AnyObject) {
        let mtm = self.panel.mtm();
        for old in self.stack.arrangedSubviews().iter() {
            self.stack.removeArrangedSubview(&old);
            old.removeFromSuperview();
        }
        let starts = group_starts(&self.items);
        for (index, item) in self.items.iter().enumerate() {
            if let Some((_, kind)) = starts.iter().find(|(start, _)| *start == index) {
                self.add_full_width(&heading(*kind, mtm));
            }
            let row = make_row(item, index, index == self.selected, target, mtm);
            self.add_full_width(&row);
        }
        self.add_full_width(&footer(mtm));
    }

    fn add_full_width(&self, view: &NSView) {
        self.stack.addArrangedSubview(view);
        view.widthAnchor()
            .constraintEqualToAnchor_constant(&self.stack.widthAnchor(), -2.0 * PANEL_PADDING)
            .setActive(true);
    }
}

/// A group's small heading ("Open Tabs", "Pages", "Commands").
fn heading(kind: SuggestionKind, mtm: MainThreadMarker) -> Retained<NSView> {
    let title = match kind {
        SuggestionKind::OpenTab => Text::SuggestOpenTabs,
        SuggestionKind::Command => Text::SuggestCommands,
        SuggestionKind::Page | SuggestionKind::Action => Text::SuggestPages,
    };
    let label = controls::secondary_label(text(title), type_size::CAPTION, mtm);
    label.setFont(Some(&controls::font(type_size::CAPTION, Weight::Semibold)));
    let holder = NSStackView::new(mtm);
    holder.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    holder.setEdgeInsets(NSEdgeInsets {
        top: space::SMALL,
        left: space::MEDIUM,
        bottom: 0.0,
        right: space::MEDIUM,
    });
    holder.addArrangedSubview(&label);
    holder.setTranslatesAutoresizingMaskIntoConstraints(false);
    holder
        .heightAnchor()
        .constraintEqualToConstant(HEADING_HEIGHT)
        .setActive(true);
    Retained::into_super(holder)
}

/// The keys that work in the list.
fn footer(mtm: MainThreadMarker) -> Retained<NSView> {
    let hints = format!(
        "↑↓ {}    ↩ {}    ⌘↩ {}    esc {}",
        text(Text::SuggestHintSelect),
        text(Text::SuggestHintOpen),
        text(Text::SuggestHintNewTab),
        text(Text::SuggestHintClose),
    );
    let label = controls::secondary_label(&hints, type_size::CAPTION, mtm);
    let holder = NSStackView::new(mtm);
    holder.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    holder.setEdgeInsets(NSEdgeInsets {
        top: 0.0,
        left: space::MEDIUM,
        bottom: 0.0,
        right: space::MEDIUM,
    });
    holder.addArrangedSubview(&NSView::new(mtm));
    holder.addArrangedSubview(&label);
    holder.setTranslatesAutoresizingMaskIntoConstraints(false);
    holder
        .heightAnchor()
        .constraintEqualToConstant(FOOTER_HEIGHT)
        .setActive(true);
    Retained::into_super(holder)
}

/// One row: a symbol for its kind, the title, and the detail at the end,
/// with a transparent button on top that reports the click.
fn make_row(
    item: &Suggestion,
    index: usize,
    is_selected: bool,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let surface = NSBox::new(mtm);
    surface.setBoxType(NSBoxType::Custom);
    surface.setBorderWidth(0.0);
    surface.setCornerRadius(radius::ROW);
    surface.setTitlePosition(objc2_app_kit::NSTitlePosition::NoTitle);
    surface.setContentViewMargins(NSSize::new(0.0, 0.0));
    // The highlighted row is tinted as a whole.
    let fill = if is_selected {
        NSColor::selectedContentBackgroundColor()
    } else {
        NSColor::clearColor()
    };
    surface.setFillColor(&fill);
    surface.setTranslatesAutoresizingMaskIntoConstraints(false);
    surface
        .heightAnchor()
        .constraintEqualToConstant(ROW_HEIGHT)
        .setActive(true);

    let symbol = match item.kind {
        SuggestionKind::Action if item.detail.starts_with("http") => "globe",
        SuggestionKind::Action => "magnifyingglass",
        SuggestionKind::OpenTab => "square.on.square",
        SuggestionKind::Command => "command",
        SuggestionKind::Page if item.is_bookmark => "star.fill",
        SuggestionKind::Page => "clock",
    };
    let icon = NSImageView::imageViewWithImage(
        &controls::symbol_image(symbol, symbol_size::MEDIUM, Weight::Regular, None),
        mtm,
    );
    let (text_color, detail_color) = if is_selected {
        (
            NSColor::alternateSelectedControlTextColor(),
            NSColor::alternateSelectedControlTextColor(),
        )
    } else {
        (NSColor::labelColor(), NSColor::secondaryLabelColor())
    };
    icon.setContentTintColor(Some(&detail_color));

    let title_text = if item.title.trim().is_empty() {
        &item.url
    } else {
        &item.title
    };
    let title = label(title_text, Weight::Medium, &text_color, mtm);
    let detail = label(&item.detail, Weight::Regular, &detail_color, mtm);
    // The title gives way first when space runs out.
    detail.setContentCompressionResistancePriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityDefaultHigh - 1.0,
        NSLayoutConstraintOrientation::Horizontal,
    );

    let row = NSStackView::new(mtm);
    row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    row.setSpacing(space::SMALL);
    row.setEdgeInsets(NSEdgeInsets {
        top: 0.0,
        left: space::MEDIUM,
        bottom: 0.0,
        right: space::MEDIUM,
    });
    row.addArrangedSubview(&icon);
    row.addArrangedSubview(&title);
    row.addArrangedSubview(&NSView::new(mtm));
    row.addArrangedSubview(&detail);
    surface.setContentView(Some(&row));

    let click_area = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(""),
            Some(target),
            Some(sel!(pickSuggestion:)),
            mtm,
        )
    };
    click_area.setTransparent(true);
    click_area.setTag(index as isize);
    click_area.setTranslatesAutoresizingMaskIntoConstraints(false);
    surface.addSubview(&click_area);
    for constraint in [
        click_area
            .leadingAnchor()
            .constraintEqualToAnchor(&surface.leadingAnchor()),
        click_area
            .trailingAnchor()
            .constraintEqualToAnchor(&surface.trailingAnchor()),
        click_area
            .topAnchor()
            .constraintEqualToAnchor(&surface.topAnchor()),
        click_area
            .bottomAnchor()
            .constraintEqualToAnchor(&surface.bottomAnchor()),
    ] {
        constraint.setActive(true);
    }
    Retained::into_super(surface)
}

fn label(
    text: &str,
    weight: Weight,
    color: &NSColor,
    mtm: MainThreadMarker,
) -> Retained<NSTextField> {
    let label = controls::label(text, type_size::BODY, weight, mtm);
    label.setTextColor(Some(color));
    label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    label.setContentCompressionResistancePriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityDefaultLow,
        NSLayoutConstraintOrientation::Horizontal,
    );
    label
}
