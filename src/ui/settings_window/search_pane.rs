//! The Search pane: search shortcuts, also called bangs (project
//! decision 60d, ADR 0039).
//!
//! Like Shortcuts, the pane is not a label/control form: each shortcut's
//! row needs the window's width for its name, trigger, address and
//! scope (ADR 0030: a form's control column is about 300 points). The
//! default engine and the engines the user added stay in General, where
//! they were.
//!
//! - A tool row: "Add Shortcut…" at the leading end; Export…, Import…
//!   and Restore Defaults… at the far end, as the Shortcuts pane has them.
//! - A scrolling list, one row per shortcut: its switch, its name and
//!   `!trigger`, Edit… and Delete; under the name its address and where
//!   it applies (every container, or each chosen container's mark and
//!   name). A row that is off is dimmed.
//! - A note on how to type them.
//!
//! The rules live in `model::search_shortcuts`; this file only shows and
//! asks.

use super::*;
use crate::model::search_shortcuts::{
    self, EntryProblem, FileProblem, ImportOutcome, SHARED_SCOPE, SearchShortcut, ShortcutDraft,
    ShortcutProblem,
};
use crate::ui::design::flipped_view::FlippedView;
use crate::ui::dialogs::container_ui;
use crate::ui::dialogs::search_shortcut_dialog::{self, Purpose};

/// Visible height of the shortcut list: about eight rows, with the rest
/// a scroll away.
const LIST_HEIGHT: f64 = 380.0;

/// Room the list leaves for its scroller.
const SCROLLER_ROOM: f64 = 16.0;

/// The largest file Import… reads; an export of the most shortcuts a set
/// may hold is far smaller.
const IMPORT_SIZE_LIMIT: u64 = 1024 * 1024;

/// How many skipped entries the import question names one by one.
const SKIPPED_SHOWN: usize = 8;

/// The file name Export… suggests.
const EXPORT_FILE_NAME: &str = "wong-search-shortcuts.json";

/// How wide the pane's content is: the window less its insets.
fn pane_width() -> f64 {
    Pane::Search.window_width() - 2.0 * CONTENT_INSET
}

impl SettingsWindowController {
    /// The whole pane: tools, the list, the note.
    pub(super) fn search_shortcuts_pane(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let shortcuts = settings::search_shortcuts();
        let views = vec![
            self.search_shortcut_tools(&shortcuts, mtm),
            self.search_shortcut_list(&shortcuts, mtm),
            note_of_width(Text::SettingsSearchShortcutsNote, pane_width(), mtm),
        ];
        stacked(views, mtm)
    }

    /// "Add Shortcut…" at the leading end; Export…, Import… and Restore
    /// Defaults… at the far end. Restore Defaults is dimmed while every
    /// built-in is as it ships.
    fn search_shortcut_tools(
        &self,
        shortcuts: &search_shortcuts::SearchShortcuts,
        mtm: MainThreadMarker,
    ) -> Retained<NSView> {
        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setSpacing(space::SMALL);
        row.widthAnchor()
            .constraintEqualToConstant(pane_width())
            .setActive(true);
        let (add, _) = controls::push_button(
            text(Text::SettingsAddSearchShortcut),
            false,
            sel!(addSearchShortcut:),
            self,
            mtm,
        );
        row.addView_inGravity(&add, objc2_app_kit::NSStackViewGravity::Leading);
        for (title, action) in [
            (Text::SettingsShortcutExport, sel!(exportSearchShortcuts:)),
            (Text::SettingsShortcutImport, sel!(importSearchShortcuts:)),
            (
                Text::SettingsRestoreSearchShortcuts,
                sel!(restoreSearchShortcuts:),
            ),
        ] {
            let (chip, button) = self.row_button(text(title), action, mtm);
            if action == sel!(restoreSearchShortcuts:) {
                button.setEnabled(shortcuts.differs_from_stock(settings::resolved_language()));
            }
            row.addView_inGravity(&chip, objc2_app_kit::NSStackViewGravity::Trailing);
        }
        Retained::into_super(row)
    }

    /// Every shortcut, one row each, in a list that scrolls past
    /// [`LIST_HEIGHT`].
    fn search_shortcut_list(
        &self,
        shortcuts: &search_shortcuts::SearchShortcuts,
        mtm: MainThreadMarker,
    ) -> Retained<NSView> {
        let containers = settings::containers().list;
        let list = NSStackView::new(mtm);
        list.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        list.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
        list.setSpacing(space::MEDIUM);
        list.setTranslatesAutoresizingMaskIntoConstraints(false);
        if shortcuts.list.is_empty() {
            list.addArrangedSubview(&controls::secondary_label(
                text(Text::SettingsSearchShortcutsEmpty),
                type_size::BODY,
                mtm,
            ));
        }
        for shortcut in &shortcuts.list {
            list.addArrangedSubview(&self.search_shortcut_row(shortcut, &containers, mtm));
        }
        let document = FlippedView::new(mtm);
        document.setTranslatesAutoresizingMaskIntoConstraints(false);
        document.addSubview(&list);
        let scroll = objc2_app_kit::NSScrollView::new(mtm);
        scroll.setHasVerticalScroller(true);
        scroll.setAutohidesScrollers(true);
        scroll.setDrawsBackground(false);
        scroll.setHorizontalScrollElasticity(objc2_app_kit::NSScrollElasticity::None);
        scroll.setDocumentView(Some(&document));
        let clip = scroll.contentView();
        for constraint in [
            list.topAnchor()
                .constraintEqualToAnchor_constant(&document.topAnchor(), space::EXTRA_SMALL),
            list.leadingAnchor()
                .constraintEqualToAnchor(&document.leadingAnchor()),
            list.bottomAnchor()
                .constraintEqualToAnchor_constant(&document.bottomAnchor(), -space::EXTRA_SMALL),
            list.widthAnchor()
                .constraintEqualToConstant(pane_width() - SCROLLER_ROOM),
            document
                .topAnchor()
                .constraintEqualToAnchor(&clip.topAnchor()),
            document
                .leadingAnchor()
                .constraintEqualToAnchor(&clip.leadingAnchor()),
            document
                .widthAnchor()
                .constraintEqualToAnchor(&clip.widthAnchor()),
            scroll.widthAnchor().constraintEqualToConstant(pane_width()),
            scroll.heightAnchor().constraintEqualToConstant(LIST_HEIGHT),
        ] {
            constraint.setActive(true);
        }
        *self.ivars().search_list.borrow_mut() = Some(scroll.clone());
        Retained::into_super(scroll)
    }

    /// How far the shortcut list is scrolled, before a rebuild replaces
    /// it; `None` when no list is shown.
    pub(super) fn search_list_offset(&self) -> Option<f64> {
        let list = self.ivars().search_list.borrow();
        list.as_ref()
            .map(|scroll| scroll.contentView().bounds().origin.y)
    }

    /// Scrolls the new shortcut list to `offset`, so switching a shortcut
    /// on or off near the end of the list does not jump back to its top.
    /// Call once the window holds the new list.
    pub(super) fn scroll_search_list_to(&self, offset: f64) {
        let Some(scroll) = self.ivars().search_list.borrow().clone() else {
            return;
        };
        scroll.layoutSubtreeIfNeeded();
        let clip = scroll.contentView();
        clip.scrollToPoint(NSPoint::new(0.0, offset));
        scroll.reflectScrolledClipView(&clip);
    }

    /// One shortcut's row: the switch, the name and its `!trigger`, then
    /// Edit… and Delete at the far end; under the name, the address and
    /// where it applies. Every control's identifier is the shortcut's id.
    fn search_shortcut_row(
        &self,
        shortcut: &SearchShortcut,
        containers: &[crate::model::containers::Container],
        mtm: MainThreadMarker,
    ) -> Retained<NSView> {
        let switch = panel::switch(
            shortcut.enabled,
            &colors::ACCENT.color(),
            &shortcut.name,
            sel!(searchShortcutToggled:),
            self,
            mtm,
        );
        switch.setIdentifier(Some(&NSString::from_str(&shortcut.id)));
        switch.setToolTip(Some(&NSString::from_str(text(if shortcut.enabled {
            Text::SettingsSearchShortcutOn
        } else {
            Text::SettingsSearchShortcutOff
        }))));

        let name = controls::label(&shortcut.name, type_size::BODY, Weight::Medium, mtm);
        name.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByTruncatingTail);
        name.setToolTip(Some(&NSString::from_str(&shortcut.name)));
        name.setContentCompressionResistancePriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityDefaultLow,
            objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
        );
        let trigger = controls::key_label(&shortcut.typed_trigger(), mtm);
        let title_line = NSStackView::new(mtm);
        title_line.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        title_line.setSpacing(space::SMALL);
        title_line.addArrangedSubview(&name);
        title_line.addArrangedSubview(&trigger);

        let words = NSStackView::new(mtm);
        words.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        words.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
        words.setSpacing(space::HAIRLINE);
        words.addArrangedSubview(&title_line);
        words.addArrangedSubview(&details_line(shortcut, containers, mtm));
        // The words take whatever room the switch and the chips leave, so
        // every row's chips end on one line at the row's edge.
        words.setContentHuggingPriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityDefaultLow - 1.0,
            objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
        );
        // A vertical stack holds its width to its widest line with its
        // own hugging priority; this one may grow past it.
        words.setHuggingPriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityDefaultLow - 1.0,
            objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
        );
        words.setContentCompressionResistancePriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityDefaultLow,
            objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
        );
        if !shortcut.enabled {
            // Off: kept and editable, but plainly not in use.
            words.setAlphaValue(0.5);
        }

        let actions = NSStackView::new(mtm);
        actions.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        actions.setSpacing(space::TIGHT);
        for (title, action) in [
            (Text::SettingsEditContainer, sel!(editSearchShortcut:)),
            (Text::WorkspaceDelete, sel!(deleteSearchShortcut:)),
        ] {
            let (chip, button) = self.row_button(text(title), action, mtm);
            button.setIdentifier(Some(&NSString::from_str(&shortcut.id)));
            name_row_button(&button, title, &shortcut.name);
            actions.addArrangedSubview(&chip);
        }
        actions.setContentCompressionResistancePriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityRequired,
            objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
        );
        actions.setContentHuggingPriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityRequired,
            objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
        );

        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setDistribution(objc2_app_kit::NSStackViewDistribution::Fill);
        row.setAlignment(objc2_app_kit::NSLayoutAttribute::CenterY);
        row.setSpacing(space::MEDIUM);
        row.addArrangedSubview(&switch);
        row.addArrangedSubview(&words);
        row.addArrangedSubview(&actions);
        row.widthAnchor()
            .constraintEqualToConstant(pane_width() - SCROLLER_ROOM)
            .setActive(true);
        Retained::into_super(row)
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
                let alert = NSAlert::new(self.mtm());
                alert.setMessageText(&NSString::from_str(text(
                    Text::SettingsSearchShortcutCannotTurnOn,
                )));
                alert.setInformativeText(&NSString::from_str(
                    &search_shortcut_dialog::problem_text(&problem, &typed),
                ));
                alert.runModal();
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
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(
            &text(Text::SearchShortcutDeleteTitle).replace("{name}", &shortcut.name),
        ));
        alert.setInformativeText(&NSString::from_str(text(if shortcut.is_built_in() {
            Text::SearchShortcutDeleteBuiltInNote
        } else {
            Text::SearchShortcutDeleteOwnNote
        })));
        alert.addButtonWithTitle(&NSString::from_str(text(Text::WorkspaceDelete)));
        crate::ui::design::dialog::add_cancel_button(&alert);
        if alert.runModal() != NSAlertFirstButtonReturn {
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
        let alert = NSAlert::new(self.mtm());
        alert.setMessageText(&NSString::from_str(text(Text::SearchShortcutRestoreTitle)));
        alert.setInformativeText(&NSString::from_str(text(Text::SearchShortcutRestoreNote)));
        alert.addButtonWithTitle(&NSString::from_str(text(Text::SearchShortcutRestore)));
        crate::ui::design::dialog::add_cancel_button(&alert);
        if alert.runModal() != NSAlertFirstButtonReturn {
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
    let address = controls::secondary_label(shown_address, type_size::CAPTION, mtm);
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
    line.addArrangedSubview(&controls::secondary_label("·", type_size::CAPTION, mtm));
    match &shortcut.containers {
        None => line.addArrangedSubview(&controls::secondary_label(
            text(Text::SearchShortcutScopeEverywhere),
            type_size::CAPTION,
            mtm,
        )),
        Some(chosen) => {
            let mut named = 0;
            for id in chosen {
                if id == SHARED_SCOPE {
                    line.addArrangedSubview(&controls::secondary_label(
                        text(Text::SearchShortcutScopeShared),
                        type_size::CAPTION,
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
                        type_size::CAPTION,
                        mtm,
                    ));
                    named += 1;
                }
            }
            if named == 0 {
                // Every chosen container was deleted: it applies nowhere.
                line.addArrangedSubview(&controls::secondary_label(
                    text(Text::SearchShortcutScopeNowhere),
                    type_size::CAPTION,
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
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(text(Text::SearchShortcutImportTitle)));
    alert.setInformativeText(&NSString::from_str(&paragraphs.join("\n\n")));
    alert.addButtonWithTitle(&NSString::from_str(text(Text::SearchShortcutImportConfirm)));
    crate::ui::design::dialog::add_cancel_button(&alert);
    alert.runModal() == NSAlertFirstButtonReturn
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
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(text(message)));
    alert.runModal();
}

/// A fresh UUID for a new shortcut's id.
fn new_uuid() -> String {
    objc2_foundation::NSUUID::new().UUIDString().to_string()
}
