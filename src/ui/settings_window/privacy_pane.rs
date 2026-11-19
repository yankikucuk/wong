//! The Privacy pane: content blocking with its categories and filter
//! lists (`blocking_rows`, ADR 0050) and the sites it is off for,
//! history, live folders, the GitHub account and website data, each a
//! section of cards (ADR 0040).

use super::form::{empty_row, note_row};
use super::*;

impl SettingsWindowController {
    /// The pane's sections.
    pub(super) fn privacy_pane(&self, content: &mut PaneContent, mtm: MainThreadMarker) {
        content.section(text(Text::SettingsBlockingSection));
        content.card(self.blocking_rows(mtm));
        content.section(text(Text::SettingsFilterLists));
        content.card(self.filter_list_rows(mtm));
        content.section(text(Text::SettingsProtectionOff));
        content.card(self.disabled_sites_rows(mtm));
        content.section(text(Text::HistoryPageTitle));
        content.card(vec![self.popup_row(
            Text::SettingsHistory,
            Some(Text::SettingsHistoryNote),
            self.history_popup(mtm),
            mtm,
        )]);
        content.section(text(Text::SettingsLiveFolders));
        content.card(self.live_folders_rows(mtm));
        content.section(text(Text::SettingsGitHub));
        content.card(self.github_rows(mtm));
        content.section(text(Text::SettingsWebsiteData));
        let (clear, _) = self.destructive_button(
            text(Text::SettingsClearWebsiteData),
            sel!(clearWebsiteData:),
            mtm,
        );
        content.card(vec![
            grouped::content_row(&clear, CONTENT_WIDTH, space::SMALL, mtm),
            note_row(Text::SettingsClearWebsiteDataNote, mtm),
        ]);
    }

    /// The pop-up of how long visits are kept.
    fn history_popup(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let retention_labels: Vec<&str> = HistoryRetention::CHOICES
            .iter()
            .map(|choice| {
                text(match choice {
                    HistoryRetention::Days(1) => Text::RetentionOneDay,
                    HistoryRetention::Days(7) => Text::RetentionOneWeek,
                    HistoryRetention::Days(365) => Text::RetentionOneYear,
                    HistoryRetention::Days(_) => Text::RetentionThirtyDays,
                    HistoryRetention::Forever => Text::RetentionForever,
                })
            })
            .collect();
        let current = HistoryRetention::CHOICES
            .iter()
            .position(|choice| *choice == settings::history_retention())
            .unwrap_or(2);
        self.popup(
            &retention_labels,
            current,
            sel!(historyRetentionChanged:),
            mtm,
        )
    }

    /// Signing in to GitHub (decision 42), so live folders can show
    /// private repositories: a button, the code to enter while waiting, or
    /// the account with its actions; then the note.
    fn github_rows(&self, mtm: MainThreadMarker) -> Vec<Retained<NSView>> {
        use crate::services::github_auth::SignIn;
        let button =
            |title: Text, action: objc2::runtime::Sel| self.row_button(text(title), action, mtm).0;
        if !crate::services::github_auth::is_available() {
            return vec![Row::new(text(Text::GitHubNotConfigured)).build(CONTENT_WIDTH, mtm)];
        }
        let mut rows: Vec<Retained<NSView>> = Vec::new();
        match crate::services::github_auth::state() {
            state @ (SignIn::SignedOut | SignIn::Failed) => {
                let mut row = Row::new(text(Text::GitHubNotSignedIn));
                if state == SignIn::Failed {
                    row = row.with_subtitle(text(Text::GitHubFailed));
                }
                rows.push(
                    row.with_trailing(button(Text::GitHubSignIn, sel!(signInToGitHub:)))
                        .build(CONTENT_WIDTH, mtm),
                );
            }
            SignIn::Waiting { user_code, .. } => {
                let code = controls::label(&user_code, type_size::BODY, Weight::Regular, mtm);
                code.setFont(Some(&controls::rounded_font(20.0, Weight::Semibold)));
                code.setSelectable(true);
                rows.push(
                    Row::new(text(Text::GitHubEnterCode))
                        .with_detail_view(into_view(code))
                        .with_trailing(button(
                            Text::GitHubCopyAndOpen,
                            sel!(openGitHubVerification:),
                        ))
                        .with_trailing(button(Text::DialogCancel, sel!(cancelGitHubSignIn:)))
                        .build(CONTENT_WIDTH, mtm),
                );
            }
            SignIn::SignedIn { login } => {
                rows.push(
                    Row::new(&text(Text::GitHubSignedInAs).replace("{login}", &login))
                        .with_trailing(button(
                            Text::GitHubChooseRepositories,
                            sel!(chooseGitHubRepositories:),
                        ))
                        .with_trailing(button(Text::GitHubSignOut, sel!(signOutOfGitHub:)))
                        .with_trailing(button(Text::GitHubRevoke, sel!(openGitHubAuthorizations:)))
                        .build(CONTENT_WIDTH, mtm),
                );
            }
        }
        rows.push(note_row(Text::GitHubNote, mtm));
        rows
    }

    /// Live folders (decision 39): every address wong itself contacts,
    /// under the folder's name, with Remove; then the note saying how
    /// and when.
    fn live_folders_rows(&self, mtm: MainThreadMarker) -> Vec<Retained<NSView>> {
        let mut rows: Vec<Retained<NSView>> = Vec::new();
        for folder in settings::live_folders().list {
            let (remove_button, remove) =
                self.row_button(text(Text::SettingsRemove), sel!(removeLiveFolder:), mtm);
            remove.setIdentifier(Some(&NSString::from_str(&folder.id)));
            name_row_button(&remove, Text::SettingsRemove, &folder.name);
            let address = folder.source.request_address();
            let row = self.item_row(&folder.name, Some(&address), vec![remove_button], mtm);
            row.setToolTip(Some(&NSString::from_str(&address)));
            rows.push(row);
        }
        if rows.is_empty() {
            rows.push(empty_row(Text::SettingsNoLiveFolders, mtm));
        }
        rows.push(note_row(Text::SettingsLiveFoldersNote, mtm));
        rows
    }

    /// The sites protection is off for, each with "Turn On", or a line
    /// saying there is none.
    fn disabled_sites_rows(&self, mtm: MainThreadMarker) -> Vec<Retained<NSView>> {
        let sites = settings::protection_disabled_sites();
        if sites.is_empty() {
            return vec![empty_row(Text::SettingsNoSites, mtm)];
        }
        sites
            .iter()
            .map(|site| {
                let (turn_on_button, turn_on) = self.row_button(
                    text(Text::SettingsTurnProtectionOn),
                    sel!(enableProtectionForSite:),
                    mtm,
                );
                turn_on.setIdentifier(Some(&NSString::from_str(site)));
                name_row_button(&turn_on, Text::SettingsTurnProtectionOn, site);
                self.item_row(site, None, vec![turn_on_button], mtm)
            })
            .collect()
    }

    /// "Remove All Website Data…": after asking, removes every kind of
    /// website data of the shared store and every container's, and the
    /// site icons kept on disk. Private windows' stores are in memory only
    /// and are left alone.
    pub(super) fn confirm_and_clear_website_data(&self) {
        let mtm = self.mtm();
        let answer = crate::ui::design::dialog_window::Dialog::titled(Text::ClearWebsiteDataTitle)
            .icon(crate::ui::design::dialog_window::DialogIcon::Danger(
                "trash.fill",
            ))
            .message(text(Text::SettingsClearWebsiteDataNote))
            .destructive(text(Text::DialogRemove))
            .cancel()
            .run_modal(mtm);
        if !answer.is_confirmed() {
            return;
        }
        // The site icons kept on disk are website data too (decision 55).
        crate::services::site_icon_store::forget_all();
        let types = unsafe { WKWebsiteDataStore::allWebsiteDataTypes(mtm) };
        let done = RcBlock::new(|| {});
        // The shared store and every container's (decision 38).
        for store in crate::services::web_view_configuration::all_persistent_data_stores(mtm) {
            unsafe {
                store.removeDataOfTypes_modifiedSince_completionHandler(
                    &types,
                    &NSDate::distantPast(),
                    &done,
                )
            };
        }
    }
}
