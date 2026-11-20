//! The verification codes' dialogs (phase 3, ADR 0049, "Adding codes" and
//! "Imports"): where a new code comes from, what it is before it is saved,
//! deleting one, and how the codes of a Google Authenticator export map to
//! logins.
//!
//! Like the password dialogs they only ask; `ui::verification_codes` and
//! Settings > Passwords decide and store.

use objc2::rc::Retained;
use objc2_app_kit::{NSPopUpButton, NSStackView, NSUserInterfaceLayoutOrientation, NSView};
use objc2_foundation::{MainThreadMarker, NSString};

use crate::localization::{Text, text};
use crate::model::passwords::codes::mapping::{Choice, Proposal, SiteCheck, check_site};
use crate::model::passwords::codes::uri::CodeProblem;
use crate::model::passwords::codes::{CodeEntry, CodeKind, CodeParameters};
use crate::model::passwords::login::{LoginId, LoginMetadata};
use crate::model::passwords::origin::Origin;
use crate::model::passwords::secret::wipe_string;
use crate::ui::design::controls::{self, Weight};
use crate::ui::design::dialog_window::{Dialog, DialogIcon};
use crate::ui::design::{dialog, palette, popup, space, type_size};
use crate::ui::dialogs::library_dialogs::form_with_widths;
use crate::ui::dialogs::password_dialogs::shown_username;

/// How wide the fields are.
const FIELD_WIDTH: f64 = 320.0;
/// Room for the longest label.
const LABEL_WIDTH: f64 = 90.0;

/// Where a code is read from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeSource {
    /// The key or link typed (or pasted) into the dialog.
    Typed,
    /// A picture file with the QR code.
    ImageFile,
    /// A picture on the pasteboard.
    Clipboard,
    /// The tab on screen.
    CurrentTab,
}

impl CodeSource {
    /// The source's name in the pop-up; the typed source is named
    /// `typed`, which differs between adding a code and importing.
    fn name(self, typed: Text) -> &'static str {
        match self {
            CodeSource::Typed => text(typed),
            CodeSource::ImageFile => text(Text::CodeSourceFile),
            CodeSource::Clipboard => text(Text::CodeSourceClipboard),
            CodeSource::CurrentTab => text(Text::CodeSourceTab),
        }
    }
}

/// Asks where `login`'s new code comes from: the typed key or link, a
/// picture file, the clipboard, or (when `tab_available`) the current tab.
/// Returns the source and the text typed, or `None` when cancelled.
pub fn ask_source(
    login: &LoginMetadata,
    tab_available: bool,
    mtm: MainThreadMarker,
) -> Option<(CodeSource, String)> {
    let mut sources = vec![
        CodeSource::Typed,
        CodeSource::ImageFile,
        CodeSource::Clipboard,
    ];
    if tab_available {
        sources.push(CodeSource::CurrentTab);
    }
    let title = text(Text::CodeAddTitle)
        .replace("{username}", &shown_username(&login.username))
        .replace("{host}", &login.origin.display_host());
    let (picker, typed) = source_form(&sources, Text::CodeSourceTyped, Text::CodeAddSecret, mtm);
    let confirmed = Dialog::new(&title)
        .icon(DialogIcon::Symbol("timer"))
        .message(text(Text::CodeAddMessage))
        .accessory(&picker.0)
        .focus(&typed.input)
        .confirm(text(Text::CodeAddContinue))
        .cancel()
        .run_modal(mtm)
        .is_confirmed();
    typed_answer(confirmed, &picker.1, &sources, &typed.input)
}

/// The source chosen and the text typed, once the dialog closed. The text
/// may be a secret key, so it is wiped when it is not handed on: the
/// dialog was cancelled, or another source than the typed one was chosen
/// (security review L8). The field keeps its text until AppKit frees it;
/// it is cleared, which is what can be done.
fn typed_answer(
    confirmed: bool,
    picker: &NSPopUpButton,
    sources: &[CodeSource],
    field: &objc2_app_kit::NSTextField,
) -> Option<(CodeSource, String)> {
    let mut answer = field.stringValue().to_string();
    field.setStringValue(&NSString::new());
    let source = chosen_source(picker, sources);
    if !confirmed || source != CodeSource::Typed {
        wipe_string(&mut answer);
    }
    confirmed.then_some((source, answer))
}

/// Asks where a Google Authenticator export comes from: its pasted link,
/// a picture file, or the clipboard. `None` when cancelled.
pub fn ask_import_source(mtm: MainThreadMarker) -> Option<(CodeSource, String)> {
    let sources = [
        CodeSource::Typed,
        CodeSource::ImageFile,
        CodeSource::Clipboard,
    ];
    let (picker, typed) = source_form(&sources, Text::CodeSourcePasted, Text::CodeImportLink, mtm);
    let confirmed = Dialog::new(text(Text::CodeImportTitle))
        .icon(DialogIcon::Symbol("square.and.arrow.down"))
        .message(text(Text::CodeImportMessage))
        .accessory(&picker.0)
        .focus(&picker.1)
        .confirm(text(Text::ShareImport))
        .cancel()
        .run_modal(mtm)
        .is_confirmed();
    typed_answer(confirmed, &picker.1, &sources, &typed.input)
}

/// The form of a source pop-up and a text field: the form view with the
/// pop-up, and the field.
fn source_form(
    sources: &[CodeSource],
    typed_name: Text,
    field_label: Text,
    mtm: MainThreadMarker,
) -> (
    (Retained<NSView>, Retained<NSPopUpButton>),
    dialog::DialogField<objc2_app_kit::NSTextField>,
) {
    let picker = popup::fitting_popup(mtm);
    for source in sources {
        picker.addItemWithTitle(&NSString::from_str(source.name(typed_name)));
    }
    picker.selectItemAtIndex(0);
    let typed = dialog::text_field("", None, FIELD_WIDTH, mtm);
    let form = form_with_widths(
        &[
            (
                Text::CodeAddSource,
                dialog::popup(&picker, FIELD_WIDTH, mtm),
            ),
            (field_label, typed.surface.clone()),
        ],
        LABEL_WIDTH,
        FIELD_WIDTH,
        mtm,
    );
    ((form, picker), typed)
}

/// The source a [`source_form`] pop-up shows; the typed one if none.
fn chosen_source(picker: &NSPopUpButton, sources: &[CodeSource]) -> CodeSource {
    usize::try_from(picker.indexOfSelectedItem())
        .ok()
        .and_then(|index| sources.get(index).copied())
        .unwrap_or(CodeSource::Typed)
}

/// A code's issuer or account as the dialogs and Settings show it:
/// "unknown" when the code did not name one.
pub fn name_or_unknown(name: &str) -> &str {
    if name.is_empty() {
        text(Text::CodeUnknownName)
    } else {
        name
    }
}

/// "6 digits every 30 s · SHA-1", or Steam's line.
pub fn summary(parameters: &CodeParameters) -> String {
    match parameters.kind() {
        CodeKind::Steam => text(Text::SettingsCodeSteam).to_string(),
        CodeKind::Totp => text(Text::SettingsCodeSummary)
            .replace("{digits}", &parameters.digits().to_string())
            .replace("{period}", &parameters.period().to_string())
            .replace("{algorithm}", parameters.algorithm().display_name()),
    }
}

/// Shows what `entry` is (issuer, account, how it is computed, for which
/// login) and asks before it is saved; says when it replaces `login`'s
/// code and when its secret is under 128 bits. `true` to save.
pub fn confirm_code(
    login: &LoginMetadata,
    entry: &CodeEntry,
    replacing: bool,
    tab: Option<&TabSource>,
    mtm: MainThreadMarker,
) -> bool {
    let mut message = text(Text::CodeConfirmDetail)
        .replace("{issuer}", name_or_unknown(&entry.issuer))
        .replace("{account}", name_or_unknown(&entry.account))
        .replace("{summary}", &summary(&entry.parameters))
        .replace("{username}", &shown_username(&login.username))
        .replace("{host}", &login.origin.display_host());
    let check = check_site(login, &entry.issuer, tab.map(|tab| tab.origin.as_ref()));
    let warnings = site_lines(login, entry, tab, check);
    for line in &warnings {
        message.push_str("\n\n");
        message.push_str(line);
    }
    if entry.key.is_short() {
        message.push_str("\n\n");
        message.push_str(
            &text(Text::CodeConfirmShort).replace("{bits}", &entry.key.bits().to_string()),
        );
    }
    if replacing {
        message.push_str("\n\n");
        message.push_str(text(Text::CodeConfirmReplace));
    }
    message.push_str("\n\n");
    message.push_str(text(Text::CodeConfirmUnlockNote));
    let warned = check.tab_elsewhere || check.issuer_elsewhere;
    Dialog::new(text(Text::CodeConfirmTitle))
        .icon(if warned {
            DialogIcon::Warning("exclamationmark.triangle")
        } else {
            DialogIcon::Symbol("timer")
        })
        .message(&message)
        .confirm(text(Text::DialogSave))
        .cancel()
        .run_modal(mtm)
        .is_confirmed()
}

/// The tab a code's QR code was read from: its origin when it had one, and
/// the host as people read it.
pub struct TabSource {
    pub origin: Option<Origin>,
    pub host: String,
}

/// The confirmation's lines about where the code came from (security
/// review L2): the tab's host and that its picture includes embedded
/// frames, and the warnings `check` found.
fn site_lines(
    login: &LoginMetadata,
    entry: &CodeEntry,
    tab: Option<&TabSource>,
    check: SiteCheck,
) -> Vec<String> {
    let login_host = login.origin.display_host();
    let mut lines = Vec::new();
    if let Some(tab) = tab {
        lines.push(text(Text::CodeConfirmFromTab).replace("{host}", &tab.host));
        if check.tab_elsewhere {
            lines.push(
                text(Text::CodeConfirmTabElsewhere)
                    .replace("{host}", &tab.host)
                    .replace("{login_host}", &login_host),
            );
        }
    }
    if check.issuer_elsewhere {
        lines.push(
            text(Text::CodeConfirmIssuerElsewhere)
                .replace("{issuer}", &entry.issuer)
                .replace("{login_host}", &login_host),
        );
    }
    lines
}

/// Asks before `login`'s code is deleted. `true` to delete.
pub fn confirm_delete_code(login: &LoginMetadata, mtm: MainThreadMarker) -> bool {
    Dialog::new(
        &text(Text::CodeDeleteTitle)
            .replace("{username}", &shown_username(&login.username))
            .replace("{host}", &login.origin.display_host()),
    )
    .icon(DialogIcon::Danger("trash"))
    .message(text(Text::CodeDeleteNote))
    .destructive(text(Text::PageDelete))
    .cancel()
    .run_modal(mtm)
    .is_confirmed()
}

/// One login as a pop-up shows it: `host · user name`.
fn login_line(login: &LoginMetadata) -> String {
    format!(
        "{} · {}",
        login.origin.display_host(),
        shown_username(&login.username)
    )
}

/// The sentence for a code text that could not be used.
pub fn problem_sentence(problem: CodeProblem) -> &'static str {
    match problem {
        CodeProblem::Hotp => text(Text::CodeReasonHotp),
        CodeProblem::Migration => text(Text::CodeReasonMigration),
        CodeProblem::UnsupportedAlgorithm
        | CodeProblem::UnsupportedDigits
        | CodeProblem::UnsupportedPeriod => text(Text::CodeReasonUnsupported),
        CodeProblem::ShortSecret => text(Text::CodeReasonShort),
        CodeProblem::BadSecret | CodeProblem::MissingSecret | CodeProblem::LongSecret => {
            text(Text::CodeReasonBadSecret)
        }
        CodeProblem::Empty
        | CodeProblem::TooLong
        | CodeProblem::UnknownForm
        | CodeProblem::Malformed
        | CodeProblem::RepeatedParameter
        | CodeProblem::BadName => text(Text::CodeReasonForm),
    }
}

/// One code of an export in the mapping dialog.
pub struct MappingLine<'a> {
    pub entry: &'a CodeEntry,
    pub proposal: &'a Proposal,
    pub choice: Choice,
}

/// Shows every code of an export with a pop-up of the logins it can be
/// attached to ("Skip" first, then `logins`), each starting at its
/// proposal: the proposed login for a match, Skip for everything else,
/// with "choose" beside an ambiguous one and a note beside one whose login
/// has a code. `heading` goes above the lines (which QR code this is, and
/// what was skipped). Returns the choices, or `None` when cancelled.
pub fn ask_mapping(
    lines: &[MappingLine<'_>],
    logins: &[LoginMetadata],
    heading: &str,
    mtm: MainThreadMarker,
) -> Option<Vec<Choice>> {
    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
    stack.setSpacing(space::SMALL);
    let mut pickers = Vec::new();
    for line in lines {
        let label = controls::label(&mapping_label(line), type_size::BODY, Weight::Medium, mtm);
        label.setTextColor(Some(&palette::TEXT_PRIMARY.color()));
        stack.addArrangedSubview(&label);
        let picker = popup::fitting_popup(mtm);
        picker.addItemWithTitle(&NSString::from_str(text(Text::CodeImportSkip)));
        // Two logins can read the same (one site and user name in two
        // containers); each keeps its own item, so a position is a login.
        for login in logins {
            popup::add_item(&picker, &login_line(login));
        }
        let selected = line
            .choice
            .as_ref()
            .and_then(|id| logins.iter().position(|login| login.id == *id))
            .map_or(0, |position| position + 1);
        picker.selectItemAtIndex(isize::try_from(selected).unwrap_or(0));
        stack.addArrangedSubview(&dialog::popup(&picker, FIELD_WIDTH + LABEL_WIDTH, mtm));
        pickers.push(picker);
    }
    let mut message = text(Text::CodeImportMapMessage).to_string();
    if !heading.is_empty() {
        message = format!("{heading}\n\n{message}");
    }
    let confirmed = Dialog::new(text(Text::CodeImportMapTitle))
        .icon(DialogIcon::Symbol("timer"))
        .message(&message)
        .accessory(&stack)
        .confirm(text(Text::ShareImport))
        .cancel()
        .run_modal(mtm)
        .is_confirmed();
    if !confirmed {
        return None;
    }
    Some(
        pickers
            .iter()
            .map(|picker| chosen_login(picker, logins))
            .collect(),
    )
}

/// The login a mapping pop-up shows, `None` for Skip.
fn chosen_login(picker: &NSPopUpButton, logins: &[LoginMetadata]) -> Option<LoginId> {
    let index = usize::try_from(picker.indexOfSelectedItem()).ok()?;
    index
        .checked_sub(1)
        .and_then(|position| logins.get(position))
        .map(|login| login.id.clone())
}

/// "Issuer · account", with what the proposal needs from the user.
fn mapping_label(line: &MappingLine<'_>) -> String {
    let mut label = format!(
        "{} · {}",
        name_or_unknown(&line.entry.issuer),
        name_or_unknown(&line.entry.account)
    );
    match line.proposal {
        Proposal::Ambiguous(_) => {
            label.push_str(" — ");
            label.push_str(text(Text::CodeImportChoose));
        }
        Proposal::HasCode(_) => {
            label.push_str(" — ");
            label.push_str(text(Text::CodeImportHasCode));
        }
        Proposal::Match(_) | Proposal::Unmatched => {}
    }
    // A key under 128 bits is said here too, as the typed and Bitwarden
    // paths say it (security review L5).
    if line.entry.key.is_short() {
        label.push_str(" — ");
        label.push_str(
            &text(Text::CodeImportShortKey).replace("{bits}", &line.entry.key.bits().to_string()),
        );
    }
    label
}

/// What an import of codes did.
pub fn tell_imported(saved: usize, left_out: usize, failed: bool, mtm: MainThreadMarker) {
    let mut message = text(Text::CodeImportDone).replace("{count}", &saved.to_string());
    if left_out > 0 {
        message.push('\n');
        message.push_str(&text(Text::CodeImportLeftOut).replace("{count}", &left_out.to_string()));
    }
    if failed {
        message.push('\n');
        message.push_str(text(Text::PasswordSaveFailedNote));
    }
    Dialog::new(text(Text::CodeImportDoneTitle))
        .icon(DialogIcon::Symbol("checkmark.circle"))
        .message(&message)
        .run_modal(mtm);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::passwords::codes::{Algorithm, CodeKey};

    #[test]
    fn every_problem_has_a_sentence() {
        for problem in [
            CodeProblem::Empty,
            CodeProblem::TooLong,
            CodeProblem::Hotp,
            CodeProblem::Migration,
            CodeProblem::UnknownForm,
            CodeProblem::Malformed,
            CodeProblem::RepeatedParameter,
            CodeProblem::MissingSecret,
            CodeProblem::BadSecret,
            CodeProblem::ShortSecret,
            CodeProblem::LongSecret,
            CodeProblem::UnsupportedAlgorithm,
            CodeProblem::UnsupportedDigits,
            CodeProblem::UnsupportedPeriod,
            CodeProblem::BadName,
        ] {
            assert!(!problem_sentence(problem).is_empty(), "{problem:?}");
        }
    }

    #[test]
    fn the_summary_says_how_a_code_is_made() {
        let totp = CodeParameters::totp(Algorithm::Sha256, 8, 60).unwrap();
        let line = summary(&totp);
        assert!(
            line.contains('8') && line.contains("60") && line.contains("SHA-256"),
            "{line}"
        );
        assert!(summary(&CodeParameters::STEAM).contains("Steam"));
    }

    #[test]
    fn a_tab_of_another_site_is_said() {
        let login = LoginMetadata::new(
            LoginId::from_random_bytes([2; 16]),
            Origin::parse("https://github.com").unwrap(),
            "alice",
            "",
            1,
        );
        let entry = CodeEntry {
            issuer: "Evil".to_string(),
            account: "alice".to_string(),
            parameters: CodeParameters::STEAM,
            key: CodeKey::new(vec![1; 20]).unwrap(),
        };
        let tab = TabSource {
            origin: Origin::parse("https://evil.example"),
            host: "evil.example".to_string(),
        };
        let check = check_site(&login, &entry.issuer, Some(tab.origin.as_ref()));
        let lines = site_lines(&login, &entry, Some(&tab), check);
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(lines.iter().all(|line| !line.contains('{')), "{lines:?}");
        assert!(lines[1].contains("evil.example") && lines[1].contains("github.com"));
    }

    #[test]
    fn a_short_key_is_marked_in_the_mapping() {
        let entry = CodeEntry {
            issuer: "Example".to_string(),
            account: "alice".to_string(),
            parameters: CodeParameters::STEAM,
            key: CodeKey::new(vec![1; 10]).unwrap(),
        };
        let label = mapping_label(&MappingLine {
            entry: &entry,
            proposal: &Proposal::Unmatched,
            choice: None,
        });
        assert!(
            label.ends_with(&text(Text::CodeImportShortKey).replace("{bits}", "80")),
            "{label}"
        );
    }

    #[test]
    fn mapping_labels_say_what_is_needed() {
        let entry = CodeEntry {
            issuer: "GitHub".to_string(),
            account: String::new(),
            parameters: CodeParameters::STEAM,
            key: CodeKey::new(vec![1; 20]).unwrap(),
        };
        let id = LoginId::from_random_bytes([1; 16]);
        let ambiguous = Proposal::Ambiguous(vec![id.clone()]);
        let label = mapping_label(&MappingLine {
            entry: &entry,
            proposal: &ambiguous,
            choice: None,
        });
        assert!(label.starts_with("GitHub · "));
        assert!(label.ends_with(text(Text::CodeImportChoose)));
        let matched = Proposal::Match(id);
        assert_eq!(
            mapping_label(&MappingLine {
                entry: &entry,
                proposal: &matched,
                choice: None,
            }),
            format!("GitHub · {}", text(Text::CodeUnknownName))
        );
    }
}
