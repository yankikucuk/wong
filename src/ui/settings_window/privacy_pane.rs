//! The Privacy pane: protection, history, live folders, the GitHub
//! account and website data.

use super::*;

impl SettingsWindowController {
    /// History retention pop-up with its note.
    pub(super) fn history_row(&self, mtm: MainThreadMarker) -> Retained<NSView> {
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
        let retention = self.popup(
            &retention_labels,
            current,
            sel!(historyRetentionChanged:),
            mtm,
        );
        stacked(
            vec![into_view(retention), note(Text::SettingsHistoryNote, mtm)],
            mtm,
        )
    }

    /// "Remove All Website Data…" with its note.
    pub(super) fn website_data_row(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let clear_button = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(text(Text::SettingsClearWebsiteData)),
                Some(self),
                Some(sel!(clearWebsiteData:)),
                mtm,
            )
        };
        stacked(
            vec![
                into_view(clear_button),
                note(Text::SettingsClearWebsiteDataNote, mtm),
            ],
            mtm,
        )
    }

    /// The tracker and ad blocking checkbox with its note.
    pub(super) fn protection_row(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let checkbox = unsafe {
            NSButton::checkboxWithTitle_target_action(
                &NSString::from_str(text(Text::SettingsBlockTrackers)),
                Some(self),
                Some(sel!(protectionToggled:)),
                mtm,
            )
        };
        checkbox.setState(if settings::protection_enabled() {
            objc2_app_kit::NSControlStateValueOn
        } else {
            objc2_app_kit::NSControlStateValueOff
        });
        stacked(
            vec![into_view(checkbox), note(Text::SettingsProtectionNote, mtm)],
            mtm,
        )
    }

    /// Signing in to GitHub (decision 42), so live folders can show
    /// private repositories: a button, the code to enter while waiting, or
    /// the account with Sign Out.
    pub(super) fn github_row(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        use crate::services::github_auth::SignIn;
        let mut rows: Vec<Retained<NSView>> = Vec::new();
        let button = |title: Text, action: objc2::runtime::Sel| {
            let button = unsafe {
                NSButton::buttonWithTitle_target_action(
                    &NSString::from_str(text(title)),
                    Some(self),
                    Some(action),
                    mtm,
                )
            };
            into_view(button)
        };
        let line = |content: String| {
            let label = NSTextField::wrappingLabelWithString(&NSString::from_str(&content), mtm);
            label.setPreferredMaxLayoutWidth(CONTROL_WIDTH + 60.0);
            into_view(label)
        };
        if !crate::services::github_auth::is_available() {
            rows.push(line(text(Text::GitHubNotConfigured).to_string()));
            return stacked(rows, mtm);
        }
        match crate::services::github_auth::state() {
            SignIn::SignedOut | SignIn::Failed => {
                if crate::services::github_auth::state() == SignIn::Failed {
                    rows.push(line(text(Text::GitHubFailed).to_string()));
                }
                rows.push(button(Text::GitHubSignIn, sel!(signInToGitHub:)));
            }
            SignIn::Waiting { user_code, .. } => {
                let code = NSTextField::labelWithString(&NSString::from_str(&user_code), mtm);
                code.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(
                    20.0,
                    unsafe { objc2_app_kit::NSFontWeightSemibold },
                )));
                code.setSelectable(true);
                rows.push(line(text(Text::GitHubEnterCode).to_string()));
                rows.push(into_view(code));
                let actions = NSStackView::new(mtm);
                actions.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
                actions.addArrangedSubview(&button(
                    Text::GitHubCopyAndOpen,
                    sel!(openGitHubVerification:),
                ));
                actions.addArrangedSubview(&button(Text::DialogCancel, sel!(cancelGitHubSignIn:)));
                rows.push(Retained::into_super(actions));
            }
            SignIn::SignedIn { login } => {
                rows.push(line(
                    text(Text::GitHubSignedInAs).replace("{login}", &login),
                ));
                let actions = NSStackView::new(mtm);
                actions.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
                actions.addArrangedSubview(&button(
                    Text::GitHubChooseRepositories,
                    sel!(chooseGitHubRepositories:),
                ));
                actions.addArrangedSubview(&button(Text::GitHubSignOut, sel!(signOutOfGitHub:)));
                actions.addArrangedSubview(&button(
                    Text::GitHubRevoke,
                    sel!(openGitHubAuthorizations:),
                ));
                rows.push(Retained::into_super(actions));
            }
        }
        rows.push(note(Text::GitHubNote, mtm));
        stacked(rows, mtm)
    }

    /// Live folders (decision 39): every address wong itself contacts,
    /// with Remove, and a note saying how and when.
    pub(super) fn live_folders_list(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let mut rows: Vec<Retained<NSView>> = Vec::new();
        for folder in settings::live_folders().list {
            let label = NSTextField::labelWithString(
                &NSString::from_str(&format!(
                    "{} — {}",
                    folder.name,
                    folder.source.request_address()
                )),
                mtm,
            );
            // Long API addresses are cut in the middle rather than widening
            // the window; the full address is in the tooltip.
            label.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByTruncatingMiddle);
            label.setSelectable(true);
            label.setToolTip(Some(&NSString::from_str(&folder.source.request_address())));
            label.setContentCompressionResistancePriority_forOrientation(
                objc2_app_kit::NSLayoutPriorityDefaultLow,
                objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
            );
            label
                .widthAnchor()
                .constraintLessThanOrEqualToConstant(LIVE_FOLDER_LABEL_WIDTH)
                .setActive(true);
            let remove = unsafe {
                NSButton::buttonWithTitle_target_action(
                    &NSString::from_str(text(Text::SettingsRemove)),
                    Some(self),
                    Some(sel!(removeLiveFolder:)),
                    mtm,
                )
            };
            remove.setIdentifier(Some(&NSString::from_str(&folder.id)));
            remove.setControlSize(objc2_app_kit::NSControlSize::Small);
            name_row_button(&remove, Text::SettingsRemove, &folder.name);
            let row = NSStackView::new(mtm);
            row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
            row.setSpacing(space::SMALL);
            row.addArrangedSubview(&label);
            row.addArrangedSubview(&remove);
            rows.push(Retained::into_super(row));
        }
        rows.push(note(Text::SettingsLiveFoldersNote, mtm));
        stacked(rows, mtm)
    }

    pub(super) fn disabled_sites_list(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let sites = settings::protection_disabled_sites();
        if sites.is_empty() {
            let empty =
                controls::secondary_label(text(Text::SettingsNoSites), type_size::BODY, mtm);
            return into_view(empty);
        }
        let rows: Vec<Retained<NSView>> = sites
            .iter()
            .enumerate()
            .map(|(index, site)| {
                let name = NSTextField::labelWithString(&NSString::from_str(site), mtm);
                let turn_on = unsafe {
                    NSButton::buttonWithTitle_target_action(
                        &NSString::from_str(text(Text::SettingsTurnProtectionOn)),
                        Some(self),
                        Some(sel!(enableProtectionForSite:)),
                        mtm,
                    )
                };
                turn_on.setTag(index as isize);
                name_row_button(&turn_on, Text::SettingsTurnProtectionOn, site);
                turn_on.setControlSize(objc2_app_kit::NSControlSize::Small);
                let row = NSStackView::new(mtm);
                row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
                row.setSpacing(space::SMALL);
                row.addArrangedSubview(&name);
                row.addArrangedSubview(&turn_on);
                Retained::into_super(row)
            })
            .collect();
        stacked(rows, mtm)
    }

    pub(super) fn confirm_and_clear_website_data(&self) {
        let mtm = self.mtm();
        let alert = NSAlert::new(mtm);
        alert.setAlertStyle(NSAlertStyle::Warning);
        alert.setMessageText(&NSString::from_str(text(Text::ClearWebsiteDataTitle)));
        alert.setInformativeText(&NSString::from_str(text(
            Text::SettingsClearWebsiteDataNote,
        )));
        alert.addButtonWithTitle(&NSString::from_str(text(Text::DialogRemove)));
        alert.addButtonWithTitle(&NSString::from_str(text(Text::DialogCancel)));
        if alert.runModal() != NSAlertFirstButtonReturn {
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
