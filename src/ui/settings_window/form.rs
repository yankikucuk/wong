//! Building blocks shared by the panes: label/control forms, pop-up
//! rows, stacked lists and notes.

use super::*;

/// Label/control rows: labels right-aligned in the first column, controls
/// left-aligned in the second, like macOS settings panes.
pub(super) fn form(
    rows: Vec<(Text, Retained<NSView>)>,
    mtm: MainThreadMarker,
) -> Retained<NSGridView> {
    let grid_rows: Vec<Retained<NSArray<NSView>>> = rows
        .into_iter()
        .map(|(label, control)| {
            let label_text = text(label);
            // VoiceOver reads the row label with a pop-up (for example
            // "Tabs, Top, pop up button"), not only its value. Linking with
            // a title element is not reported for pop-ups in a grid, so the
            // label is given as text. Checkboxes and buttons already carry
            // their own titles.
            if let Some(popup) = row_popup(&control) {
                popup.setAccessibilityLabel(Some(&NSString::from_str(
                    label_text.trim_end_matches(':'),
                )));
            }
            let label = NSTextField::labelWithString(&NSString::from_str(label_text), mtm);
            NSArray::from_retained_slice(&[into_view(label), control])
        })
        .collect();
    let grid = NSGridView::gridViewWithViews(&NSArray::from_retained_slice(&grid_rows), mtm);
    grid.setRowSpacing(12.0);
    grid.setColumnSpacing(12.0);
    let label_column = grid.columnAtIndex(0);
    label_column.setXPlacement(NSGridCellPlacement::Trailing);
    label_column.setWidth(LABEL_COLUMN_WIDTH);
    grid.setRowAlignment(objc2_app_kit::NSGridRowAlignment::FirstBaseline);
    grid
}

/// The pop-up a form row holds: the control itself, or one directly
/// inside it when the row stacks the pop-up above a note.
pub(super) fn row_popup(control: &NSView) -> Option<Retained<NSPopUpButton>> {
    if let Some(popup) = control.downcast_ref::<NSPopUpButton>() {
        return Some(popup.retain());
    }
    control
        .subviews()
        .iter()
        .find_map(|child| child.downcast::<NSPopUpButton>().ok())
}

/// Gives a button that repeats on every row a spoken label naming its row
/// ("Remove: uBlock Origin"), so VoiceOver users know which row it acts on.
pub(super) fn name_row_button(button: &NSButton, action: Text, row_subject: &str) {
    let label = format!("{}: {row_subject}", text(action));
    button.setAccessibilityLabel(Some(&NSString::from_str(&label)));
}

pub(super) fn stacked(views: Vec<Retained<NSView>>, mtm: MainThreadMarker) -> Retained<NSView> {
    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
    stack.setSpacing(space::SMALL);
    for view in &views {
        stack.addArrangedSubview(view);
    }
    Retained::into_super(stack)
}

pub(super) fn note(content: Text, mtm: MainThreadMarker) -> Retained<NSView> {
    let label = NSTextField::wrappingLabelWithString(&NSString::from_str(text(content)), mtm);
    label.setFont(Some(&controls::font(type_size::CAPTION, Weight::Regular)));
    label.setTextColor(Some(&NSColor::secondaryLabelColor()));
    label.setPreferredMaxLayoutWidth(CONTROL_WIDTH + 60.0);
    into_view(label)
}

/// Upcasts any AppKit control to `NSView`.
pub(super) fn into_view<T>(view: Retained<T>) -> Retained<NSView>
where
    T: objc2::Message + AsRef<NSView>,
{
    view.as_ref().retain()
}
