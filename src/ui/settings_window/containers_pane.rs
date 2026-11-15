//! The Containers pane: separate cookie jars.

use super::*;

impl SettingsWindowController {
    /// One row per site with protection off, each with a "Turn On" button.
    /// Containers (decision 38): a coloured dot and the name, a Delete
    /// button per container, then "Add Container…" and a note.
    pub(super) fn containers_list(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let mut rows: Vec<Retained<NSView>> = Vec::new();
        for container in settings::containers().list {
            let name = controls::label(&container.name, type_size::BODY, Weight::Regular, mtm);
            let dot = objc2_app_kit::NSImageView::imageViewWithImage(
                &crate::ui::dialogs::container_ui::dot(&container.color),
                mtm,
            );
            let (delete_chip, delete) =
                self.row_button(text(Text::WorkspaceDelete), sel!(deleteContainer:), mtm);
            delete.setIdentifier(Some(&NSString::from_str(&container.id)));
            name_row_button(&delete, Text::WorkspaceDelete, &container.name);
            let row = NSStackView::new(mtm);
            row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
            row.setSpacing(space::SMALL);
            row.addArrangedSubview(&dot);
            row.addArrangedSubview(&name);
            row.addArrangedSubview(&delete_chip);
            rows.push(Retained::into_super(row));
        }
        let add = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(text(Text::SettingsAddContainer)),
                Some(self),
                Some(sel!(addContainer:)),
                mtm,
            )
        };
        rows.push(into_view(add));
        rows.push(note(Text::SettingsContainersNote, mtm));
        stacked(rows, mtm)
    }
}
