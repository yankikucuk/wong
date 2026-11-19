//! Settings > Privacy, content blocking (project decision 87, ADR 0050):
//! the switch for all blocking, one switch per category, and the filter
//! lists with their update buttons, sources and licences.

use super::form::note_row;
use super::*;
use crate::services::content_blocking::list_store::{Refusal, UpdateResult};
use crate::services::content_blocking::updater::{self, ListFacts};
use crate::services::content_blocking::{self, Category, CategoryStatus};

impl SettingsWindowController {
    /// The "Content blocking" card: the switch for everything (decision
    /// 28), then a row per category in the order for the interface
    /// language, each with its switch, its one-line description and how
    /// far it is; the categories are dimmed while everything is off.
    pub(super) fn blocking_rows(&self, mtm: MainThreadMarker) -> Vec<Retained<NSView>> {
        let enabled = settings::protection_enabled();
        let mut rows = vec![self.switch_row(
            text(Text::SettingsBlockTrackers),
            Some(Text::SettingsProtectionNote),
            enabled,
            sel!(protectionToggled:),
            mtm,
        )];
        let in_use = settings::blocking_categories();
        let language = crate::localization::active_language();
        for category in Category::settings_order(language) {
            let name = text(category.name());
            let mut subtitle = text(category.note()).to_string();
            if let Some(status) = status_text(&content_blocking::category_status(category)) {
                subtitle = format!("{subtitle} {status}");
            }
            let on = in_use.contains(&category);
            rows.push(
                Row::new(name)
                    .with_subtitle(&subtitle)
                    .with_trailing(self.switch(
                        name,
                        on,
                        sel!(blockingCategoryToggled:),
                        Some(category.code()),
                        mtm,
                    ))
                    .dimmed(!enabled)
                    .build(CONTENT_WIDTH, mtm),
            );
            if category == Category::YouTubeAds {
                // Honest that it can break (decision 88, ADR 0051).
                rows.push(note_row(Text::SettingsYouTubeAdsNote, mtm));
            }
        }
        rows.push(note_row(Text::SettingsBlockingCategoriesNote, mtm));
        rows
    }

    /// The "Filter lists" card: the update buttons with the time of the
    /// last check, the privacy sentence, a row per list (name, maintainer,
    /// licence, version and dates, the last update's result, and its
    /// homepage) and the licence note.
    pub(super) fn filter_list_rows(&self, mtm: MainThreadMarker) -> Vec<Retained<NSView>> {
        let (facts, last_check) = updater::facts();
        let running = updater::is_running();
        let status = if running {
            text(Text::SettingsListsChecking).to_string()
        } else {
            match last_check {
                Some(seconds) => {
                    text(Text::SettingsListsLastCheck).replace("{date}", &date_and_time(seconds))
                }
                None => text(Text::SettingsListsNeverChecked).to_string(),
            }
        };
        let button = |title: Text, action: objc2::runtime::Sel| {
            let (view, button) = self.row_button(text(title), action, mtm);
            button.setEnabled(!running);
            view
        };
        let mut status_row = Row::new(&status);
        if running {
            // While lists download, Cancel stops it (security review L1).
            let (view, cancel) =
                self.row_button(text(Text::DialogCancel), sel!(cancelFilterListUpdate:), mtm);
            cancel.setEnabled(updater::can_cancel());
            status_row = status_row.with_trailing(view);
        } else {
            status_row = status_row
                .with_trailing({
                    let (view, update) = self.row_button(
                        text(Text::SettingsUpdateLists),
                        sel!(updateFilterLists:),
                        mtm,
                    );
                    update.setEnabled(updater::update_lists_has_lists());
                    view
                })
                .with_trailing(button(
                    Text::SettingsUpdateAllLists,
                    sel!(updateAllFilterLists:),
                ));
        }
        let mut rows = vec![status_row.build(CONTENT_WIDTH, mtm)];
        if !updater::update_lists_has_lists() {
            // Only "YouTube ads" is on: it has no list to fetch, so the
            // plain button would fetch nothing (review L6).
            rows.push(note_row(Text::SettingsUpdateListsNothingInUse, mtm));
        }
        rows.push(note_row(Text::SettingsListsPrivacyNote, mtm));
        for fact in &facts {
            let (homepage_button, homepage) = self.row_button(
                text(Text::SettingsListHomepage),
                sel!(openFilterListHomepage:),
                mtm,
            );
            homepage.setIdentifier(Some(&NSString::from_str(fact.list.id)));
            name_row_button(&homepage, Text::SettingsListHomepage, fact.list.name);
            let row = self.item_row(
                fact.list.name,
                Some(&list_subtitle(fact)),
                vec![homepage_button],
                mtm,
            );
            row.setToolTip(Some(&NSString::from_str(fact.list.address)));
            rows.push(row);
        }
        // wong's own YouTube rules have no address and no update of their
        // own; they come with wong releases (ADR 0051).
        rows.push(self.item_row(
            text(Text::ListYouTubeAdsName),
            Some(text(Text::ListUpdatedWithWong)),
            Vec::new(),
            mtm,
        ));
        let any_updated = facts.iter().any(|fact| fact.updated);
        let (bundled_button, bundled) = self.row_button(
            text(Text::SettingsUseBundledLists),
            sel!(useBundledFilterLists:),
            mtm,
        );
        bundled.setEnabled(any_updated && !running);
        rows.push(
            Row::new(text(Text::SettingsListsLicenceNote))
                .with_trailing(bundled_button)
                .build(CONTENT_WIDTH, mtm),
        );
        rows
    }
}

/// What a category's row adds after its description: whether it is being
/// prepared or updated, or why it could not be used.
fn status_text(status: &CategoryStatus) -> Option<String> {
    match status {
        CategoryStatus::Preparing => Some(text(Text::CategoryPreparing).to_string()),
        CategoryStatus::Ready { updating: true } => Some(text(Text::CategoryUpdating).to_string()),
        CategoryStatus::Unavailable(reason) => {
            Some(text(Text::CategoryUnavailable).replace("{reason}", &reason.to_string()))
        }
        CategoryStatus::Ready { updating: false } | CategoryStatus::NotLoaded => None,
    }
}

/// A list's second line: maintainer, licence, version and dates from the
/// header of the copy in use, the bundled copy's date, and how its last
/// update ended.
fn list_subtitle(fact: &ListFacts) -> String {
    let mut parts = vec![
        fact.list.maintainer.to_string(),
        fact.list.licence.to_string(),
    ];
    if let Some(version) = &fact.header.version {
        parts.push(text(Text::ListVersion).replace("{version}", version));
    }
    if let Some(modified) = &fact.header.last_modified {
        parts.push(text(Text::ListModified).replace("{date}", modified));
    }
    if fact.updated {
        parts.push(text(Text::ListUpdatedCopy).to_string());
    }
    if let Some(bundled) = &fact.bundled_date {
        parts.push(text(Text::ListBundled).replace("{date}", bundled));
    }
    let mut subtitle = parts.join(" · ");
    if let Some(result) = &fact.last_result {
        subtitle.push_str(". ");
        subtitle.push_str(&result_text(result));
    }
    subtitle
}

/// How a list's last update ended, in words.
fn result_text(result: &UpdateResult) -> String {
    match result {
        UpdateResult::Updated => text(Text::ListResultUpdated).to_string(),
        UpdateResult::UpToDate => text(Text::ListResultUpToDate).to_string(),
        UpdateResult::NotKept { message } => {
            text(Text::ListResultNotKept).replace("{reason}", message)
        }
        UpdateResult::Refused { reason } => {
            text(Text::ListResultRefused).replace("{reason}", &refusal_text(reason))
        }
    }
}

/// Why an update was refused, in words.
fn refusal_text(refusal: &Refusal) -> String {
    match refusal {
        Refusal::Download { status: None } => text(Text::RefusalNoAnswer).to_string(),
        Refusal::Download {
            status: Some(status),
        } => text(Text::RefusalStatus).replace("{status}", &status.to_string()),
        Refusal::TooLarge { limit } => {
            text(Text::RefusalTooLarge).replace("{size}", &megabytes(*limit))
        }
        Refusal::NotText => text(Text::RefusalNotTextFile).to_string(),
        Refusal::WrongHeader { .. } => text(Text::RefusalWrongHeader).to_string(),
        Refusal::FilterCount { found, bundled } => text(Text::RefusalFilterCount)
            .replace("{found}", &found.to_string())
            .replace("{bundled}", &bundled.to_string()),
        Refusal::TooManyRules { rules } => {
            text(Text::RefusalTooManyRules).replace("{rules}", &rules.to_string())
        }
        Refusal::WholeSiteExceptions { added } => {
            text(Text::RefusalWholeSiteExceptions).replace("{count}", &added.to_string())
        }
        Refusal::Compile { message } => text(Text::RefusalCompile).replace("{message}", message),
    }
}

/// `bytes` as megabytes with one decimal ("6.2 MB").
fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
}

/// A moment (seconds since 1970) as a medium date and short time in the
/// interface language.
fn date_and_time(seconds: u64) -> String {
    let formatter = objc2_foundation::NSDateFormatter::new();
    formatter.setLocale(Some(
        &objc2_foundation::NSLocale::localeWithLocaleIdentifier(&NSString::from_str(
            crate::localization::active_language().code(),
        )),
    ));
    formatter.setDateStyle(objc2_foundation::NSDateFormatterStyle::MediumStyle);
    formatter.setTimeStyle(objc2_foundation::NSDateFormatterStyle::ShortStyle);
    let date = NSDate::dateWithTimeIntervalSince1970(seconds as f64);
    formatter.stringFromDate(&date).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_shown_in_megabytes() {
        assert_eq!(megabytes(6 * 1024 * 1024 + 200 * 1024), "6.2 MB");
    }

    #[test]
    fn every_refusal_has_its_own_words() {
        let refusals = [
            Refusal::Download { status: None },
            Refusal::Download { status: Some(404) },
            Refusal::TooLarge { limit: 1 },
            Refusal::NotText,
            Refusal::WrongHeader { title: None },
            Refusal::FilterCount {
                found: 1,
                bundled: 2,
            },
            Refusal::TooManyRules { rules: 1 },
            Refusal::WholeSiteExceptions { added: 21 },
            Refusal::Compile {
                message: "x".into(),
            },
        ];
        let mut texts: Vec<String> = refusals.iter().map(refusal_text).collect();
        assert!(texts.iter().all(|words| !words.contains('{')));
        texts.sort();
        texts.dedup();
        assert_eq!(texts.len(), refusals.len());
    }
}
