//! The suggestion list under the address field.
//!
//! A borderless glass panel attached to the browser window as a child
//! window, so it moves with it. It never becomes key: keyboard focus stays
//! in the address field, and the window controller forwards ↑, ↓, Enter and
//! Esc here (`control:textView:doCommandBySelector:`). Rows are buttons whose
//! tag is the suggestion index; clicks go to the controller's
//! `pickSuggestion:`.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadOnly, sel};
use objc2_app_kit::{
    NSBackingStoreType, NSBox, NSBoxType, NSButton, NSColor, NSFont, NSFontWeightMedium,
    NSGlassEffectView, NSImage, NSImageView, NSLayoutConstraintOrientation, NSLineBreakMode,
    NSPanel, NSStackView, NSTextField, NSUserInterfaceLayoutOrientation, NSView, NSWindow,
    NSWindowOrderingMode, NSWindowStyleMask,
};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSPoint, NSRect, NSSize, NSString};

use crate::services::library::Suggestion;

/// Most suggestions shown at once.
pub const MAXIMUM_SUGGESTIONS: usize = 6;
const ROW_HEIGHT: f64 = 44.0;
const PANEL_PADDING: f64 = 6.0;
const PANEL_GAP_BELOW_FIELD: f64 = 6.0;
const PANEL_MINIMUM_WIDTH: f64 = 420.0;
const PANEL_CORNER_RADIUS: f64 = 14.0;

/// The panel and what it currently lists.
pub struct AddressSuggestions {
    panel: Retained<NSPanel>,
    stack: Retained<NSStackView>,
    items: Vec<Suggestion>,
    selected: Option<usize>,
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
            bottom: PANEL_PADDING,
            right: PANEL_PADDING,
        });

        let glass = NSGlassEffectView::initWithFrame(NSGlassEffectView::alloc(mtm), frame);
        glass.setCornerRadius(PANEL_CORNER_RADIUS);
        glass.setContentView(Some(&stack));
        panel.setContentView(Some(&glass));

        AddressSuggestions {
            panel,
            stack,
            items: Vec::new(),
            selected: None,
        }
    }

    pub fn is_visible(&self) -> bool {
        self.panel.isVisible()
    }

    /// The suggestion highlighted with the arrow keys, if any.
    pub fn selected(&self) -> Option<&Suggestion> {
        self.items.get(self.selected?)
    }

    pub fn item(&self, index: usize) -> Option<&Suggestion> {
        self.items.get(index)
    }

    /// Lists `items` under `field`, or hides the panel when there are none.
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
        self.selected = None;
        self.rebuild_rows(target);

        let field_in_window = field.convertRect_toView(field.bounds(), None);
        let field_on_screen = window.convertRectToScreen(field_in_window);
        let width = field_on_screen.size.width.max(PANEL_MINIMUM_WIDTH);
        let height = self.items.len() as f64 * ROW_HEIGHT + 2.0 * PANEL_PADDING;
        let origin = NSPoint::new(
            field_on_screen.origin.x + (field_on_screen.size.width - width) / 2.0,
            field_on_screen.origin.y - PANEL_GAP_BELOW_FIELD - height,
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
        self.selected = None;
    }

    /// Moves the highlight by `step` (−1 up, +1 down); stepping above the
    /// first row clears it so Enter opens what was typed.
    pub fn move_selection(&mut self, step: isize, target: &AnyObject) {
        if self.items.is_empty() {
            return;
        }
        let last = self.items.len() as isize - 1;
        self.selected = match (self.selected, step) {
            (None, step) if step > 0 => Some(0),
            (None, _) => Some(last as usize),
            (Some(0), step) if step < 0 => None,
            (Some(index), step) => Some((index as isize + step).clamp(0, last) as usize),
        };
        self.rebuild_rows(target);
    }

    fn rebuild_rows(&self, target: &AnyObject) {
        let mtm = self.panel.mtm();
        for old in self.stack.arrangedSubviews().iter() {
            self.stack.removeArrangedSubview(&old);
            old.removeFromSuperview();
        }
        for (index, item) in self.items.iter().enumerate() {
            let row = make_row(item, index, Some(index) == self.selected, target, mtm);
            self.stack.addArrangedSubview(&row);
            row.widthAnchor()
                .constraintEqualToAnchor_constant(&self.stack.widthAnchor(), -2.0 * PANEL_PADDING)
                .setActive(true);
        }
    }
}

/// One row: icon (star for bookmarks, clock for history), title and
/// address, with a transparent button on top that reports the click.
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
    surface.setCornerRadius(9.0);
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

    let symbol = if item.command.is_some() {
        "command"
    } else if item.is_bookmark {
        "star.fill"
    } else {
        "clock"
    };
    let icon = NSImageView::imageViewWithImage(
        &NSImage::imageWithSystemSymbolName_accessibilityDescription(
            &NSString::from_str(symbol),
            None,
        )
        .expect("SF Symbols ship with macOS"),
        mtm,
    );
    let text_color = if is_selected {
        NSColor::alternateSelectedControlTextColor()
    } else {
        NSColor::labelColor()
    };
    let detail_color = if is_selected {
        NSColor::alternateSelectedControlTextColor()
    } else {
        NSColor::secondaryLabelColor()
    };
    icon.setContentTintColor(Some(&detail_color));

    let title_text = if item.title.trim().is_empty() {
        &item.url
    } else {
        &item.title
    };
    let title = label(title_text, 13.0, true, &text_color, mtm);
    // Commands show their menu and shortcut where pages show the address.
    let detail = if item.command.is_some() {
        &item.detail
    } else {
        &item.url
    };
    let address = label(detail, 11.5, false, &detail_color, mtm);
    let texts = NSStackView::new(mtm);
    texts.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    texts.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
    texts.setSpacing(1.0);
    texts.addArrangedSubview(&title);
    texts.addArrangedSubview(&address);

    let row = NSStackView::new(mtm);
    row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    row.setSpacing(10.0);
    row.setEdgeInsets(NSEdgeInsets {
        top: 0.0,
        left: 12.0,
        bottom: 0.0,
        right: 12.0,
    });
    row.addArrangedSubview(&icon);
    row.addArrangedSubview(&texts);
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
    size: f64,
    emphasised: bool,
    color: &NSColor,
    mtm: MainThreadMarker,
) -> Retained<NSTextField> {
    let label = NSTextField::labelWithString(&NSString::from_str(text), mtm);
    let font = if emphasised {
        NSFont::systemFontOfSize_weight(size, unsafe { NSFontWeightMedium })
    } else {
        NSFont::systemFontOfSize(size)
    };
    label.setFont(Some(&font));
    label.setTextColor(Some(color));
    label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    label.setContentCompressionResistancePriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityDefaultLow,
        NSLayoutConstraintOrientation::Horizontal,
    );
    label
}
