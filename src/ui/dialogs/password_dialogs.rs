//! The password manager's dialogs (project decision 80; ADR 0048,
//! "Settings > Passwords", "Import from Bitwarden" and "Phase 2"):
//! editing a login, deleting one, the questions and answers of an import,
//! and the warning and answer of an export.
//!
//! Like every dialog of wong they are wong's own dialog window
//! (`design::dialog_window`) with the redesign's fields and switches.
//! They only ask; Settings > Passwords decides and stores.

use objc2_app_kit::{NSControlStateValueOn, NSPopUpButton};
use objc2_foundation::{MainThreadMarker, NSString};

use crate::localization::{Text, text};
use crate::model::passwords::import::{ImportPlan, ImportTarget, SkipCounts};
use crate::model::passwords::login::LoginMetadata;
use crate::model::passwords::matching::subdomains_allowed;
use crate::model::passwords::secret::Secret;
use crate::ui::design::dialog_window::{ButtonRole, Dialog, DialogIcon};
use crate::ui::design::{dialog, popup};
use crate::ui::dialogs::library_dialogs::form_with_widths;

/// How wide the fields and switch rows are: room for the longest switch
/// text, "Offer in every container and private windows", beside its
/// switch.
const FIELD_WIDTH: f64 = 320.0;
/// Room for the longest label, Turkish "Kullanıcı adı:".
const LABEL_WIDTH: f64 = 110.0;

/// What the edit dialog gives back.
pub struct EditedLogin {
    pub username: String,
    pub password: Secret,
    pub all_containers: bool,
    pub subdomains: bool,
    pub auto_fill: bool,
}

/// Asks for a login's new user name, password and switches, starting from
/// `login` and its `password`. `problem` is said above the fields when an
/// earlier attempt was refused. `None` when cancelled.
pub fn edit(
    login: &LoginMetadata,
    password: &Secret,
    problem: Option<Text>,
    mtm: MainThreadMarker,
) -> Option<EditedLogin> {
    let username = dialog::text_field(&login.username, None, FIELD_WIDTH, mtm);
    let secret = dialog::secure_field(None, FIELD_WIDTH, mtm);
    secret
        .input
        .setStringValue(&NSString::from_str(password.expose()));
    let (everywhere_row, everywhere) = dialog::switch_row(
        text(Text::PasswordEditAllContainersSwitch),
        login.all_containers,
        mtm,
    );
    let host = login.origin.display_host();
    let (subdomains_row, subdomains) = dialog::switch_row(
        &text(Text::PasswordEditSubdomainsSwitch).replace("{host}", &host),
        login.subdomains,
        mtm,
    );
    // IP addresses and one-word hosts have no subdomains to cover.
    subdomains.setEnabled(subdomains_allowed(&login.origin));
    let (auto_fill_row, auto_fill) =
        dialog::switch_row(text(Text::PasswordEditAutoFillSwitch), login.auto_fill, mtm);
    let accessory = form_with_widths(
        &[
            (Text::PasswordEditUsername, username.surface),
            (Text::PasswordEditPassword, secret.surface),
            (Text::PasswordEditAllContainers, everywhere_row),
            (Text::PasswordEditSubdomains, subdomains_row),
            (Text::PasswordEditAutoFill, auto_fill_row),
        ],
        LABEL_WIDTH,
        FIELD_WIDTH,
        mtm,
    );
    let message = problem.map_or(text(Text::PasswordEditNote), text);
    let confirmed = Dialog::new(&text(Text::PasswordEditTitle).replace("{host}", &host))
        .icon(DialogIcon::Symbol("key.fill"))
        .message(message)
        .accessory(&accessory)
        .focus(&username.input)
        .confirm(text(Text::DialogSave))
        .cancel()
        .run_modal(mtm)
        .is_confirmed();
    // Held as a `Secret` at once, so it is wiped also when the dialog was
    // cancelled. The field keeps its text until AppKit frees it; nothing
    // more can be done about that copy (ADR 0048, "What it does not
    // protect against").
    let typed_password = Secret::new(secret.input.stringValue().to_string());
    secret.input.setStringValue(&NSString::new());
    if !confirmed {
        return None;
    }
    Some(EditedLogin {
        username: username.input.stringValue().to_string(),
        password: typed_password,
        all_containers: everywhere.state() == NSControlStateValueOn,
        subdomains: subdomains.state() == NSControlStateValueOn
            && subdomains_allowed(&login.origin),
        auto_fill: auto_fill.state() == NSControlStateValueOn,
    })
}

/// A user name as wong's menus, bars and dialogs show it: "no user name"
/// for a login saved without one, which some sites have.
pub fn shown_username(username: &str) -> String {
    if username.is_empty() {
        text(Text::PasswordNoUsername).to_string()
    } else {
        username.to_string()
    }
}

/// Asks before a login is deleted. `true` to delete.
pub fn confirm_delete(login: &LoginMetadata, mtm: MainThreadMarker) -> bool {
    Dialog::new(
        &text(Text::PasswordDeleteTitle)
            .replace("{username}", &shown_username(&login.username))
            .replace("{host}", &login.origin.display_host()),
    )
    .icon(DialogIcon::Danger("trash"))
    .message(text(Text::PasswordDeleteNote))
    .destructive(text(Text::PageDelete))
    .cancel()
    .run_modal(mtm)
    .is_confirmed()
}

/// A place logins can be imported to, with its name for the pop-up.
pub struct TargetChoice {
    pub target: ImportTarget,
    pub name: String,
}

/// What an export holds besides its logins: how many come with a
/// verification code, and how many of those codes are under 128 bits.
#[derive(Clone, Copy, Debug, Default)]
pub struct ImportedCodes {
    pub codes: usize,
    pub short: usize,
}

/// Says what an export holds and asks where to import it. `choices` are
/// the places, the first chosen at first. `None` when cancelled.
pub fn ask_import(
    importable: usize,
    skipped: &SkipCounts,
    codes: ImportedCodes,
    choices: &[TargetChoice],
    mtm: MainThreadMarker,
) -> Option<ImportTarget> {
    let picker = popup::fitting_popup(mtm);
    // Containers may share a name; each keeps its own item, so the
    // position read back is the place chosen.
    for choice in choices {
        popup::add_item(&picker, &choice.name);
    }
    picker.selectItemAtIndex(0);
    let picker_view = dialog::popup(&picker, FIELD_WIDTH, mtm);
    let accessory = form_with_widths(
        &[(Text::PasswordImportInto, picker_view)],
        LABEL_WIDTH,
        FIELD_WIDTH,
        mtm,
    );
    let mut message = text(Text::PasswordImportSummary).replace("{count}", &importable.to_string());
    let code_lines = counted_lines(&[
        (codes.codes, Text::PasswordImportCodes),
        (codes.short, Text::PasswordImportShortCodes),
    ]);
    for line in code_lines.into_iter().chain(skipped_lines(skipped)) {
        message.push('\n');
        message.push_str(&line);
    }
    message.push_str("\n\n");
    message.push_str(text(Text::PasswordImportUnlockNote));
    let confirmed = Dialog::new(text(Text::PasswordImportTitle))
        .icon(DialogIcon::Symbol("square.and.arrow.down"))
        .message(&message)
        .accessory(&accessory)
        .focus(&picker)
        .confirm(text(Text::ShareImport))
        .cancel()
        .run_modal(mtm)
        .is_confirmed();
    if !confirmed {
        return None;
    }
    chosen_target(&picker, choices)
}

/// The place an [`ask_import`] pop-up shows.
fn chosen_target(picker: &NSPopUpButton, choices: &[TargetChoice]) -> Option<ImportTarget> {
    usize::try_from(picker.indexOfSelectedItem())
        .ok()
        .and_then(|index| choices.get(index))
        .map(|choice| choice.target.clone())
}

/// One sentence per kind of entry an export held that is not imported.
fn skipped_lines(skipped: &SkipCounts) -> Vec<String> {
    counted_lines(&[
        (skipped.not_login, Text::PasswordImportSkippedNotLogin),
        (skipped.no_https_address, Text::PasswordImportSkippedNoHttps),
        (skipped.no_password, Text::PasswordImportSkippedNoPassword),
        (
            skipped.repeated_in_file,
            Text::PasswordImportSkippedRepeated,
        ),
        (skipped.bad_username, Text::PasswordImportSkippedBadUsername),
        (skipped.code_refused, Text::PasswordImportSkippedCode),
    ])
}

/// Each `(count, sentence)` whose count is not zero, as its sentence with
/// the count put in.
fn counted_lines(counts: &[(usize, Text)]) -> Vec<String> {
    counts
        .iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, sentence)| text(*sentence).replace("{count}", &count.to_string()))
        .collect()
}

/// What an import did, with the warning to delete the export. `true` when
/// the user chose to move the file to the Trash.
pub fn tell_imported(saved: usize, plan: &ImportPlan, failed: bool, mtm: MainThreadMarker) -> bool {
    let mut message = text(Text::PasswordImportDone).replace("{count}", &saved.to_string());
    for line in counted_lines(&[
        (plan.already_saved, Text::PasswordImportAlreadySaved),
        (plan.different_password, Text::PasswordImportDifferent),
        (plan.codes_left_out, Text::PasswordImportCodesLeftOut),
    ]) {
        message.push('\n');
        message.push_str(&line);
    }
    if failed {
        message.push('\n');
        message.push_str(text(Text::PasswordSaveFailedNote));
    }
    message.push_str("\n\n");
    message.push_str(text(Text::PasswordImportDeleteWarning));
    Dialog::new(text(Text::PasswordImportDoneTitle))
        .icon(DialogIcon::Warning("exclamationmark.triangle"))
        .message(&message)
        .button(text(Text::PasswordImportMoveToTrash), ButtonRole::Confirm)
        .button(text(Text::PasswordImportKeepFile), ButtonRole::Cancel)
        .run_modal(mtm)
        .is_confirmed()
}

/// Warns that an export is not encrypted before anything else happens;
/// `formula_like` adds that a user name would read as a spreadsheet
/// formula. `true` to go on (the save panel, then a fresh unlock).
pub fn confirm_export(formula_like: bool, mtm: MainThreadMarker) -> bool {
    let mut message = text(Text::PasswordExportWarning).to_string();
    if formula_like {
        message.push_str("\n\n");
        message.push_str(text(Text::PasswordExportFormulaWarning));
    }
    Dialog::new(text(Text::PasswordExportTitle))
        .icon(DialogIcon::Warning("exclamationmark.triangle"))
        .message(&message)
        .confirm(text(Text::PasswordExportConfirm))
        .cancel()
        .run_modal(mtm)
        .is_confirmed()
}

/// What an export wrote: `exported` logins to the file named `file`, and
/// `left_out` damaged or unreadable ones.
pub fn tell_exported(exported: usize, left_out: usize, file: &str, mtm: MainThreadMarker) {
    let mut message = text(Text::PasswordExportDone)
        .replace("{count}", &exported.to_string())
        .replace("{file}", file);
    if left_out > 0 {
        message.push('\n');
        message
            .push_str(&text(Text::PasswordExportLeftOut).replace("{count}", &left_out.to_string()));
    }
    Dialog::new(text(Text::PasswordExportDoneTitle))
        .icon(DialogIcon::Warning("exclamationmark.triangle"))
        .message(&message)
        .run_modal(mtm);
}

/// A plain sentence in a dialog with a warning icon.
pub fn tell(title: Text, message: &str, mtm: MainThreadMarker) {
    Dialog::titled(title)
        .icon(DialogIcon::Warning("exclamationmark.triangle"))
        .message(message)
        .run_modal(mtm);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_kinds_that_occurred_are_listed() {
        let lines = skipped_lines(&SkipCounts {
            not_login: 2,
            no_https_address: 0,
            no_password: 1,
            repeated_in_file: 0,
            bad_username: 0,
            code_refused: 0,
        });
        assert_eq!(lines.len(), 2);
        assert!(lines.iter().all(|line| !line.contains("{count}")));
    }
}
