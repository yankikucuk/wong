//! The Extensions pane: installed web extensions, one row each with
//! "Options…", "Remove" and its switch, then "Add Extension…" and the
//! note (ADR 0040). An extension whose service worker runs as a page
//! says so under its name and gets a second row with that workaround's
//! switch (ADR 0047).

use super::form::{empty_row, note_row};
use super::*;
use crate::ui::extensions::page_background::Status as BackgroundStatus;

impl SettingsWindowController {
    /// The pane's one section.
    pub(super) fn extensions_pane(&self, content: &mut PaneContent, mtm: MainThreadMarker) {
        content.section(text(Text::SettingsInstalledExtensions));
        content.card(self.extensions_rows(mtm));
    }

    /// Installed extensions, then the add button and the note.
    fn extensions_rows(&self, mtm: MainThreadMarker) -> Vec<Retained<NSView>> {
        let mut rows: Vec<Retained<NSView>> = Vec::new();
        for extension in crate::ui::extensions::installed() {
            let background = crate::ui::extensions::background_status(&extension.id);
            let mut row = Row::new(&extension.name).with_leading(
                crate::ui::design::icon_tiles::grey_circle("puzzlepiece.extension.fill", mtm),
            );
            if let Some(note) = background_note(&background) {
                row = row.with_subtitle(&note);
            }
            if extension.has_options {
                let (options_button, options) = self.row_button(
                    text(Text::SettingsExtensionOptions),
                    sel!(openExtensionOptions:),
                    mtm,
                );
                options.setIdentifier(Some(&NSString::from_str(&extension.id)));
                name_row_button(&options, Text::SettingsExtensionOptions, &extension.name);
                row = row.with_trailing(options_button);
            }
            let (remove_button, remove) =
                self.row_button(text(Text::SettingsRemove), sel!(removeExtension:), mtm);
            remove.setIdentifier(Some(&NSString::from_str(&extension.id)));
            name_row_button(&remove, Text::SettingsRemove, &extension.name);
            row = row.with_trailing(remove_button).with_trailing(self.switch(
                &extension.name,
                extension.enabled,
                sel!(extensionToggled:),
                Some(&extension.id),
                mtm,
            ));
            rows.push(row.build(CONTENT_WIDTH, mtm));
            if let BackgroundStatus::Prepared { on } = background {
                rows.push(self.background_switch_row(&extension.id, &extension.name, on, mtm));
            }
        }
        if rows.is_empty() {
            rows.push(empty_row(Text::SettingsNoExtensions, mtm));
        }
        let (add, _) = self.row_button(text(Text::SettingsAddExtension), sel!(addExtension:), mtm);
        rows.push(grouped::content_row(&add, CONTENT_WIDTH, space::SMALL, mtm));
        rows.push(note_row(Text::SettingsExtensionsNote, mtm));
        rows
    }

    /// "Background as a page" with its switch, for extension `id`. Its
    /// spoken label names the extension, since every such row has the
    /// same title.
    fn background_switch_row(
        &self,
        id: &str,
        name: &str,
        on: bool,
        mtm: MainThreadMarker,
    ) -> Retained<NSView> {
        let title = text(Text::SettingsExtensionBackgroundAsPage);
        let spoken = format!("{name}: {title}");
        let mut row = Row::new(title).with_trailing(self.switch(
            &spoken,
            on,
            sel!(extensionBackgroundToggled:),
            Some(id),
            mtm,
        ));
        if !on {
            row = row.with_subtitle(text(Text::SettingsExtensionBackgroundAsPageOff));
        }
        row.build(CONTENT_WIDTH, mtm)
    }
}

/// The line under an extension's name about its background: that it runs
/// as a page, or why it stays a service worker.
fn background_note(status: &BackgroundStatus) -> Option<String> {
    match status {
        BackgroundStatus::Prepared { on: true } => {
            Some(text(Text::SettingsExtensionBackgroundAsPageNote).to_string())
        }
        BackgroundStatus::Refused { features } if !features.is_empty() => {
            let names: Vec<&str> = features.iter().map(|feature| feature.label()).collect();
            Some(
                text(Text::SettingsExtensionBackgroundKept)
                    .replace("{features}", &names.join(", ")),
            )
        }
        _ => None,
    }
}
