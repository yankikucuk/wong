//! Settings > Passwords (project decision 80, phases 1 and 2; ADR 0048,
//! "Settings > Passwords" and "Phase 2").
//!
//! Six sections (ADR 0040):
//!
//! - **Saved Passwords**, with Import Passwords… and Export Passwords…
//!   in its header: a search field, then one row per login (site, user
//!   name, container, and tags: auto-fill, weak, reused, code; Show/Hide,
//!   Copy, Edit…, Delete…, and Add Code… for a login without a code). A
//!   login with a verification code has a second row under it: the code's
//!   issuer, account and kind, with Copy Code, Replace… and Delete Code…
//!   (phase 3, ADR 0049). Show, Copy and Edit ask the lock gate first;
//!   Copy Code asks the code lock (by default a fresh Touch ID). A shown
//!   password stays in its row for [`REVEAL_SECONDS`], until Hide, another
//!   pane, or the manager locks; a copied one is cleared from the
//!   pasteboard after a minute. Export asks for a fresh unlock, every
//!   time, after a warning that the file is not encrypted.
//! - **Security**: Check Passwords (after an unlock), then the counts of
//!   weak and reused passwords and a switch that shows only those.
//! - **Password Generator**: length, readable groups, symbols, and an
//!   example with its strength.
//! - **Lock**: how long the manager stays unlocked.
//! - **Verification codes**: the code lock ("Ask every time" or "Same as
//!   passwords"), the copy after a password fill, Import Codes… (Google
//!   Authenticator), and the passkey notice (decision 82, 1C).
//! - **Never Saved**: the sites answered "Never", per container, each
//!   with Remove.
//!
//! The rules are in `model::passwords`; the store and the lock in
//! `services::passwords`. This file shows, asks and calls them.

use std::collections::HashMap;

use super::form::{empty_row, note_row};
use super::*;
use crate::model::passwords::codes::access::{CodeLock, CodeRead};
use crate::model::passwords::codes::record::CodeMetadata;
use crate::model::passwords::generator::{GeneratorSettings, SiteRules};
use crate::model::passwords::import::{self, ImportError, ImportTarget, ParsedImport};
use crate::model::passwords::lock::LockTimeout;
use crate::model::passwords::login::{LoginId, LoginMetadata};
use crate::model::passwords::never_list::NeverEntry;
use crate::model::passwords::secret::Secret;
use crate::model::passwords::strength::SecurityReport;
use crate::services::passwords::{self, clipboard, export_file};
use crate::ui::design::fields;
use crate::ui::dialogs::password_dialogs::{self, TargetChoice};

/// How long a shown password stays in its row.
pub const REVEAL_SECONDS: f64 = 30.0;

/// The largest export file read; a person's logins are far smaller.
const IMPORT_SIZE_LIMIT: u64 = 20 * 1024 * 1024;

/// The longest user name the edit dialog accepts.
const USERNAME_LIMIT: usize = 512;

/// The lengths the generator's pop-up offers: every fourth from the
/// shortest to the longest (decision 80, 7A: 12 to 64).
fn generator_lengths() -> Vec<usize> {
    (GeneratorSettings::MINIMUM_LENGTH..=GeneratorSettings::MAXIMUM_LENGTH)
        .step_by(4)
        .collect()
}

/// The name an export file is offered under.
const EXPORT_FILE_NAME: &str = "wong-passwords.csv";

/// A password shown in its row, and which reveal it is (a timer started
/// for an older one must not hide a newer one).
pub struct Revealed {
    pub id: LoginId,
    pub password: Secret,
    pub generation: u64,
}

impl SettingsWindowController {
    /// The whole pane.
    pub(super) fn passwords_pane(&self, content: &mut PaneContent, mtm: MainThreadMarker) {
        let listing = passwords::with(|manager| manager.listing());
        let report = passwords::with(|manager| manager.security_report());
        let (import_fill, _) = self.row_button(
            text(Text::SettingsPasswordsImport),
            sel!(importPasswords:),
            mtm,
        );
        let (export_fill, _) = self.row_button(
            text(Text::SettingsPasswordsExport),
            sel!(exportPasswords:),
            mtm,
        );
        content.section_with(
            text(Text::SettingsPasswordsTitle),
            vec![import_fill, export_fill],
        );
        let mut rows = vec![self.password_search_row(mtm)];
        match &listing {
            Ok(listing) => {
                rows.extend(self.login_rows(&listing.logins, report.as_ref(), mtm));
                if listing.unreadable > 0 {
                    rows.push(grouped::text_row(
                        &text(Text::SettingsPasswordsUnreadable)
                            .replace("{count}", &listing.unreadable.to_string()),
                        CONTENT_WIDTH,
                        mtm,
                    ));
                }
            }
            Err(_) => rows.push(empty_row(Text::SettingsPasswordsKeychainError, mtm)),
        }
        rows.push(note_row(Text::SettingsPasswordsNote, mtm));
        content.card(rows);

        content.section(text(Text::SettingsPasswordsSecurityTitle));
        content.card(self.security_rows(report.as_ref(), mtm));

        content.section(text(Text::SettingsPasswordsGeneratorTitle));
        content.card(self.generator_rows(mtm));

        content.section(text(Text::SettingsPasswordsLockTitle));
        content.card(vec![
            self.lock_timeout_row(mtm),
            self.lock_now_row(mtm),
            note_row(Text::SettingsPasswordsLockNote, mtm),
        ]);

        content.section(text(Text::SettingsCodesTitle));
        content.card(self.code_settings_rows(mtm));

        content.section(text(Text::SettingsPasswordsNeverTitle));
        content.card(self.never_rows(mtm));
    }

    /// The verification codes' card: the code lock, the copy after a
    /// password fill, Import Codes…, what to know, and the passkey notice.
    fn code_settings_rows(&self, mtm: MainThreadMarker) -> Vec<Retained<NSView>> {
        let (lock, copies, unreadable) = passwords::with(|manager| {
            (
                manager.code_lock(),
                manager.copies_code_after_fill(),
                manager
                    .code_listing()
                    .map(|listing| listing.unreadable)
                    .unwrap_or_default(),
            )
        });
        let titles: Vec<&str> = CodeLock::CHOICES
            .iter()
            .map(|choice| text(code_lock_name(*choice)))
            .collect();
        let selected = CodeLock::CHOICES
            .iter()
            .position(|choice| *choice == lock)
            .unwrap_or(0);
        let popup = self.popup(&titles, selected, sel!(codeLockChanged:), mtm);
        let (import_fill, _) =
            self.row_button(text(Text::SettingsCodesImport), sel!(importCodes:), mtm);
        let mut rows = vec![
            self.popup_row(
                Text::SettingsCodeLock,
                Some(Text::SettingsCodeLockSubtitle),
                popup,
                mtm,
            ),
            self.switch_row(
                text(Text::SettingsCodeCopyAfterFill),
                Some(Text::SettingsCodeCopyAfterFillSubtitle),
                copies,
                sel!(codeCopyAfterFillToggled:),
                mtm,
            ),
            Row::new(text(Text::CodeImportTitle))
                .with_trailing(import_fill)
                .build(CONTENT_WIDTH, mtm),
        ];
        if unreadable > 0 {
            rows.push(grouped::text_row(
                &text(Text::SettingsCodesUnreadable).replace("{count}", &unreadable.to_string()),
                CONTENT_WIDTH,
                mtm,
            ));
        }
        let orphans = passwords::with(|manager| manager.orphan_codes()).len();
        if orphans > 0 {
            let (remove, _) =
                self.destructive_button(text(Text::SettingsRemove), sel!(removeOrphanCodes:), mtm);
            rows.push(
                Row::new(
                    &text(Text::SettingsCodesOrphans).replace("{count}", &orphans.to_string()),
                )
                .with_subtitle(text(Text::SettingsCodesOrphansSubtitle))
                .with_trailing(remove)
                .build(CONTENT_WIDTH, mtm),
            );
        }
        rows.push(note_row(Text::SettingsCodesNote, mtm));
        rows.push(note_row(Text::SettingsPasskeysNote, mtm));
        rows
    }

    /// The search field over the list.
    fn password_search_row(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let search = fields::search_field(&palette::ACCENT.color(), mtm);
        search.setPlaceholderString(Some(&NSString::from_str(text(
            Text::SettingsPasswordsSearch,
        ))));
        search.setStringValue(&NSString::from_str(&self.ivars().password_query.borrow()));
        unsafe {
            search.setTarget(Some(self));
            search.setAction(Some(sel!(passwordSearchChanged:)));
        }
        search.setSendsSearchStringImmediately(true);
        let surface = fields::surface(&search, fields::HEIGHT, mtm);
        search.setTextColor(Some(&palette::TEXT_PRIMARY.color()));
        if let Some(well) = surface.downcast_ref::<objc2_app_kit::NSBox>() {
            well.setFillColor(&palette::RECORDER.color());
        }
        surface
            .widthAnchor()
            .constraintEqualToConstant(CONTENT_WIDTH - 2.0 * space::CARD_INSET)
            .setActive(true);
        *self.ivars().password_search.borrow_mut() = Some(search);
        grouped::content_row(&surface, CONTENT_WIDTH, space::SMALL + 1.0, mtm)
    }

    /// One row per login the search (and the Security filter) lets
    /// through, sorted by site and user name; the tags of their buttons
    /// index `password_rows`.
    fn login_rows(
        &self,
        logins: &[LoginMetadata],
        report: Option<&SecurityReport>,
        mtm: MainThreadMarker,
    ) -> Vec<Retained<NSView>> {
        let query = self.ivars().password_query.borrow().trim().to_lowercase();
        let flagged_only = self.ivars().password_flagged_only.get();
        // Each login's host is made once, not once per comparison: the
        // list is rebuilt on every keystroke in the search field.
        let mut shown: Vec<(String, &LoginMetadata)> = logins
            .iter()
            .map(|login| (login.origin.display_host(), login))
            .filter(|(host, login)| {
                query.is_empty()
                    || host.contains(&query)
                    || login.username.to_lowercase().contains(&query)
            })
            .filter(|(_, login)| {
                !flagged_only || report.is_none_or(|report| report.flags(&login.id))
            })
            .collect();
        shown.sort_by(|(left_host, left), (right_host, right)| {
            left_host
                .cmp(right_host)
                .then_with(|| left.username.cmp(&right.username))
        });
        let shown: Vec<&LoginMetadata> = shown.into_iter().map(|(_, login)| login).collect();
        *self.ivars().password_rows.borrow_mut() =
            shown.iter().map(|login| login.id.clone()).collect();
        if logins.is_empty() {
            return vec![empty_row(Text::SettingsPasswordsEmpty, mtm)];
        }
        if shown.is_empty() {
            return vec![empty_row(Text::SettingsPasswordsNoMatch, mtm)];
        }
        let codes: HashMap<LoginId, CodeMetadata> =
            passwords::with(|manager| manager.code_listing())
                .map(|listing| {
                    listing
                        .codes
                        .into_iter()
                        .map(|code| (code.login.clone(), code))
                        .collect()
                })
                .unwrap_or_default();
        let mut rows = Vec::new();
        for (position, login) in shown.iter().enumerate() {
            let code = codes.get(&login.id);
            rows.push(self.login_row(login, position, report, code.is_some(), mtm));
            if let Some(code) = code {
                rows.push(self.code_row(login, code, position, mtm));
            }
        }
        rows
    }

    /// The row of a login's verification code, under the login's: the
    /// issuer and account, how the code is made, and its buttons.
    fn code_row(
        &self,
        login: &LoginMetadata,
        code: &CodeMetadata,
        position: usize,
        mtm: MainThreadMarker,
    ) -> Retained<NSView> {
        let none = text(Text::CodeUnknownName);
        let issuer = if code.issuer.is_empty() {
            none
        } else {
            &code.issuer
        };
        let account = if code.account.is_empty() {
            none
        } else {
            &code.account
        };
        let mut subtitle = format!(
            "{issuer} · {account} · {}",
            crate::ui::dialogs::code_dialogs::summary(&code.parameters)
        );
        if passwords::with(|manager| manager.is_code_damaged(&login.id)) {
            subtitle = format!("{subtitle} · {}", text(Text::SettingsCodeDamaged));
        }
        let host = login.origin.display_host();
        let tag = isize::try_from(position).unwrap_or(isize::MAX);
        let mut row = Row::new(text(Text::SettingsCodeRowTitle)).with_subtitle(&subtitle);
        for (title, action) in [
            (Text::SettingsCodeCopy, sel!(copyVerificationCode:)),
            (Text::SettingsCodeReplace, sel!(addVerificationCode:)),
        ] {
            let (fill, button) = self.row_button(text(title), action, mtm);
            button.setTag(tag);
            name_row_button(&button, title, &host);
            row = row.with_trailing(fill);
        }
        let (delete, button) = self.destructive_button(
            text(Text::SettingsCodeDelete),
            sel!(deleteVerificationCode:),
            mtm,
        );
        button.setTag(tag);
        name_row_button(&button, Text::SettingsCodeDelete, &host);
        row.with_trailing(delete).build(CONTENT_WIDTH, mtm)
    }

    /// One login: the site, under it the user name and where it applies
    /// (and the password while shown), then its buttons.
    fn login_row(
        &self,
        login: &LoginMetadata,
        position: usize,
        report: Option<&SecurityReport>,
        has_code: bool,
        mtm: MainThreadMarker,
    ) -> Retained<NSView> {
        // Borrowed in place: no second, unwiped copy of the password.
        let revealed = self.ivars().revealed.borrow();
        let shown_password = revealed
            .as_ref()
            .filter(|revealed| revealed.id == login.id)
            .map(|revealed| revealed.password.expose());
        let host = login.origin.display_host();
        let mut subtitle = login_subtitle(login);
        if passwords::with(|manager| manager.is_damaged(&login.id)) {
            subtitle = format!("{subtitle} · {}", text(Text::SettingsPasswordDamaged));
        }
        for tag in security_tags(login, report) {
            subtitle = format!("{subtitle} · {}", text(tag));
        }
        if has_code {
            subtitle = format!("{subtitle} · {}", text(Text::SettingsCodeTag));
        }
        let mut row = Row::new(&host)
            .with_title_weight(Weight::Medium)
            .with_subtitle(&subtitle);
        if let Some(password) = &shown_password {
            let label = controls::label(password, type_size::BODY, Weight::Regular, mtm);
            label.setFont(Some(&controls::monospaced_font(
                type_size::BODY,
                Weight::Regular,
            )));
            label.setSelectable(true);
            row = row.with_detail_view(Retained::into_super(Retained::into_super(label)));
        }
        let reveal_title = if shown_password.is_some() {
            Text::SettingsPasswordHide
        } else {
            Text::SettingsPasswordShow
        };
        let tag = isize::try_from(position).unwrap_or(isize::MAX);
        for (title, action) in [
            (reveal_title, sel!(revealSavedPassword:)),
            (Text::MenuCopy, sel!(copySavedPassword:)),
            (Text::SettingsEditContainer, sel!(editSavedPassword:)),
        ] {
            let (fill, button) = self.row_button(text(title), action, mtm);
            button.setTag(tag);
            name_row_button(&button, title, &host);
            row = row.with_trailing(fill);
        }
        if !has_code {
            let (add, button) =
                self.row_button(text(Text::SettingsCodeAdd), sel!(addVerificationCode:), mtm);
            button.setTag(tag);
            name_row_button(&button, Text::SettingsCodeAdd, &host);
            row = row.with_trailing(add);
        }
        let (delete, button) = self.destructive_button(
            text(Text::SettingsPasswordDelete),
            sel!(deleteSavedPassword:),
            mtm,
        );
        button.setTag(tag);
        name_row_button(&button, Text::SettingsPasswordDelete, &host);
        row.with_trailing(delete).build(CONTENT_WIDTH, mtm)
    }

    /// Add Code… (or Replace…) for the login of the row with `tag`: the
    /// source, the code read from it, the confirmation, the lock gate
    /// (`ui::verification_codes`). "The current tab" is the tab on screen
    /// in the front standard window, never a private one.
    pub(super) fn add_code_for_row(&self, tag: isize) {
        let Some(login) = self.login_for_tag(tag) else {
            return;
        };
        let tab = crate::ui::browser_window::BrowserWindowController::front_standard_tab();
        crate::ui::verification_codes::add_code(login, tab, self.mtm());
    }

    /// Copy Code for the login of the row with `tag`: the code lock asks
    /// (by default a fresh Touch ID), then the code goes to the pasteboard,
    /// concealed and for this Mac only, for a minute.
    pub(super) fn copy_code_for_row(&self, tag: isize) {
        let Some(login) = self.login_for_tag(tag) else {
            return;
        };
        passwords::with(|manager| {
            manager.with_code(
                &login,
                CodeRead::Copy,
                text(Text::PasswordReasonCodeCopy),
                |code| {
                    if let Some(code) = code {
                        clipboard::copy_concealed(&code.code);
                        crate::services::crash_journal::note("verification code copied");
                    }
                },
            );
        });
    }

    /// Delete Code… for the login of the row with `tag`, after asking and
    /// the lock gate. The login stays.
    pub(super) fn delete_code_for_row(&self, tag: isize) {
        let Some(login) = self.login_for_tag(tag) else {
            return;
        };
        let mtm = self.mtm();
        if !crate::ui::dialogs::code_dialogs::confirm_delete_code(&login, mtm) {
            return;
        }
        passwords::with(|manager| {
            manager.delete_code(
                &login.id,
                text(Text::PasswordReasonCodeDelete),
                move |result| {
                    if result.is_err() {
                        password_dialogs::tell(
                            Text::PasswordDeleteFailed,
                            text(Text::PasswordSaveFailedNote),
                            mtm,
                        );
                    }
                },
            );
        });
    }

    /// The code lock pop-up chose the item at `index`. Weakening it asks
    /// for a fresh unlock; refused, the pop-up goes back.
    pub(super) fn change_code_lock(&self, index: isize) {
        let Some(choice) = usize::try_from(index)
            .ok()
            .and_then(|index| CodeLock::CHOICES.get(index).copied())
        else {
            return;
        };
        let controller = self.retain();
        passwords::with(|manager| {
            manager.set_code_lock(choice, text(Text::PasswordReasonCodeLock), move |_| {
                controller.rebuild();
            });
        });
    }

    /// The "Copy the code after filling a password" switch.
    /// Turning it on asks for a fresh unlock (security review L6); refused,
    /// the switch goes back.
    pub(super) fn change_code_copy_after_fill(&self, on: bool) {
        let controller = self.retain();
        passwords::with(|manager| {
            manager.set_copies_code_after_fill(
                on,
                text(Text::PasswordReasonCodeCopyAfterFill),
                move |_| controller.rebuild(),
            );
        });
    }

    /// Remove beside the orphan codes: asks, then the lock gate, then the
    /// code items whose login is gone are deleted.
    pub(super) fn remove_orphan_codes(&self) {
        let mtm = self.mtm();
        let confirmed = crate::ui::design::dialog_window::Dialog::titled(Text::CodeOrphansTitle)
            .icon(crate::ui::design::dialog_window::DialogIcon::Danger(
                "trash",
            ))
            .message(text(Text::CodeOrphansNote))
            .destructive(text(Text::SettingsRemove))
            .cancel()
            .run_modal(mtm)
            .is_confirmed();
        if !confirmed {
            return;
        }
        let controller = self.retain();
        passwords::with(|manager| {
            manager.delete_orphan_codes(text(Text::PasswordReasonCodeDelete), move |_| {
                controller.rebuild();
            });
        });
    }

    /// Import Codes…: a Google Authenticator export.
    pub(super) fn import_codes(&self) {
        crate::ui::verification_codes::import_codes(self.mtm());
    }

    /// The Security card: Check Passwords until a check was made (it
    /// needs an unlock), then its counts and the filter.
    fn security_rows(
        &self,
        report: Option<&SecurityReport>,
        mtm: MainThreadMarker,
    ) -> Vec<Retained<NSView>> {
        let mut rows = Vec::new();
        let (check_fill, _) = self.row_button(
            text(Text::SettingsPasswordsSecurityCheck),
            sel!(checkPasswordSecurity:),
            mtm,
        );
        match report {
            None => {
                self.ivars().password_flagged_only.set(false);
                rows.push(
                    Row::new(text(Text::SettingsPasswordsSecurityUnchecked))
                        .with_trailing(check_fill)
                        .build(CONTENT_WIDTH, mtm),
                );
            }
            Some(report) => {
                let (weak, reused, either) = report.counts();
                let summary = if either == 0 {
                    text(Text::SettingsPasswordsSecurityFine)
                        .replace("{count}", &report.checked.to_string())
                } else {
                    text(Text::SettingsPasswordsSecurityCounts)
                        .replace("{weak}", &weak.to_string())
                        .replace("{reused}", &reused.to_string())
                        .replace("{count}", &report.checked.to_string())
                };
                rows.push(
                    Row::new(&summary)
                        .with_title_weight(Weight::Medium)
                        .with_trailing(check_fill)
                        .build(CONTENT_WIDTH, mtm),
                );
                if either > 0 {
                    rows.push(self.switch_row(
                        text(Text::SettingsPasswordsSecurityFilter),
                        None,
                        self.ivars().password_flagged_only.get(),
                        sel!(passwordSecurityFilterToggled:),
                        mtm,
                    ));
                }
            }
        }
        rows.push(note_row(Text::SettingsPasswordsSecurityNote, mtm));
        rows
    }

    /// The generator's card: length, groups, symbols, and an example made
    /// with them (no unlock: it shows nothing saved).
    fn generator_rows(&self, mtm: MainThreadMarker) -> Vec<Retained<NSView>> {
        let current = passwords::with(|manager| manager.generator_settings());
        let lengths = generator_lengths();
        let titles: Vec<String> = lengths.iter().map(usize::to_string).collect();
        let title_refs: Vec<&str> = titles.iter().map(String::as_str).collect();
        let selected = lengths
            .iter()
            .position(|length| *length >= current.length)
            .unwrap_or(0);
        let popup = self.popup(&title_refs, selected, sel!(generatorLengthChanged:), mtm);
        let mut rows = vec![
            self.popup_row(
                Text::SettingsPasswordsGeneratorLength,
                Some(Text::SettingsPasswordsGeneratorLengthSubtitle),
                popup,
                mtm,
            ),
            self.switch_row(
                text(Text::SettingsPasswordsGeneratorGroups),
                Some(Text::SettingsPasswordsGeneratorGroupsSubtitle),
                current.groups,
                sel!(generatorGroupsToggled:),
                mtm,
            ),
            self.switch_row(
                text(Text::SettingsPasswordsGeneratorSymbols),
                Some(Text::SettingsPasswordsGeneratorSymbolsSubtitle),
                current.symbols,
                sel!(generatorSymbolsToggled:),
                mtm,
            ),
        ];
        if let Some(example) = passwords::with(|manager| manager.generate(&SiteRules::default())) {
            let line = text(Text::SettingsPasswordsGeneratorExample)
                .replace("{password}", example.password.expose())
                .replace("{bits}", &format!("{:.0}", example.bits.floor()));
            let label = controls::label(&line, type_size::BODY, Weight::Regular, mtm);
            label.setFont(Some(&controls::monospaced_font(
                type_size::BODY,
                Weight::Regular,
            )));
            label.setSelectable(true);
            rows.push(grouped::content_row(
                &label,
                CONTENT_WIDTH,
                space::MEDIUM,
                mtm,
            ));
        }
        rows.push(note_row(Text::SettingsPasswordsGeneratorNote, mtm));
        rows
    }

    /// The generator's length pop-up chose the item at `index`.
    pub(super) fn change_generator_length(&self, index: isize) {
        let Some(length) = usize::try_from(index)
            .ok()
            .and_then(|index| generator_lengths().get(index).copied())
        else {
            return;
        };
        self.update_generator(|generator| generator.length = length);
    }

    /// The generator's groups switch.
    pub(super) fn change_generator_groups(&self, on: bool) {
        self.update_generator(|generator| generator.groups = on);
    }

    /// The generator's symbols switch.
    pub(super) fn change_generator_symbols(&self, on: bool) {
        self.update_generator(|generator| generator.symbols = on);
    }

    fn update_generator(&self, change: impl FnOnce(&mut GeneratorSettings)) {
        passwords::with(|manager| {
            let mut generator = manager.generator_settings();
            change(&mut generator);
            manager.set_generator_settings(generator);
        });
        self.rebuild();
    }

    /// Check Passwords: after the lock gate, every password is read once,
    /// judged and hashed in memory (`PasswordManager::check_security`).
    pub(super) fn check_password_security(&self) {
        let controller = self.retain();
        passwords::with(|manager| {
            manager.check_security(text(Text::PasswordReasonSecurity), move |_made| {
                controller.rebuild();
            });
        });
    }

    /// The Security filter switch.
    pub(super) fn filter_flagged_passwords(&self, on: bool) {
        self.ivars().password_flagged_only.set(on);
        self.rebuild();
    }

    /// "Stay unlocked for" with its pop-up.
    fn lock_timeout_row(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let current = passwords::with(|manager| manager.lock_timeout());
        let titles: Vec<&str> = LockTimeout::CHOICES
            .iter()
            .map(|choice| text(lock_timeout_name(*choice)))
            .collect();
        let selected = LockTimeout::CHOICES
            .iter()
            .position(|choice| *choice == current)
            .unwrap_or(0);
        let popup = self.popup(&titles, selected, sel!(passwordLockTimeoutChanged:), mtm);
        self.popup_row(
            Text::SettingsPasswordsLock,
            Some(Text::SettingsPasswordsLockSubtitle),
            popup,
            mtm,
        )
    }

    /// Whether the manager is unlocked now, with Lock Now while it is.
    fn lock_now_row(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let unlocked = passwords::with(|manager| manager.is_unlocked());
        let (fill, button) = self.row_button(
            text(Text::SettingsPasswordsLockNow),
            sel!(lockPasswordsNow:),
            mtm,
        );
        button.setEnabled(unlocked);
        let state = if unlocked {
            Text::SettingsPasswordsUnlocked
        } else {
            Text::SettingsPasswordsLocked
        };
        Row::new(text(state))
            .with_trailing(fill)
            .build(CONTENT_WIDTH, mtm)
    }

    /// The "Never" sites, each with Remove.
    fn never_rows(&self, mtm: MainThreadMarker) -> Vec<Retained<NSView>> {
        let never = settings::password_never_list();
        if never.is_empty() {
            self.ivars().never_rows.borrow_mut().clear();
            return vec![empty_row(Text::SettingsNoSites, mtm)];
        }
        let entries: Vec<NeverEntry> = never.entries().cloned().collect();
        let rows: Vec<Retained<NSView>> = entries
            .iter()
            .enumerate()
            .map(|(position, entry)| {
                let host = crate::model::passwords::origin::Origin::parse(&entry.origin)
                    .map(|origin| origin.display_host())
                    .unwrap_or_else(|| entry.origin.clone());
                let (remove, button) =
                    self.row_button(text(Text::SettingsRemove), sel!(removeNeverSite:), mtm);
                button.setTag(isize::try_from(position).unwrap_or(isize::MAX));
                name_row_button(&button, Text::SettingsRemove, &host);
                self.item_row(
                    &host,
                    Some(&container_name(&entry.container)),
                    vec![remove],
                    mtm,
                )
            })
            .collect();
        *self.ivars().never_rows.borrow_mut() = entries;
        rows
    }

    /// The login of the row whose button has `tag`.
    fn login_for_tag(&self, tag: isize) -> Option<LoginMetadata> {
        let id = usize::try_from(tag)
            .ok()
            .and_then(|position| self.ivars().password_rows.borrow().get(position).cloned())?;
        passwords::with(|manager| manager.logins())
            .into_iter()
            .find(|login| login.id == id)
    }

    /// The search field changed: the list follows, typing goes on.
    pub(super) fn search_passwords(&self, query: String) {
        *self.ivars().password_query.borrow_mut() = query;
        self.rebuild();
        if let (Some(window), Some(search)) = (
            self.ivars().window.get(),
            self.ivars().password_search.borrow().clone(),
        ) {
            window.makeFirstResponder(Some(&search));
            if let Some(editor) = search.currentEditor() {
                let end = search.stringValue().length();
                editor.setSelectedRange(objc2_foundation::NSRange::new(end, 0));
            }
        }
    }

    /// Show or Hide on the row with `tag`. Show asks the lock gate.
    pub(super) fn toggle_reveal(&self, tag: isize) {
        let Some(login) = self.login_for_tag(tag) else {
            return;
        };
        let already = self
            .ivars()
            .revealed
            .borrow()
            .as_ref()
            .is_some_and(|revealed| revealed.id == login.id);
        if already {
            self.hide_revealed_password();
            return;
        }
        let controller = self.retain();
        passwords::with(|manager| {
            manager.with_password(
                &login.id.clone(),
                text(Text::PasswordReasonReveal),
                move |password| {
                    if let Some(password) = password {
                        controller.reveal(login.id, password);
                    }
                },
            );
        });
    }

    fn reveal(&self, id: LoginId, password: Secret) {
        let generation = self.ivars().reveal_generation.get() + 1;
        self.ivars().reveal_generation.set(generation);
        *self.ivars().revealed.borrow_mut() = Some(Revealed {
            id,
            password,
            generation,
        });
        self.rebuild();
        let number = objc2_foundation::NSNumber::new_u64(generation);
        unsafe {
            let _: () = msg_send![
                self,
                performSelector: sel!(hideRevealedPasswordLater:),
                withObject: &*number,
                afterDelay: REVEAL_SECONDS
            ];
        }
    }

    /// The reveal timer of `generation` ran out.
    pub(super) fn reveal_timed_out(&self, generation: u64) {
        let current = self
            .ivars()
            .revealed
            .borrow()
            .as_ref()
            .is_some_and(|revealed| revealed.generation == generation);
        if current {
            self.hide_revealed_password();
        }
    }

    /// Hides a shown password; its `Secret` is wiped as it is dropped.
    pub(super) fn hide_revealed_password(&self) {
        let had = self.ivars().revealed.borrow_mut().take().is_some();
        if had {
            self.rebuild();
        }
    }

    /// Copy on the row with `tag`: asks the lock gate, then puts the
    /// password on the pasteboard, concealed, for a minute.
    pub(super) fn copy_saved_password(&self, tag: isize) {
        let Some(login) = self.login_for_tag(tag) else {
            return;
        };
        passwords::with(|manager| {
            manager.with_password(&login.id, text(Text::PasswordReasonCopy), |password| {
                if let Some(password) = password {
                    clipboard::copy_concealed(&password);
                    crate::services::crash_journal::note("password copied");
                }
            });
        });
    }

    /// Edit… on the row with `tag`: asks the lock gate (the dialog shows
    /// the password), then the dialog until its answer passes or it is
    /// cancelled.
    pub(super) fn edit_saved_password(&self, tag: isize) {
        let Some(login) = self.login_for_tag(tag) else {
            return;
        };
        let controller = self.retain();
        passwords::with(|manager| {
            manager.with_password(
                &login.id.clone(),
                text(Text::PasswordReasonEdit),
                move |password| {
                    if let Some(password) = password {
                        controller.edit_login(&login, &password);
                    }
                },
            );
        });
    }

    fn edit_login(&self, login: &LoginMetadata, password: &Secret) {
        let mtm = self.mtm();
        let mut problem = None;
        loop {
            let Some(edited) = password_dialogs::edit(login, password, problem, mtm) else {
                return;
            };
            problem = edit_problem(&edited);
            if problem.is_some() {
                continue;
            }
            let mut changed = login.clone();
            changed.username = edited.username.trim().to_string();
            changed.all_containers = edited.all_containers;
            changed.subdomains = edited.subdomains;
            changed.auto_fill = edited.auto_fill;
            let result = passwords::with(|manager| {
                manager.update_metadata(&changed)?;
                if !edited.password.same_as(password) {
                    manager.update_password(&changed.id, &edited.password)?;
                }
                Ok::<(), crate::model::passwords::store::StoreError>(())
            });
            if result.is_err() {
                password_dialogs::tell(
                    Text::PasswordSaveFailed,
                    text(Text::PasswordSaveFailedNote),
                    mtm,
                );
            }
            self.hide_revealed_password();
            self.rebuild();
            return;
        }
    }

    /// Delete… on the row with `tag`, after asking.
    pub(super) fn delete_saved_password(&self, tag: isize) {
        let Some(login) = self.login_for_tag(tag) else {
            return;
        };
        if !password_dialogs::confirm_delete(&login, self.mtm()) {
            return;
        }
        // Deleting cannot be undone: it needs the lock open (L10).
        let controller = self.retain();
        passwords::with(|manager| {
            manager.unlock(text(Text::PasswordReasonDelete), move |allowed| {
                if allowed {
                    controller.delete_login(&login);
                }
            });
        });
    }

    fn delete_login(&self, login: &LoginMetadata) {
        if passwords::with(|manager| manager.delete(&login.id)).is_err() {
            password_dialogs::tell(
                Text::PasswordDeleteFailed,
                text(Text::PasswordSaveFailedNote),
                self.mtm(),
            );
        }
        self.hide_revealed_password();
        self.rebuild();
    }

    /// The lock pop-up chose the item at `index`.
    pub(super) fn change_lock_timeout(&self, index: isize) {
        if let Some(choice) = usize::try_from(index)
            .ok()
            .and_then(|index| LockTimeout::CHOICES.get(index))
        {
            let choice = *choice;
            let current = passwords::with(|manager| manager.lock_timeout());
            if !choice.is_longer_than(current) {
                passwords::with(|manager| manager.set_lock_timeout(choice));
                return;
            }
            // A longer unlock weakens the lock: only after an unlock (L10).
            // Refused, the pop-up goes back to what is set.
            let controller = self.retain();
            passwords::with(|manager| {
                manager.unlock(text(Text::PasswordReasonLockTimeout), move |allowed| {
                    if allowed {
                        passwords::with(|manager| manager.set_lock_timeout(choice));
                    }
                    controller.rebuild();
                });
            });
        }
    }

    /// Remove beside the "Never" site with `tag`.
    pub(super) fn remove_never_site(&self, tag: isize) {
        let entry = usize::try_from(tag)
            .ok()
            .and_then(|position| self.ivars().never_rows.borrow().get(position).cloned());
        if let Some(entry) = entry {
            passwords::with(|manager| manager.forget_never(&entry));
            self.rebuild();
        }
    }

    /// Import Passwords…: the file, what it holds, where it goes, the
    /// lock gate, then the import and the warning to delete the file.
    pub(super) fn import_passwords(&self) {
        let mtm = self.mtm();
        let Some(path) = choose_export_file(mtm) else {
            return;
        };
        let parsed = match read_export(&path) {
            Ok(parsed) => parsed,
            Err(message) => {
                password_dialogs::tell(Text::PasswordImportFailedTitle, &message, mtm);
                return;
            }
        };
        if parsed.logins.is_empty() {
            password_dialogs::tell(
                Text::PasswordImportNothingTitle,
                text(Text::PasswordImportNothing),
                mtm,
            );
            return;
        }
        let choices = import_targets();
        let codes = password_dialogs::ImportedCodes {
            codes: parsed.codes,
            short: parsed.short_codes,
        };
        let Some(target) = password_dialogs::ask_import(
            parsed.logins.len(),
            &parsed.skipped,
            codes,
            &choices,
            mtm,
        ) else {
            return;
        };
        let controller = self.retain();
        passwords::with(|manager| {
            manager.unlock(text(Text::PasswordReasonImport), move |allowed| {
                if allowed {
                    controller.finish_import(&parsed, &target, &path);
                }
                // `parsed`, with every imported password, is wiped here.
            });
        });
    }

    /// Export Passwords…: the warning that the file is not encrypted, the
    /// place to save it, a fresh unlock (asked every time, even while
    /// unlocked), then the file, readable by the user only.
    pub(super) fn export_passwords(&self) {
        let mtm = self.mtm();
        // User names are listed without an unlock; one that a spreadsheet
        // would run as a formula gets its own line in the warning.
        let formula_like = passwords::with(|manager| manager.logins())
            .iter()
            .any(|login| crate::model::passwords::export::starts_like_formula(&login.username));
        if !password_dialogs::confirm_export(formula_like, mtm) {
            return;
        }
        let Some(path) = choose_export_destination(mtm) else {
            return;
        };
        let controller = self.retain();
        passwords::with(|manager| {
            manager.export(text(Text::PasswordReasonExport), move |export| {
                if let Some(export) = export {
                    controller.finish_export(&path, &export);
                }
                // The text, with every password, is wiped as it drops.
            });
        });
    }

    fn finish_export(&self, path: &std::path::Path, export: &passwords::ExportText) {
        let mtm = self.mtm();
        if export_file::write_private(path, export.bytes()).is_err() {
            password_dialogs::tell(
                Text::PasswordExportFailedTitle,
                text(Text::PasswordExportFailed),
                mtm,
            );
            return;
        }
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        password_dialogs::tell_exported(export.exported, export.left_out, &name, mtm);
    }

    fn finish_import(&self, parsed: &ParsedImport, target: &ImportTarget, path: &std::path::Path) {
        let mtm = self.mtm();
        let (plan, (saved, error)) = passwords::with(|manager| {
            let plan = manager.import_plan(parsed, target);
            let outcome = manager.import(parsed, &plan, target);
            (plan, outcome)
        });
        self.rebuild();
        if password_dialogs::tell_imported(saved, &plan, error.is_some(), mtm) {
            move_to_trash(path);
        }
    }
}

/// The tags a login's row adds: auto-fill when it is on, weak and reused
/// when the last check found so.
fn security_tags(login: &LoginMetadata, report: Option<&SecurityReport>) -> Vec<Text> {
    let mut tags = Vec::new();
    if login.auto_fill {
        tags.push(Text::PasswordTagAutoFill);
    }
    if let Some(report) = report {
        if report.weak.contains_key(&login.id) {
            tags.push(Text::PasswordTagWeak);
        }
        if report.reused.contains(&login.id) {
            tags.push(Text::PasswordTagReused);
        }
    }
    tags
}

/// The user name and where the login applies, for its row.
fn login_subtitle(login: &LoginMetadata) -> String {
    let name = if login.username.is_empty() {
        text(Text::PasswordNoUsername).to_string()
    } else {
        login.username.clone()
    };
    let place = if login.all_containers {
        text(Text::PasswordAllContainers).to_string()
    } else {
        container_name(&login.container)
    };
    let mut subtitle = format!("{name} · {place}");
    if login.subdomains {
        subtitle.push_str(" · ");
        subtitle.push_str(text(Text::PasswordSubdomainsTag));
    }
    subtitle
}

/// A container's name for `id` ("" is the shared store).
fn container_name(id: &str) -> String {
    if id.is_empty() {
        return text(Text::PasswordNoContainer).to_string();
    }
    settings::containers()
        .list
        .iter()
        .find(|container| container.id.eq_ignore_ascii_case(id))
        .map_or_else(
            || text(Text::PasswordContainerGone).to_string(),
            |container| container.name.clone(),
        )
}

fn code_lock_name(choice: CodeLock) -> Text {
    match choice {
        CodeLock::AskEveryTime => Text::CodeLockEveryTime,
        CodeLock::SameAsPasswords => Text::CodeLockSameAsPasswords,
    }
}

fn lock_timeout_name(choice: LockTimeout) -> Text {
    match choice {
        LockTimeout::EveryTime => Text::PasswordLockEveryTime,
        LockTimeout::Minutes(1) => Text::PasswordLockOneMinute,
        LockTimeout::Minutes(5) => Text::PasswordLockFiveMinutes,
        LockTimeout::Minutes(15) => Text::PasswordLockFifteenMinutes,
        LockTimeout::Minutes(_) => Text::PasswordLockOneHour,
    }
}

/// Why an edit is refused, if it is.
fn edit_problem(edited: &password_dialogs::EditedLogin) -> Option<Text> {
    if edited.password.is_empty() {
        return Some(Text::PasswordEditEmpty);
    }
    let username = edited.username.trim();
    if username.len() > USERNAME_LIMIT || username.chars().any(char::is_control) {
        return Some(Text::PasswordEditUsernameBad);
    }
    None
}

/// The places an import can go: the shared store first, then each
/// container, then every container.
fn import_targets() -> Vec<TargetChoice> {
    let mut choices = vec![TargetChoice {
        target: ImportTarget::Container(String::new()),
        name: text(Text::PasswordNoContainer).to_string(),
    }];
    for container in settings::containers().list {
        choices.push(TargetChoice {
            target: ImportTarget::Container(container.id.to_ascii_lowercase()),
            name: container.name,
        });
    }
    choices.push(TargetChoice {
        target: ImportTarget::AllContainers,
        name: text(Text::PasswordAllContainers).to_string(),
    });
    choices
}

/// Where the user saves an export: a save panel that starts in the
/// Downloads folder, not in Documents or on the Desktop, which iCloud may
/// sync. The user may still choose a synced folder; the panel and the
/// warning before it say not to.
fn choose_export_destination(mtm: MainThreadMarker) -> Option<std::path::PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(answer) = test_panel_answer() {
        return answer;
    }
    let panel = objc2_app_kit::NSSavePanel::savePanel(mtm);
    panel.setMessage(Some(&NSString::from_str(text(
        Text::PasswordExportPanelMessage,
    ))));
    panel.setNameFieldStringValue(&NSString::from_str(EXPORT_FILE_NAME));
    panel.setCanCreateDirectories(true);
    let downloads = objc2_foundation::NSFileManager::defaultManager()
        .URLsForDirectory_inDomains(
            objc2_foundation::NSSearchPathDirectory::DownloadsDirectory,
            objc2_foundation::NSSearchPathDomainMask::UserDomainMask,
        )
        .firstObject();
    if let Some(downloads) = downloads {
        panel.setDirectoryURL(Some(&downloads));
    }
    if panel.runModal() != objc2_app_kit::NSModalResponseOK {
        return None;
    }
    panel
        .URL()
        .and_then(|url| url.path())
        .map(|path| std::path::PathBuf::from(path.to_string()))
}

/// The launch argument that answers this pane's open and save panels in a
/// debug build.
#[cfg(debug_assertions)]
const TEST_PANEL_ARGUMENT: &str = "--wong-test-panel-answer=";

/// Debug builds only: when started with `--wong-test-panel-answer=<file>`,
/// the import and export panels of this pane are not shown; the path
/// written in `<file>` is the answer (an empty file is "cancelled"). The
/// system's panels draw in a process of their own, which input posted to
/// wong cannot reach, so a test run could not otherwise pick its fake
/// fixtures. `None` when the argument is not given (the panel shows).
#[cfg(debug_assertions)]
pub(crate) fn test_panel_answer() -> Option<Option<std::path::PathBuf>> {
    let file = std::env::args().find_map(|argument| {
        argument
            .strip_prefix(TEST_PANEL_ARGUMENT)
            .map(std::path::PathBuf::from)
    })?;
    let answer = std::fs::read_to_string(file).unwrap_or_default();
    let answer = answer.trim();
    // The path is not logged: a test log should not hold where files are.
    eprintln!("wong test panel answer used");
    Some((!answer.is_empty()).then(|| std::path::PathBuf::from(answer)))
}

/// The export file the user picks.
fn choose_export_file(mtm: MainThreadMarker) -> Option<std::path::PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(answer) = test_panel_answer() {
        return answer;
    }
    let panel = objc2_app_kit::NSOpenPanel::openPanel(mtm);
    panel.setCanChooseDirectories(false);
    panel.setAllowsMultipleSelection(false);
    panel.setMessage(Some(&NSString::from_str(text(
        Text::PasswordImportPanelMessage,
    ))));
    if panel.runModal() != objc2_app_kit::NSModalResponseOK {
        return None;
    }
    panel
        .URL()
        .and_then(|url| url.path())
        .map(|path| std::path::PathBuf::from(path.to_string()))
}

/// Reads and parses the export at `path`, by its kind: JSON when it says
/// so or starts with `{`, CSV otherwise. The text is wiped once parsed;
/// the file is never copied. The error is the sentence to show.
fn read_export(path: &std::path::Path) -> Result<ParsedImport, String> {
    let too_large =
        std::fs::metadata(path).is_ok_and(|metadata| metadata.len() > IMPORT_SIZE_LIMIT);
    if too_large {
        return Err(text(Text::PasswordImportTooLarge).to_string());
    }
    let contents = std::fs::read_to_string(path)
        .map_err(|_| text(Text::PasswordImportUnreadable).to_string())?;
    let is_json = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
        || contents
            .trim_start_matches('\u{feff}')
            .trim_start()
            .starts_with('{');
    let parsed = if is_json {
        import::bitwarden::parse_json(contents)
    } else {
        import::csv_exports::parse(contents).map(|(_format, parsed)| parsed)
    };
    parsed.map_err(|error| match error {
        ImportError::Encrypted => text(Text::PasswordImportEncrypted).to_string(),
        ImportError::UnknownFormat => text(Text::PasswordImportUnknownFormat).to_string(),
        ImportError::TooManyEntries => {
            text(Text::PasswordImportTooMany).replace("{limit}", &import::ENTRY_LIMIT.to_string())
        }
        ImportError::Csv(problem) => {
            let line = match problem {
                import::csv::CsvError::UnterminatedQuote { line }
                | import::csv::CsvError::StrayQuote { line } => line.to_string(),
                import::csv::CsvError::TooManyRows => "–".to_string(),
            };
            text(Text::PasswordImportBrokenCsv).replace("{line}", &line)
        }
    })
}

/// Moves the export file to the Trash, as the user chose.
fn move_to_trash(path: &std::path::Path) {
    let url =
        objc2_foundation::NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    let _ = objc2_foundation::NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_lock_choice_has_its_own_name() {
        let names: Vec<Text> = LockTimeout::CHOICES
            .iter()
            .map(|choice| lock_timeout_name(*choice))
            .collect();
        for (position, name) in names.iter().enumerate() {
            assert!(!names[position + 1..].contains(name), "{name:?}");
        }
    }

    #[test]
    fn generator_lengths_run_from_12_to_64() {
        let lengths = generator_lengths();
        assert_eq!(lengths.first(), Some(&12));
        assert_eq!(lengths.last(), Some(&64));
        assert!(lengths.contains(&GeneratorSettings::DEFAULT.length));
    }

    #[test]
    fn rows_carry_their_tags() {
        use crate::model::passwords::login::LoginId;
        use crate::model::passwords::origin::Origin;
        let mut login = LoginMetadata::new(
            LoginId::from_random_bytes([1; 16]),
            Origin::parse("https://example.com").unwrap(),
            "alice",
            "",
            1,
        );
        assert!(security_tags(&login, None).is_empty());
        login.auto_fill = true;
        let report = SecurityReport::from_checks([
            (
                login.id.clone(),
                Some(crate::model::passwords::strength::Weakness::Short),
                1,
            ),
            (LoginId::from_random_bytes([2; 16]), None, 1),
        ]);
        assert_eq!(
            security_tags(&login, Some(&report)),
            [
                Text::PasswordTagAutoFill,
                Text::PasswordTagWeak,
                Text::PasswordTagReused
            ]
        );
    }

    #[test]
    fn edits_without_a_password_are_refused() {
        let edited = password_dialogs::EditedLogin {
            username: "alice".to_string(),
            password: Secret::new(String::new()),
            all_containers: false,
            subdomains: false,
            auto_fill: false,
        };
        assert_eq!(edit_problem(&edited), Some(Text::PasswordEditEmpty));
        let fine = password_dialogs::EditedLogin {
            password: Secret::new("fake".to_string()),
            ..edited
        };
        assert_eq!(edit_problem(&fine), None);
    }
}
