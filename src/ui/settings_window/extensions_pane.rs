//! The Extensions pane: installed web extensions.

use super::*;

impl SettingsWindowController {
    /// Installed extensions with an on/off checkbox and "Remove", then
    /// "Add Extension…".
    pub(super) fn extensions_list(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let mut rows: Vec<Retained<NSView>> = Vec::new();
        for extension in crate::ui::extensions::installed() {
            let toggle = unsafe {
                NSButton::checkboxWithTitle_target_action(
                    &NSString::from_str(&extension.name),
                    Some(self),
                    Some(sel!(extensionToggled:)),
                    mtm,
                )
            };
            toggle.setIdentifier(Some(&NSString::from_str(&extension.id)));
            toggle.setState(if extension.enabled {
                objc2_app_kit::NSControlStateValueOn
            } else {
                objc2_app_kit::NSControlStateValueOff
            });
            let remove = unsafe {
                NSButton::buttonWithTitle_target_action(
                    &NSString::from_str(text(Text::SettingsRemove)),
                    Some(self),
                    Some(sel!(removeExtension:)),
                    mtm,
                )
            };
            remove.setIdentifier(Some(&NSString::from_str(&extension.id)));
            name_row_button(&remove, Text::SettingsRemove, &extension.name);
            remove.setControlSize(objc2_app_kit::NSControlSize::Small);
            let row = NSStackView::new(mtm);
            row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
            row.setSpacing(space::SMALL);
            row.addArrangedSubview(&toggle);
            if extension.has_options {
                let options = unsafe {
                    NSButton::buttonWithTitle_target_action(
                        &NSString::from_str(text(Text::SettingsExtensionOptions)),
                        Some(self),
                        Some(sel!(openExtensionOptions:)),
                        mtm,
                    )
                };
                options.setIdentifier(Some(&NSString::from_str(&extension.id)));
                options.setControlSize(objc2_app_kit::NSControlSize::Small);
                name_row_button(&options, Text::SettingsExtensionOptions, &extension.name);
                row.addArrangedSubview(&options);
            }
            row.addArrangedSubview(&remove);
            rows.push(Retained::into_super(row));
        }
        if rows.is_empty() {
            let empty = NSTextField::labelWithString(
                &NSString::from_str(text(Text::SettingsNoExtensions)),
                mtm,
            );
            empty.setTextColor(Some(&NSColor::secondaryLabelColor()));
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
