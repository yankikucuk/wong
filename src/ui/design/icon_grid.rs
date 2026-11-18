//! A grid of icons to pick one from (decision 60 b, ADR 0038): the icon of
//! a workspace or of a container.
//!
//! A pop-up of sixty symbols with blank titles was hard to read and slow
//! to scan, so the dialogs show every icon at once, ten to a row. The
//! chosen icon stands on the selected row's neutral fill with a hairline
//! round it, as a chosen segment or a selected sidebar row does (ADR
//! 0034): the system accent is kept out. While the grid has the keyboard,
//! that outline takes the accent instead, as a field's does while it is
//! edited.
//!
//! The grid is one stop of the key view loop, like a group of radio
//! buttons: Tab reaches it once, the arrow keys move the choice, Tab
//! leaves. Each icon is a borderless button, so a click, its tooltip and
//! its spoken name come from AppKit; the buttons themselves never take
//! the keyboard. VoiceOver reads the grid as a radio group and each icon
//! as a radio button with its name.
//!
//! The grid owns its clicks (a dialog has no object of its own to send
//! them to) and is read back with [`IconGrid::selected_symbol`] when the
//! dialog is confirmed.

use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilityRadioButtonRole, NSAccessibilityRadioGroupRole, NSBezierPath,
    NSButton, NSCellImagePosition, NSEvent, NSImage, NSImageSymbolConfiguration, NSResponder,
    NSView,
};
use objc2_foundation::{MainThreadMarker, NSNumber, NSPoint, NSRect, NSSize, NSString};

use super::colors;
use super::tokens::{radius, space, symbol_size};

/// Width and height of one icon's cell: the height of a dialog's field,
/// so a row of the grid is as high as a row of the form beside it.
pub const CELL_SIZE: f64 = super::fields::HEIGHT;

/// Between two cells, across and down.
pub const CELL_GAP: f64 = space::EXTRA_SMALL;

/// How many icons a row holds unless the caller asks otherwise.
pub const DEFAULT_COLUMNS: usize = 10;

/// Key codes of the arrow keys (`kVK_LeftArrow` and the next three).
const LEFT_ARROW: u16 = 123;
const RIGHT_ARROW: u16 = 124;
const DOWN_ARROW: u16 = 125;
const UP_ARROW: u16 = 126;

/// One icon the grid offers.
pub struct IconChoice<'a> {
    /// The SF Symbol's name; what [`IconGrid::selected_symbol`] answers.
    pub symbol: &'a str,
    /// What the tooltip shows and VoiceOver reads, in the interface
    /// language.
    pub label: &'a str,
}

/// What an [`IconGrid`] keeps: its icons, their buttons and the choice.
pub struct IconGridIvars {
    symbols: RefCell<Vec<String>>,
    buttons: RefCell<Vec<Retained<NSButton>>>,
    columns: Cell<usize>,
    selected: Cell<usize>,
    /// Whether the grid has the keyboard: its outline is then the accent.
    focused: Cell<bool>,
}

define_class!(
    /// The grid's view: it lays the icon buttons out, draws the chosen
    /// one's surface behind it and answers the arrow keys.
    // SAFETY: NSView allows subclassing; the ivars hold strings, retained
    // buttons and plain numbers, and there is no Drop impl.
    #[unsafe(super(NSView, NSResponder))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongIconGrid"]
    #[ivars = IconGridIvars]
    pub struct IconGrid;

    impl IconGrid {
        /// Cells are counted from the top left.
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(becomeFirstResponder))]
        fn become_first_responder(&self) -> bool {
            let became: bool = unsafe { msg_send![super(self), becomeFirstResponder] };
            if became {
                self.ivars().focused.set(true);
                self.setNeedsDisplay(true);
            }
            became
        }

        #[unsafe(method(resignFirstResponder))]
        fn resign_first_responder(&self) -> bool {
            let resigned: bool = unsafe { msg_send![super(self), resignFirstResponder] };
            if resigned {
                self.ivars().focused.set(false);
                self.setNeedsDisplay(true);
            }
            resigned
        }

        /// The arrow keys move the choice; every other key goes on up the
        /// responder chain, so Tab, Return and Escape work as in any
        /// dialog.
        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let step = match event.keyCode() {
                LEFT_ARROW => Some(Step::Left),
                RIGHT_ARROW => Some(Step::Right),
                UP_ARROW => Some(Step::Up),
                DOWN_ARROW => Some(Step::Down),
                _ => None,
            };
            match step {
                Some(step) => {
                    let ivars = self.ivars();
                    let next = moved(
                        ivars.selected.get(),
                        step,
                        ivars.columns.get(),
                        ivars.symbols.borrow().len(),
                    );
                    self.select(next);
                }
                None => unsafe { msg_send![super(self), keyDown: event] },
            }
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            let ivars = self.ivars();
            if ivars.symbols.borrow().is_empty() {
                return;
            }
            let frame = cell_frame(ivars.selected.get(), ivars.columns.get());
            // Half a point in, so a one-point hairline falls on whole
            // pixels instead of being smeared over two.
            let outline_width = if ivars.focused.get() {
                colors::FOCUS_OUTLINE_WIDTH
            } else {
                colors::HAIRLINE_WIDTH
            };
            let inset = outline_width / 2.0;
            let path = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
                NSRect::new(
                    NSPoint::new(frame.origin.x + inset, frame.origin.y + inset),
                    NSSize::new(
                        frame.size.width - outline_width,
                        frame.size.height - outline_width,
                    ),
                ),
                radius::CONTROL,
                radius::CONTROL,
            );
            colors::SELECTED_ROW.color().setFill();
            path.fill();
            let outline = if ivars.focused.get() {
                colors::ACCENT
            } else {
                colors::HAIRLINE
            };
            outline.color().setStroke();
            path.setLineWidth(outline_width);
            path.stroke();
        }

        /// A click on an icon: it becomes the choice and the grid takes
        /// the keyboard, so the arrow keys go on from there.
        #[unsafe(method(chooseIcon:))]
        fn choose_icon(&self, sender: &NSButton) {
            if let Ok(position) = usize::try_from(sender.tag()) {
                self.select(position);
            }
            if let Some(window) = self.window() {
                window.makeFirstResponder(Some(self));
            }
        }
    }
);

/// Where an arrow key moves the choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Left,
    Right,
    Up,
    Down,
}

impl IconGrid {
    /// A grid of `choices`, `columns` to a row, with `selected` chosen
    /// (the first icon when `selected` is not among them). `label` names
    /// the whole grid for VoiceOver ("Icon"). An icon the system cannot
    /// draw is left out rather than shown blank.
    pub fn new(
        choices: &[IconChoice],
        selected: &str,
        columns: usize,
        label: &str,
        mtm: MainThreadMarker,
    ) -> Retained<IconGrid> {
        let columns = columns.max(1);
        let drawable: Vec<(&IconChoice, Retained<NSImage>)> = choices
            .iter()
            .filter_map(|choice| icon_image(choice).map(|image| (choice, image)))
            .collect();
        let symbols: Vec<String> = drawable
            .iter()
            .map(|(choice, _)| choice.symbol.to_string())
            .collect();
        let selected_position = symbols
            .iter()
            .position(|symbol| symbol == selected)
            .unwrap_or(0);
        let this = Self::alloc(mtm).set_ivars(IconGridIvars {
            symbols: RefCell::new(symbols),
            buttons: RefCell::new(Vec::new()),
            columns: Cell::new(columns),
            selected: Cell::new(selected_position),
            focused: Cell::new(false),
        });
        let size = grid_size(drawable.len(), columns);
        let grid: Retained<IconGrid> = unsafe {
            msg_send![super(this), initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), size)]
        };
        grid.setAccessibilityElement(true);
        grid.setAccessibilityRole(Some(unsafe { NSAccessibilityRadioGroupRole }));
        grid.setAccessibilityLabel(Some(&NSString::from_str(label)));
        let buttons: Vec<Retained<NSButton>> = drawable
            .iter()
            .enumerate()
            .map(|(position, (choice, image))| {
                let button = icon_button(choice, image, position, &grid, mtm);
                button.setFrame(cell_frame(position, columns));
                grid.addSubview(&button);
                button
            })
            .collect();
        *grid.ivars().buttons.borrow_mut() = buttons;
        // An alert lays its accessory view out by frames, a stack view by
        // constraints: the grid gives both its size.
        for constraint in [
            grid.widthAnchor().constraintEqualToConstant(size.width),
            grid.heightAnchor().constraintEqualToConstant(size.height),
        ] {
            constraint.setActive(true);
        }
        grid.show_choice();
        grid
    }

    /// The symbol of the chosen icon; empty when the grid has none.
    pub fn selected_symbol(&self) -> String {
        let ivars = self.ivars();
        ivars
            .symbols
            .borrow()
            .get(ivars.selected.get())
            .cloned()
            .unwrap_or_default()
    }

    /// Makes the icon at `position` the choice.
    fn select(&self, position: usize) {
        let count = self.ivars().symbols.borrow().len();
        if position >= count {
            return;
        }
        self.ivars().selected.set(position);
        self.show_choice();
    }

    /// Brings the buttons' colours and spoken state and the drawn
    /// surface in line with the choice.
    fn show_choice(&self) {
        let selected = self.ivars().selected.get();
        for (position, button) in self.ivars().buttons.borrow().iter().enumerate() {
            let chosen = position == selected;
            let tint = if chosen {
                colors::TEXT_PRIMARY
            } else {
                colors::TEXT_SECONDARY
            };
            button.setContentTintColor(Some(&tint.color()));
            let value = NSNumber::new_bool(chosen);
            unsafe { button.setAccessibilityValue(Some(&value)) };
            button.setAccessibilitySelected(chosen);
        }
        self.setNeedsDisplay(true);
    }
}

/// The template image of `choice`'s symbol at the size of a toolbar
/// symbol, or `None` when this system has no such symbol.
fn icon_image(choice: &IconChoice) -> Option<Retained<NSImage>> {
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(choice.symbol),
        Some(&NSString::from_str(choice.label)),
    )?;
    let configuration = NSImageSymbolConfiguration::configurationWithPointSize_weight(
        symbol_size::LARGE,
        // The weight of every other symbol button.
        unsafe { objc2_app_kit::NSFontWeightRegular },
    );
    Some(
        image
            .imageWithSymbolConfiguration(&configuration)
            .unwrap_or(image),
    )
}

/// One icon's button: borderless, never the keyboard's (the grid is),
/// with the icon's name as tooltip and spoken label. Its tag is its
/// position in the grid.
fn icon_button(
    choice: &IconChoice,
    image: &NSImage,
    position: usize,
    grid: &IconGrid,
    mtm: MainThreadMarker,
) -> Retained<NSButton> {
    let target: &AnyObject = grid.as_ref();
    let button = unsafe {
        NSButton::buttonWithImage_target_action(image, Some(target), Some(sel!(chooseIcon:)), mtm)
    };
    button.setBordered(false);
    button.setImagePosition(NSCellImagePosition::ImageOnly);
    button.setRefusesFirstResponder(true);
    button.setTag(position as isize);
    let label = NSString::from_str(choice.label);
    button.setToolTip(Some(&label));
    button.setAccessibilityLabel(Some(&label));
    button.setAccessibilityRole(Some(unsafe { NSAccessibilityRadioButtonRole }));
    button
}

/// The width a full row of `columns` icons takes, for a form that lines
/// its other controls up with the grid.
pub const fn width_for(columns: usize) -> f64 {
    let columns = if columns == 0 { 1 } else { columns };
    columns as f64 * CELL_SIZE + (columns - 1) as f64 * CELL_GAP
}

/// The frame of the cell at `position`, counted from the top left.
fn cell_frame(position: usize, columns: usize) -> NSRect {
    let column = position % columns;
    let row = position / columns;
    NSRect::new(
        NSPoint::new(
            column as f64 * (CELL_SIZE + CELL_GAP),
            row as f64 * (CELL_SIZE + CELL_GAP),
        ),
        NSSize::new(CELL_SIZE, CELL_SIZE),
    )
}

/// The size of a grid of `count` icons, `columns` to a row. A grid that
/// fills less than one row is still as wide as its icons.
fn grid_size(count: usize, columns: usize) -> NSSize {
    let used_columns = count.min(columns);
    let rows = count.div_ceil(columns);
    // Rows are as high as columns are wide.
    NSSize::new(width_for(used_columns), width_for(rows))
}

/// The position an arrow key leads to from `position` in a grid of
/// `count` icons, `columns` to a row. Left and right run on through the
/// rows, as reading does; up and down stay in the column and stop at the
/// edges; nothing wraps from the last icon to the first.
fn moved(position: usize, step: Step, columns: usize, count: usize) -> usize {
    if count == 0 {
        return 0;
    }
    let last = count - 1;
    match step {
        Step::Left => position.saturating_sub(1),
        Step::Right => (position + 1).min(last),
        Step::Up => position.checked_sub(columns).unwrap_or(position),
        Step::Down => {
            let below = position + columns;
            if below <= last { below } else { position }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_move_through_a_grid_of_ten_columns() {
        // 60 icons, ten to a row.
        assert_eq!(moved(0, Step::Left, 10, 60), 0);
        assert_eq!(moved(9, Step::Right, 10, 60), 10, "on into the next row");
        assert_eq!(moved(59, Step::Right, 10, 60), 59);
        assert_eq!(moved(3, Step::Up, 10, 60), 3);
        assert_eq!(moved(13, Step::Up, 10, 60), 3);
        assert_eq!(moved(3, Step::Down, 10, 60), 13);
        assert_eq!(moved(55, Step::Down, 10, 60), 55);
        // A last row that is not full: down stops where there is no icon.
        assert_eq!(moved(8, Step::Down, 10, 15), 8);
        assert_eq!(moved(4, Step::Down, 10, 15), 14);
        assert_eq!(moved(0, Step::Down, 10, 0), 0);
    }

    #[test]
    fn the_grid_is_as_large_as_its_cells() {
        let size = grid_size(60, 10);
        assert_eq!(size.width, 10.0 * CELL_SIZE + 9.0 * CELL_GAP);
        assert_eq!(size.height, 6.0 * CELL_SIZE + 5.0 * CELL_GAP);
        assert_eq!(grid_size(3, 10).width, 3.0 * CELL_SIZE + 2.0 * CELL_GAP);
        assert_eq!(width_for(10), size.width);
    }

    /// Every icon of the list must exist in this system's SF Symbols: a
    /// misspelt or missing name would be left out of the grid.
    #[test]
    fn every_listed_icon_exists_in_sf_symbols() {
        let missing: Vec<&str> = crate::model::icons::SYMBOLS
            .iter()
            .copied()
            .filter(|symbol| {
                NSImage::imageWithSystemSymbolName_accessibilityDescription(
                    &NSString::from_str(symbol),
                    None,
                )
                .is_none()
            })
            .collect();
        assert!(missing.is_empty(), "no such SF Symbols: {missing:?}");
    }
}
