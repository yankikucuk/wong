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
            let label = controls::label(label_text, type_size::BODY, Weight::Regular, mtm);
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

/// A note under a control: small, secondary, wrapped to the control
/// column's width.
pub(super) fn note(content: Text, mtm: MainThreadMarker) -> Retained<NSView> {
    note_of_width(content, CONTROL_WIDTH + 60.0, mtm)
}

/// A note in a pane that fills the window (Shortcuts): wrapped to the
/// window's content width.
pub(super) fn wide_note(content: Text, mtm: MainThreadMarker) -> Retained<NSView> {
    note_of_width(
        content,
        Pane::Shortcuts.window_width() - 2.0 * CONTENT_INSET,
        mtm,
    )
}

/// A note wrapped to `width` points (a pane that fills its window).
pub(super) fn note_of_width(content: Text, width: f64, mtm: MainThreadMarker) -> Retained<NSView> {
    let label = NSTextField::wrappingLabelWithString(&NSString::from_str(text(content)), mtm);
    label.setFont(Some(&controls::font(type_size::CAPTION, Weight::Regular)));
    label.setTextColor(Some(&colors::TEXT_SECONDARY.color()));
    label.setPreferredMaxLayoutWidth(width);
    into_view(label)
}

impl SettingsWindowController {
    /// A row's small action ("Remove", "Forget", "Options…"): the chip
    /// button the panels use (`design::panel::chip_button`), so a list in
    /// Settings offers its actions the way a panel's row does. Returns
    /// the chip to put into the row and the button inside it, which takes
    /// the identifier or tag saying what it acts on.
    pub(super) fn row_button(
        &self,
        title: &str,
        action: objc2::runtime::Sel,
        mtm: MainThreadMarker,
    ) -> (Retained<NSView>, Retained<NSButton>) {
        panel::chip_button(title, action, self, mtm)
    }

    /// An on/off setting: the round's own switch (`design::panel::switch`,
    /// the default accent while on) and `title` beside it. The system's
    /// checkbox fills with the system accent, which the design keeps out
    /// (decision 55). The switch is a toggle button, so the action reads
    /// its `state()` as it did the checkbox's; `identifier` says what the
    /// switch acts on where one action serves several rows.
    pub(super) fn switch_row(
        &self,
        title: &str,
        on: bool,
        action: objc2::runtime::Sel,
        identifier: Option<&str>,
        mtm: MainThreadMarker,
    ) -> Retained<NSView> {
        let switch = panel::switch(on, &colors::ACCENT.color(), title, action, self, mtm);
        // The words are beside the switch; a tooltip would repeat them.
        switch.setToolTip(None);
        if let Some(identifier) = identifier {
            switch.setIdentifier(Some(&NSString::from_str(identifier)));
        }
        let label = controls::label(title, type_size::BODY, Weight::Regular, mtm);
        // VoiceOver reads the switch, which carries the same words.
        label.setAccessibilityElement(false);
        // The words are the row's only arranged view, so the row's text
        // baseline is theirs and the form lines its label up with them.
        // The switch stands in the room left before them, centred on
        // them.
        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setEdgeInsets(objc2_foundation::NSEdgeInsets {
            top: 0.0,
            left: panel::SWITCH_WIDTH + space::SMALL,
            bottom: 0.0,
            right: 0.0,
        });
        row.addArrangedSubview(&label);
        switch.setTranslatesAutoresizingMaskIntoConstraints(false);
        row.addSubview(&switch);
        for constraint in [
            switch
                .leadingAnchor()
                .constraintEqualToAnchor(&row.leadingAnchor()),
            switch
                .centerYAnchor()
                .constraintEqualToAnchor(&label.centerYAnchor()),
            row.heightAnchor()
                .constraintGreaterThanOrEqualToConstant(panel::SWITCH_HEIGHT),
        ] {
            constraint.setActive(true);
        }
        Retained::into_super(row)
    }
}

/// Upcasts any AppKit control to `NSView`.
pub(super) fn into_view<T>(view: Retained<T>) -> Retained<NSView>
where
    T: objc2::Message + AsRef<NSView>,
{
    view.as_ref().retain()
}
