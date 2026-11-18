//! The Search pane: search shortcuts, also called bangs (project
//! decision 60d, ADR 0039).
//!
//! The default engine and the engines the user added stay in General,
//! where they were. The pane is one section (ADR 0040):
//!
//! - its header holds Export…, Import… and Restore Defaults…;
//! - its card has one row per shortcut: the name with its `!trigger` in
//!   a keycap, under it the address and where it applies (every
//!   container, or each chosen container's mark and name), and Edit…,
//!   Delete and the switch at the far end. A row that is off is dimmed;
//! - then "Add Shortcut…" and a note on how to type them.
//!
//! The rules live in `model::search_shortcuts`; this file only shows and
//! asks.

use super::form::{empty_row, note_row};
use super::*;
use crate::model::search_shortcuts::{
    self, EntryProblem, FileProblem, ImportOutcome, SHARED_SCOPE, SearchShortcut, ShortcutDraft,
    ShortcutProblem,
};
use crate::ui::dialogs::container_ui;
use crate::ui::dialogs::search_shortcut_dialog::{self, Purpose};

/// The largest file Import… reads; an export of the most shortcuts a set
/// may hold is far smaller.
const IMPORT_SIZE_LIMIT: u64 = 1024 * 1024;

/// How many skipped entries the import question names one by one.
const SKIPPED_SHOWN: usize = 8;

/// The file name Export… suggests.
const EXPORT_FILE_NAME: &str = "wong-search-shortcuts.json";

impl SettingsWindowController {
    /// The whole pane: the header with the set's tools, the list, "Add
    /// Shortcut…" and the note.
    pub(super) fn search_shortcuts_pane(&self, content: &mut PaneContent, mtm: MainThreadMarker) {
        let shortcuts = settings::search_shortcuts();
        content.section_with(
            text(Text::SettingsSearchShortcutsTitle),
            self.search_shortcut_tools(&shortcuts, mtm),
        );
        let containers = settings::containers().list;
        let mut rows: Vec<Retained<NSView>> = shortcuts
            .list
            .iter()
            .map(|shortcut| self.search_shortcut_row(shortcut, &containers, mtm))
            .collect();
        if rows.is_empty() {
            rows.push(empty_row(Text::SettingsSearchShortcutsEmpty, mtm));
        }
        let (add, _) = self.row_button(
            text(Text::SettingsAddSearchShortcut),
            sel!(addSearchShortcut:),
            mtm,
        );
        rows.push(grouped::content_row(&add, CONTENT_WIDTH, space::SMALL, mtm));
        rows.push(note_row(Text::SettingsSearchShortcutsNote, mtm));
        content.card(rows);
    }

    /// Export…, Import… and Restore Defaults…, for the section header.
    /// Restore Defaults is unavailable while every built-in is as it
    /// ships.
    fn search_shortcut_tools(
        &self,
        shortcuts: &search_shortcuts::SearchShortcuts,
        mtm: MainThreadMarker,
    ) -> Vec<Retained<NSView>> {
        [
            (Text::SettingsShortcutExport, sel!(exportSearchShortcuts:)),
            (Text::SettingsShortcutImport, sel!(importSearchShortcuts:)),
            (
                Text::SettingsRestoreSearchShortcuts,
                sel!(restoreSearchShortcuts:),
            ),
        ]
        .into_iter()
        .map(|(title, action)| {
            let (fill, button) = self.row_button(text(title), action, mtm);
            if action == sel!(restoreSearchShortcuts:) {
                button.setEnabled(shortcuts.differs_from_stock(settings::resolved_language()));
            }
            fill
        })
        .collect()
    }

    /// One shortcut's row: the name and its `!trigger`, the address and
    /// where it applies under them, then Edit…, Delete and the switch.
    /// Every control's identifier is the shortcut's id.
    fn search_shortcut_row(
        &self,
        shortcut: &SearchShortcut,
        containers: &[crate::model::containers::Container],
        mtm: MainThreadMarker,
    ) -> Retained<NSView> {
        let mut row = Row::new(&shortcut.name)
            .with_title_weight(Weight::Medium)
            .with_title_accessory(controls::keycap(&shortcut.typed_trigger(), mtm))
            .with_detail_view(details_line(shortcut, containers, mtm))
            // Off: kept and editable, but plainly not in use.
            .dimmed(!shortcut.enabled);
        for (title, action) in [
            (Text::SettingsEditContainer, sel!(editSearchShortcut:)),
            (Text::WorkspaceDelete, sel!(deleteSearchShortcut:)),
        ] {
            let (fill, button) = self.row_button(text(title), action, mtm);
            button.setIdentifier(Some(&NSString::from_str(&shortcut.id)));
            name_row_button(&button, title, &shortcut.name);
            row = row.with_trailing(fill);
        }
        let switch = self.switch(
            &shortcut.name,
            shortcut.enabled,
            sel!(searchShortcutToggled:),
            Some(&shortcut.id),
            mtm,
        );
        switch.setToolTip(Some(&NSString::from_str(text(if shortcut.enabled {
            Text::SettingsSearchShortcutOn
        } else {
            Text::SettingsSearchShortcutOff
        }))));
        row.with_trailing(switch).build(CONTENT_WIDTH, mtm)
    }

    /// "Add Shortcut…": asks until what was typed passes the checks or
    /// the dialog is cancelled.
    pub(super) fn add_search_shortcut(&self) {
        self.ask_for_search_shortcut(None);
    }

    /// "Edit…" beside the shortcut with `id`.
    pub(super) fn edit_search_shortcut(&self, id: &str) {
        if settings::search_shortcuts().get(id).is_some() {
            self.ask_for_search_shortcut(Some(id));
        }
    }

    /// The shortcut dialog for a new shortcut (`id` is `None`) or the
    /// one with `id`, again and again until what was typed passes or the
    /// dialog is cancelled; then the set is saved.
    fn ask_for_search_shortcut(&self, id: Option<&str>) {
        let mtm = self.mtm();
        let containers = settings::containers().list;
        let (purpose, mut typed) =
            match id.and_then(|id| settings::search_shortcuts().get(id).cloned()) {
                Some(shortcut) => (Purpose::Edit, ShortcutDraft::from_shortcut(&shortcut)),
                None => (Purpose::Add, ShortcutDraft::default()),
            };
        let mut problem: Option<ShortcutProblem> = None;
        loop {
            let Some(answer) =
                search_shortcut_dialog::ask(purpose, &typed, problem.as_ref(), &containers, mtm)
            else {
                return;
            };
            // Read again: the dialog was modal, but the set is shared.
            let mut shortcuts = settings::search_shortcuts();
            let result = match id {
                Some(id) => shortcuts.edit(id, &answer),
                None => shortcuts.add(&answer, &new_uuid()),
            };
            match result {
                Ok(()) => {
                    settings::set_search_shortcuts(&shortcuts);
                    self.rebuild();
                    return;
                }
                Err(found) => {
                    problem = Some(found);
                    typed = answer;
                }
            }
        }
    }

    /// The switch beside the shortcut with `id` was clicked. Switching on
    /// a shortcut whose trigger another one answers is refused and said.
    pub(super) fn toggle_search_shortcut(&self, id: &str, on: bool) {
        let mut shortcuts = settings::search_shortcuts();
        match shortcuts.set_enabled(id, on) {
            Ok(()) => settings::set_search_shortcuts(&shortcuts),
            Err(problem) => {
                let typed = shortcuts
                    .get(id)
                    .map(ShortcutDraft::from_shortcut)
                    .unwrap_or_default();
                crate::ui::design::dialog_window::Dialog::new(text(
                    Text::SettingsSearchShortcutCannotTurnOn,
                ))
                .icon(crate::ui::design::dialog_window::DialogIcon::Warning(
                    "exclamationmark.triangle",
                ))
                .message(&search_shortcut_dialog::problem_text(&problem, &typed))
                .run_modal(self.mtm());
            }
        }
        self.rebuild();
    }

    /// "Delete" beside the shortcut with `id`, after asking. A built-in
    /// can come back with Restore Defaults; the question says so.
    pub(super) fn delete_search_shortcut(&self, id: &str) {
        let mtm = self.mtm();
        let Some(shortcut) = settings::search_shortcuts().get(id).cloned() else {
            return;
        };
        let answer = crate::ui::design::dialog_window::Dialog::new(
            &text(Text::SearchShortcutDeleteTitle).replace("{name}", &shortcut.name),
        )
        .icon(crate::ui::design::dialog_window::DialogIcon::Danger(
            "trash.fill",
        ))
        .message(text(if shortcut.is_built_in() {
            Text::SearchShortcutDeleteBuiltInNote
        } else {
            Text::SearchShortcutDeleteOwnNote
        }))
        .destructive(text(Text::WorkspaceDelete))
        .cancel()
        .run_modal(mtm);
        if !answer.is_confirmed() {
            return;
        }
        let mut shortcuts = settings::search_shortcuts();
        shortcuts.remove(id);
        settings::set_search_shortcuts(&shortcuts);
        self.rebuild();
    }

    /// "Restore Defaults…": after asking, every built-in comes back as it
    /// ships; the user's own shortcuts stay.
    pub(super) fn restore_search_shortcuts(&self) {
        let answer =
            crate::ui::design::dialog_window::Dialog::new(text(Text::SearchShortcutRestoreTitle))
                .icon(crate::ui::design::dialog_window::DialogIcon::Symbol(
                    "arrow.counterclockwise",
                ))
                .message(text(Text::SearchShortcutRestoreNote))
                .confirm(text(Text::SearchShortcutRestore))
                .cancel()
                .run_modal(self.mtm());
        if !answer.is_confirmed() {
            return;
        }
        let mut shortcuts = settings::search_shortcuts();
        shortcuts.restore_defaults(settings::resolved_language());
        settings::set_search_shortcuts(&shortcuts);
        self.rebuild();
    }

    /// "Export…": the whole set to a JSON file of the documented format
    /// (ADR 0039). A file that cannot be written is said.
    pub(super) fn export_search_shortcuts(&self) {
        let mtm = self.mtm();
        let panel = objc2_app_kit::NSSavePanel::savePanel(mtm);
        panel.setNameFieldStringValue(&NSString::from_str(EXPORT_FILE_NAME));
        if panel.runModal() != objc2_app_kit::NSModalResponseOK {
            return;
        }
        let Some(path) = panel.URL().and_then(|url| url.path()) else {
            return;
        };
        let content = settings::search_shortcuts().export();
        if std::fs::write(path.to_string(), content).is_err() {
            tell(Text::SearchShortcutExportFailed, mtm);
        }
    }

    /// "Import…": reads a file, says what it would skip, and replaces the
    /// set with the file's after the user agrees.
    pub(super) fn import_search_shortcuts(&self) {
        let mtm = self.mtm();
        let panel = objc2_app_kit::NSOpenPanel::openPanel(mtm);
        panel.setCanChooseFiles(true);
        panel.setCanChooseDirectories(false);
        panel.setAllowsMultipleSelection(false);
        if panel.runModal() != objc2_app_kit::NSModalResponseOK {
            return;
        }
        let Some(path) = panel.URL().and_then(|url| url.path()) else {
            return;
        };
        let path = std::path::PathBuf::from(path.to_string());
        let too_large = std::fs::metadata(&path).is_ok_and(|file| file.len() > IMPORT_SIZE_LIMIT);
        let content = if too_large {
            None
        } else {
            std::fs::read_to_string(&path).ok()
        };
        let Some(content) = content else {
            tell(Text::SearchShortcutImportUnreadable, mtm);
            return;
        };
        let known: Vec<String> = settings::containers()
            .list
            .into_iter()
            .map(|container| container.id)
            .collect();
        let outcome = match search_shortcuts::import(
            &content,
            &settings::search_shortcuts(),
            &known,
            settings::resolved_language(),
            &mut new_uuid,
        ) {
            Ok(outcome) => outcome,
            Err(problem) => {
                let message = match problem {
                    FileProblem::NotShortcutsFile => Text::SearchShortcutImportNotAFile,
                    FileProblem::NewerVersion => Text::SearchShortcutImportNewer,
                };
                tell(message, mtm);
                return;
            }
        };
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        if confirm_import(&outcome, &file_name, mtm) {
            settings::set_search_shortcuts(&outcome.shortcuts);
            self.rebuild();
        }
    }
}

/// The line under a shortcut's name: its address without `https://`
/// (cut in the middle when long), a dot, and where it applies.
fn details_line(
    shortcut: &SearchShortcut,
    containers: &[crate::model::containers::Container],
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let shown_address = shortcut
        .url
        .strip_prefix("https://")
        .unwrap_or(&shortcut.url);
    let address = controls::secondary_label(shown_address, type_size::FOOTNOTE, mtm);
    address.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByTruncatingMiddle);
    address.setToolTip(Some(&NSString::from_str(&shortcut.url)));
    address.setContentCompressionResistancePriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityDefaultLow - 1.0,
        objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
    );
    let line = NSStackView::new(mtm);
    line.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    line.setSpacing(space::EXTRA_SMALL);
    line.addArrangedSubview(&address);
    line.addArrangedSubview(&controls::secondary_label("·", type_size::FOOTNOTE, mtm));
    match &shortcut.containers {
        None => line.addArrangedSubview(&controls::secondary_label(
            text(Text::SearchShortcutScopeEverywhere),
            type_size::FOOTNOTE,
            mtm,
        )),
        Some(chosen) => {
            let mut named = 0;
            for id in chosen {
                if id == SHARED_SCOPE {
                    line.addArrangedSubview(&controls::secondary_label(
                        text(Text::SearchShortcutScopeShared),
                        type_size::FOOTNOTE,
                        mtm,
                    ));
                    named += 1;
                } else if let Some(container) =
                    containers.iter().find(|container| container.id == *id)
                {
                    let mark = objc2_app_kit::NSImageView::imageViewWithImage(
                        &container_ui::mark(container),
                        mtm,
                    );
                    line.addArrangedSubview(&mark);
                    line.addArrangedSubview(&controls::secondary_label(
                        &container.name,
                        type_size::FOOTNOTE,
                        mtm,
                    ));
                    named += 1;
                }
            }
            if named == 0 {
                // Every chosen container was deleted: it applies nowhere.
                line.addArrangedSubview(&controls::secondary_label(
                    text(Text::SearchShortcutScopeNowhere),
                    type_size::FOOTNOTE,
                    mtm,
                ));
            }
        }
    }
    Retained::into_super(line)
}

/// Asks before an import is merged into the set (decision 63/3): how
/// many shortcuts the file adds and how many it updates, which entries
/// it skips and why, and which end up switched off.
fn confirm_import(outcome: &ImportOutcome, file_name: &str, mtm: MainThreadMarker) -> bool {
    // Paragraphs: the summary, the entries left out (one line each), the
    // ones that come in switched off.
    let mut paragraphs = vec![
        text(Text::SearchShortcutImportSummary)
            .replace("{count}", &outcome.imported().to_string())
            .replace("{added}", &outcome.added.to_string())
            .replace("{updated}", &outcome.updated.to_string())
            .replace("{file}", file_name),
    ];
    if !outcome.skipped.is_empty() {
        let mut lines = vec![
            text(Text::SearchShortcutImportSkipped)
                .replace("{count}", &outcome.skipped.len().to_string()),
        ];
        for entry in outcome.skipped.iter().take(SKIPPED_SHOWN) {
            let label = entry.name.clone().unwrap_or_else(|| {
                text(Text::SearchShortcutEntryNumber)
                    .replace("{number}", &entry.position.to_string())
            });
            lines.push(format!("• {label}: {}", entry_problem_text(&entry.problem)));
        }
        if outcome.skipped.len() > SKIPPED_SHOWN {
            let more = outcome.skipped.len() - SKIPPED_SHOWN;
            lines.push(text(Text::SearchShortcutImportMore).replace("{count}", &more.to_string()));
        }
        paragraphs.push(lines.join("\n"));
    }
    if !outcome.switched_off.is_empty() {
        paragraphs.push(
            text(Text::SearchShortcutImportSwitchedOff)
                .replace("{names}", &outcome.switched_off.join(", ")),
        );
    }
    crate::ui::design::dialog_window::Dialog::new(text(Text::SearchShortcutImportTitle))
        .icon(crate::ui::design::dialog_window::DialogIcon::Symbol(
            "square.and.arrow.down.fill",
        ))
        .message(&paragraphs.join("\n\n"))
        .confirm(text(Text::SearchShortcutImportConfirm))
        .cancel()
        .run_modal(mtm)
        .is_confirmed()
}

/// Why an imported entry was skipped, in a few words.
fn entry_problem_text(problem: &EntryProblem) -> String {
    match problem {
        EntryProblem::Malformed => text(Text::SearchShortcutEntryMalformed).to_string(),
        EntryProblem::NoKnownContainer => text(Text::SearchShortcutEntryNoContainer).to_string(),
        EntryProblem::TooMany => text(Text::SearchShortcutEntryTooMany).to_string(),
        EntryProblem::Invalid(problem) => {
            search_shortcut_dialog::problem_text(problem, &ShortcutDraft::default())
        }
    }
}

/// A plain alert saying `message`.
fn tell(message: Text, mtm: MainThreadMarker) {
    crate::ui::design::dialog_window::Dialog::new(text(message))
        .icon(crate::ui::design::dialog_window::DialogIcon::Warning(
            "exclamationmark.triangle",
        ))
        .run_modal(mtm);
}

/// A fresh UUID for a new shortcut's id.
fn new_uuid() -> String {
    objc2_foundation::NSUUID::new().UUIDString().to_string()
}
