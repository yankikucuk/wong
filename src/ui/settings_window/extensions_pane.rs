//! The Extensions pane: installed web extensions.

use super::*;

impl SettingsWindowController {
    /// Installed extensions with an on/off switch and "Remove", then
    /// "Add Extension…".
    pub(super) fn extensions_list(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let mut rows: Vec<Retained<NSView>> = Vec::new();
        for extension in crate::ui::extensions::installed() {
            let toggle = self.switch_row(
                &extension.name,
                extension.enabled,
                sel!(extensionToggled:),
                Some(&extension.id),
                mtm,
            );
            let (remove_chip, remove) =
                self.row_button(text(Text::SettingsRemove), sel!(removeExtension:), mtm);
            remove.setIdentifier(Some(&NSString::from_str(&extension.id)));
            name_row_button(&remove, Text::SettingsRemove, &extension.name);
            let row = NSStackView::new(mtm);
            row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
            row.setSpacing(space::SMALL);
            row.addArrangedSubview(&toggle);
            if extension.has_options {
                let (options_chip, options) = self.row_button(
                    text(Text::SettingsExtensionOptions),
                    sel!(openExtensionOptions:),
                    mtm,
                );
                options.setIdentifier(Some(&NSString::from_str(&extension.id)));
                name_row_button(&options, Text::SettingsExtensionOptions, &extension.name);
                row.addArrangedSubview(&options_chip);
            }
            row.addArrangedSubview(&remove_chip);
            rows.push(Retained::into_super(row));
        }
        if rows.is_empty() {
            let empty =
                controls::secondary_label(text(Text::SettingsNoExtensions), type_size::BODY, mtm);
            rows.push(into_view(empty));
        }
        let add = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(text(Text::SettingsAddExtension)),
                Some(self),
                Some(sel!(addExtension:)),
                mtm,
            )
        };
        rows.push(into_view(add));
        rows.push(note(Text::SettingsExtensionsNote, mtm));
        stacked(rows, mtm)
    }
}
