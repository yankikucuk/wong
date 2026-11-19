//! The blocking categories and the filter lists behind them (project
//! decision 87, ADR 0050).
//!
//! Every list wong can use is described here once: where its bundled copy
//! is (`filter-lists/`, compiled into the binary), the one address the
//! user's "Update Lists" button may fetch it from, the title its header
//! must carry, and who maintains it under which licence. Nothing else in
//! wong names a list address, and `scripts/update-filter-lists.sh` uses
//! the same addresses.
//!
//! Adding a category (malicious sites, decision 87/5B, is the planned
//! one) means a [`Category`] variant with its code and lists, its texts
//! in the localization, and a test that it converts; see KNOWN-ISSUES
//! for what that category needs first.
//!
//! One category is not made of filter lists: "YouTube ads" (decision 88,
//! ADR 0051) brings rule lists wong wrote itself in WebKit's own format
//! ([`Category::own_rule_lists`]) and a page script. It has no address,
//! so "Update Lists" never fetches anything for it; it changes only with
//! app releases.
//!
//! Lists that are never offered (decision 87/8A): Acceptable Ads, the
//! anti-circumvention list, AdGuard Base and Tracking Protection, and
//! uBlock Origin's own lists.

use crate::localization::{Language, Text};

/// A group of lists the user turns on or off as one switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    /// EasyList.
    Ads,
    /// EasyPrivacy.
    Trackers,
    /// EasyList Cookie: hides cookie notices (it does not answer them).
    CookieNotices,
    /// Fanboy's Social Blocking List: share buttons and embedded feeds.
    SocialWidgets,
    /// Four of the EasyList annoyance splits: newsletter notices,
    /// notifications, chat widgets and other annoyances.
    Annoyances,
    /// AdGuard Turkish (Safari build): ads on Turkish-language sites.
    Turkish,
    /// wong's own YouTube rules and page script (decision 88, ADR 0051).
    /// Off by default: YouTube changes how it serves ads often, and this
    /// can stop videos from playing until a wong release catches up.
    YouTubeAds,
}

impl Category {
    /// Every category, in the order of the defaults first and then the
    /// optional ones (Settings reorders the optional ones by language,
    /// [`Category::settings_order`]).
    pub const ALL: [Category; 7] = [
        Category::Ads,
        Category::Trackers,
        Category::CookieNotices,
        Category::SocialWidgets,
        Category::Annoyances,
        Category::Turkish,
        Category::YouTubeAds,
    ];

    /// The value stored in the settings and used in rule list
    /// identifiers. Never change one: stored choices and compiled lists
    /// are found by it.
    pub fn code(self) -> &'static str {
        match self {
            Category::Ads => "ads",
            Category::Trackers => "trackers",
            Category::CookieNotices => "cookies",
            Category::SocialWidgets => "social",
            Category::Annoyances => "annoyances",
            Category::Turkish => "turkish",
            Category::YouTubeAds => "youtube",
        }
    }

    /// The category stored as `code`; `None` for a code this build does
    /// not know (a newer build's category), which is then ignored.
    pub fn from_code(code: &str) -> Option<Category> {
        Category::ALL
            .into_iter()
            .find(|category| category.code() == code)
    }

    /// Whether a new install has the category on (decision 87/2A): ads
    /// and trackers, which is what wong blocked before categories.
    pub fn is_on_by_default(self) -> bool {
        matches!(self, Category::Ads | Category::Trackers)
    }

    /// The categories on in a new install, and for anyone who never
    /// changed a category switch.
    pub fn defaults() -> Vec<Category> {
        Category::ALL
            .into_iter()
            .filter(|category| category.is_on_by_default())
            .collect()
    }

    /// The filter lists the category is made of, in the order they are
    /// read; none for a category of [`Category::own_rule_lists`].
    pub fn lists(self) -> Vec<&'static FilterList> {
        LISTS.iter().filter(|list| list.category == self).collect()
    }

    /// The WebKit rule lists wong wrote itself for the category, used as
    /// they are instead of converting filter lists: the network list
    /// first, then the element hiding list. Empty for every category made
    /// of filter lists. These change only with app releases.
    pub fn own_rule_lists(self) -> &'static [&'static str] {
        match self {
            Category::YouTubeAds => &[
                super::youtube_ads::NETWORK_RULES,
                super::youtube_ads::HIDING_RULES,
            ],
            _ => &[],
        }
    }

    /// The category's name in the interface.
    pub fn name(self) -> Text {
        match self {
            Category::Ads => Text::CategoryAds,
            Category::Trackers => Text::CategoryTrackers,
            Category::CookieNotices => Text::CategoryCookieNotices,
            Category::SocialWidgets => Text::CategorySocialWidgets,
            Category::Annoyances => Text::CategoryAnnoyances,
            Category::Turkish => Text::CategoryTurkish,
            Category::YouTubeAds => Text::CategoryYouTubeAds,
        }
    }

    /// The one line Settings shows under the category's switch.
    pub fn note(self) -> Text {
        match self {
            Category::Ads => Text::CategoryAdsNote,
            Category::Trackers => Text::CategoryTrackersNote,
            Category::CookieNotices => Text::CategoryCookieNoticesNote,
            Category::SocialWidgets => Text::CategorySocialWidgetsNote,
            Category::Annoyances => Text::CategoryAnnoyancesNote,
            Category::Turkish => Text::CategoryTurkishNote,
            Category::YouTubeAds => Text::CategoryYouTubeAdsNote,
        }
    }

    /// The order Settings lists the categories in for `language`: the
    /// default ones first, then the optional ones, with the Turkish list
    /// first among those when the interface is Turkish (decision 87/4B).
    pub fn settings_order(language: Language) -> Vec<Category> {
        let mut order: Vec<Category> = Category::ALL.to_vec();
        if language == Language::Turkish {
            order.retain(|category| *category != Category::Turkish);
            let first_optional = order
                .iter()
                .position(|category| !category.is_on_by_default())
                .unwrap_or(order.len());
            order.insert(first_optional, Category::Turkish);
        }
        order
    }
}

/// The categories that are on, from the stored setting: category codes
/// separated by commas, in [`Category::ALL`] order. Nothing stored means
/// the user never changed a category, which includes everyone who used
/// wong before categories existed: they get the defaults, ads and
/// trackers, which is exactly what wong blocked before (ADR 0050,
/// "Migration"). An empty value means every category is off; codes this
/// build does not know are left out.
pub fn categories_from_stored(stored: Option<&str>) -> Vec<Category> {
    let Some(stored) = stored else {
        return Category::defaults();
    };
    let codes: Vec<&str> = stored.split(',').map(str::trim).collect();
    Category::ALL
        .into_iter()
        .filter(|category| codes.contains(&category.code()))
        .collect()
}

/// The stored form of `categories` (see [`categories_from_stored`]).
pub fn stored_categories(categories: &[Category]) -> String {
    Category::ALL
        .into_iter()
        .filter(|category| categories.contains(category))
        .map(Category::code)
        .collect::<Vec<_>>()
        .join(",")
}

/// One filter list wong bundles and may update.
#[derive(Debug)]
pub struct FilterList {
    /// Short stable name: the bundled file is `filter-lists/<id>.txt` and
    /// an updated copy `<id>.txt` in the update folder (`list_store`).
    pub id: &'static str,
    /// The category the list belongs to.
    pub category: Category,
    /// The name Settings shows.
    pub name: &'static str,
    /// The `! Title:` line every copy must carry (checked before an
    /// update replaces the list, and by a test for the bundled copy).
    pub title: &'static str,
    /// The only address the list is ever fetched from, by the user's
    /// "Update Lists" button and by `scripts/update-filter-lists.sh`.
    pub address: &'static str,
    /// Who maintains the list.
    pub maintainer: &'static str,
    /// The licence as its maintainers state it (both statements where
    /// they differ; `filter-lists/README.md` has the details).
    pub licence: &'static str,
    /// Where to read about the list.
    pub homepage: &'static str,
    /// The copy shipped inside the app.
    pub bundled: &'static str,
}

/// The licence statement of the EasyList project's licence page.
const EASYLIST_LICENCE: &str = "GPL-3.0 or CC BY-SA 3.0";
/// EasyList Cookie's header says CC BY 3.0, while the EasyList licence
/// page covers the whole project; both are recorded. It is the only
/// bundled list whose header says so: Fanboy's Social list and the
/// EasyList splits point to the EasyList licence page.
const COOKIE_LICENCE: &str = "CC BY 3.0 (header); GPL-3.0 or CC BY-SA 3.0 (EasyList)";
const EASYLIST_AUTHORS: &str = "The EasyList authors";
const EASYLIST_HOME: &str = "https://easylist.to/";

/// Every list, grouped by category in [`Category::ALL`] order.
pub static LISTS: [FilterList; 9] = [
    FilterList {
        id: "easylist",
        category: Category::Ads,
        name: "EasyList",
        title: "EasyList",
        address: "https://easylist.to/easylist/easylist.txt",
        maintainer: EASYLIST_AUTHORS,
        licence: EASYLIST_LICENCE,
        homepage: EASYLIST_HOME,
        bundled: include_str!("../../../filter-lists/easylist.txt"),
    },
    FilterList {
        id: "easyprivacy",
        category: Category::Trackers,
        name: "EasyPrivacy",
        title: "EasyPrivacy",
        address: "https://easylist.to/easylist/easyprivacy.txt",
        maintainer: EASYLIST_AUTHORS,
        licence: EASYLIST_LICENCE,
        homepage: EASYLIST_HOME,
        bundled: include_str!("../../../filter-lists/easyprivacy.txt"),
    },
    FilterList {
        id: "easylist-cookie",
        category: Category::CookieNotices,
        name: "EasyList Cookie",
        title: "Easylist Cookie List",
        address: "https://secure.fanboy.co.nz/fanboy-cookiemonster.txt",
        maintainer: EASYLIST_AUTHORS,
        licence: COOKIE_LICENCE,
        homepage: EASYLIST_HOME,
        bundled: include_str!("../../../filter-lists/easylist-cookie.txt"),
    },
    FilterList {
        id: "fanboy-social",
        category: Category::SocialWidgets,
        name: "Fanboy's Social Blocking List",
        title: "Fanboy's Social Blocking List",
        address: "https://easylist.to/easylist/fanboy-social.txt",
        maintainer: EASYLIST_AUTHORS,
        licence: EASYLIST_LICENCE,
        homepage: EASYLIST_HOME,
        bundled: include_str!("../../../filter-lists/fanboy-social.txt"),
    },
    FilterList {
        id: "easylist-newsletters",
        category: Category::Annoyances,
        name: "EasyList Newsletter Notices",
        title: "EasyList – Newsletter Notices",
        address: "https://ublockorigin.github.io/uAssets/thirdparties/easylist-newsletters.txt",
        maintainer: EASYLIST_AUTHORS,
        licence: EASYLIST_LICENCE,
        homepage: EASYLIST_HOME,
        bundled: include_str!("../../../filter-lists/easylist-newsletters.txt"),
    },
    FilterList {
        id: "easylist-notifications",
        category: Category::Annoyances,
        name: "EasyList Notifications",
        title: "EasyList – Notifications",
        address: "https://ublockorigin.github.io/uAssets/thirdparties/easylist-notifications.txt",
        maintainer: EASYLIST_AUTHORS,
        licence: EASYLIST_LICENCE,
        homepage: EASYLIST_HOME,
        bundled: include_str!("../../../filter-lists/easylist-notifications.txt"),
    },
    FilterList {
        id: "easylist-chat",
        category: Category::Annoyances,
        name: "EasyList Chat Widgets",
        title: "EasyList – Chat Widgets",
        address: "https://ublockorigin.github.io/uAssets/thirdparties/easylist-chat.txt",
        maintainer: EASYLIST_AUTHORS,
        licence: EASYLIST_LICENCE,
        homepage: EASYLIST_HOME,
        bundled: include_str!("../../../filter-lists/easylist-chat.txt"),
    },
    FilterList {
        id: "easylist-annoyances",
        category: Category::Annoyances,
        name: "EasyList Other Annoyances",
        title: "EasyList – Annoyances",
        address: "https://ublockorigin.github.io/uAssets/thirdparties/easylist-annoyances.txt",
        maintainer: EASYLIST_AUTHORS,
        licence: EASYLIST_LICENCE,
        homepage: EASYLIST_HOME,
        bundled: include_str!("../../../filter-lists/easylist-annoyances.txt"),
    },
    FilterList {
        id: "adguard-turkish",
        category: Category::Turkish,
        name: "AdGuard Turkish",
        title: "AdGuard Turkish filter",
        address: "https://filters.adtidy.org/extension/safari/filters/13.txt",
        maintainer: "AdGuard",
        licence: "GPL-3.0",
        homepage: "https://github.com/AdguardTeam/AdGuardFilters",
        bundled: include_str!("../../../filter-lists/adguard-turkish.txt"),
    },
];

/// The list with `id`.
pub fn list(id: &str) -> Option<&'static FilterList> {
    LISTS.iter().find(|list| list.id == id)
}

/// What a list's header says about this copy of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListHeader {
    /// `! Title:`.
    pub title: Option<String>,
    /// `! Version:`.
    pub version: Option<String>,
    /// `! Last modified:` (EasyList) or `! TimeUpdated:` (AdGuard), as
    /// written.
    pub last_modified: Option<String>,
}

/// How many lines at the top of a list are read as its header. The
/// headers of every bundled list end well before this.
const HEADER_LINES: usize = 40;

impl ListHeader {
    /// Reads the comment lines at the top of `list`.
    pub fn parse(list: &str) -> ListHeader {
        let mut header = ListHeader::default();
        for line in list.lines().take(HEADER_LINES) {
            let Some(comment) = line.strip_prefix('!') else {
                continue;
            };
            let Some((name, value)) = comment.split_once(':') else {
                continue;
            };
            let value = Some(value.trim().to_string()).filter(|value| !value.is_empty());
            match name.trim().to_ascii_lowercase().as_str() {
                "title" => header.title = header.title.take().or(value),
                "version" => header.version = header.version.take().or(value),
                "last modified" | "timeupdated" => {
                    header.last_modified = header.last_modified.take().or(value)
                }
                _ => {}
            }
        }
        header
    }

    /// Whether this copy is newer than `other` by its header: by
    /// `Version` when both carry one, otherwise by the last-modified
    /// date. A copy whose age cannot be told is not newer, so the
    /// bundled copy wins when in doubt (security review M2).
    pub fn is_newer_than(&self, other: &ListHeader) -> bool {
        if let (Some(mine), Some(theirs)) = (&self.version, &other.version)
            && let (Some(mine), Some(theirs)) = (version_parts(mine), version_parts(theirs))
        {
            return mine > theirs;
        }
        match (
            self.last_modified.as_deref().and_then(moment),
            other.last_modified.as_deref().and_then(moment),
        ) {
            (Some(mine), Some(theirs)) => mine > theirs,
            _ => false,
        }
    }
}

/// `202611190918` or `2.0.70.2` as numbers to compare part by part.
fn version_parts(version: &str) -> Option<Vec<u64>> {
    version.split('.').map(|part| part.parse().ok()).collect()
}

/// A header date as (year, month, day, hour, minute, second), in the
/// forms the bundled lists use: `19 Nov 2026 09:18 UTC`,
/// `Thu, 19 Nov 2026 02:49:41 +0000`, `2026-11-18 20:50 UTC` and
/// `2026-11-19T03:10:07+00:00`. The zone is ignored: every list writes
/// UTC.
fn moment(date: &str) -> Option<(u64, u64, u64, u64, u64, u64)> {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    // The `T` of the ISO form separates the date from the time.
    let date = date.replace('T', " ");
    let tokens: Vec<&str> = date
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|token| !token.is_empty())
        .collect();
    let month_name = tokens.iter().find_map(|token| {
        let prefix = token.get(..3)?.to_ascii_lowercase();
        MONTHS
            .iter()
            .position(|month| *month == prefix)
            .map(|index| index as u64 + 1)
    });
    let numbers: Vec<u64> = tokens
        .iter()
        .filter_map(|token| token.parse().ok())
        .collect();
    let year_at = numbers.iter().position(|number| *number >= 1000)?;
    let year = numbers[year_at];
    let (month, day, time) = match month_name {
        // `19 Nov 2026 09:18`: the day comes before the year.
        Some(month) => (
            month,
            *numbers.get(year_at.checked_sub(1)?)?,
            &numbers[year_at + 1..],
        ),
        // `2026-11-18 20:50`: month and day follow the year.
        None => (
            *numbers.get(year_at + 1)?,
            *numbers.get(year_at + 2)?,
            numbers.get(year_at + 3..).unwrap_or(&[]),
        ),
    };
    let part = |index: usize| time.get(index).copied().unwrap_or(0);
    Some((year, month, day, part(0), part(1), part(2)))
}

/// How many filters `list` has: lines that are neither empty, comments
/// (`!`) nor the `[Adblock Plus …]` line.
pub fn filter_count(list: &str) -> usize {
    list.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('!') && !line.starts_with('['))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_category_has_lists_and_every_list_a_category() {
        for category in Category::ALL {
            // Filter lists or its own rule lists, never both or neither.
            assert_ne!(
                category.lists().is_empty(),
                category.own_rule_lists().is_empty(),
                "{category:?}"
            );
            assert_eq!(Category::from_code(category.code()), Some(category));
        }
        assert_eq!(Category::YouTubeAds.own_rule_lists().len(), 2);
        let listed: usize = Category::ALL.iter().map(|c| c.lists().len()).sum();
        assert_eq!(listed, LISTS.len());
        assert_eq!(Category::from_code("malware"), None);
    }

    #[test]
    fn only_ads_and_trackers_are_on_by_default() {
        assert_eq!(
            Category::defaults(),
            vec![Category::Ads, Category::Trackers]
        );
    }

    /// "YouTube ads" is off in a new install, and stays off for anyone
    /// whose choice was stored before it existed (decision 88): a stored
    /// value lists only the categories that were on.
    #[test]
    fn youtube_ads_is_off_unless_turned_on() {
        assert!(!Category::YouTubeAds.is_on_by_default());
        assert!(!categories_from_stored(None).contains(&Category::YouTubeAds));
        for stored in [
            "",
            "ads,trackers",
            "ads,trackers,cookies,social,annoyances,turkish",
        ] {
            assert!(
                !categories_from_stored(Some(stored)).contains(&Category::YouTubeAds),
                "{stored}"
            );
        }
        assert_eq!(
            categories_from_stored(Some("ads,youtube")),
            vec![Category::Ads, Category::YouTubeAds]
        );
        assert_eq!(Category::from_code("youtube"), Some(Category::YouTubeAds));
    }

    /// Someone who used wong before categories has no stored choice and
    /// keeps blocking exactly ads and trackers.
    #[test]
    fn existing_users_keep_ads_and_trackers() {
        assert_eq!(
            categories_from_stored(None),
            vec![Category::Ads, Category::Trackers]
        );
        assert_eq!(categories_from_stored(Some("")), vec![]);
        assert_eq!(
            categories_from_stored(Some("turkish, cookies,unknown")),
            vec![Category::CookieNotices, Category::Turkish]
        );
        let chosen = [Category::Turkish, Category::Ads];
        assert_eq!(stored_categories(&chosen), "ads,turkish");
        assert_eq!(
            categories_from_stored(Some(&stored_categories(&chosen))),
            vec![Category::Ads, Category::Turkish]
        );
    }

    #[test]
    fn turkish_comes_first_among_the_optional_categories_in_turkish() {
        assert_eq!(
            Category::settings_order(Language::Turkish),
            vec![
                Category::Ads,
                Category::Trackers,
                Category::Turkish,
                Category::CookieNotices,
                Category::SocialWidgets,
                Category::Annoyances,
                Category::YouTubeAds,
            ]
        );
        assert_eq!(
            Category::settings_order(Language::English),
            Category::ALL.to_vec()
        );
    }

    /// Every list comes from one fixed https address, and the bundled copy
    /// is the list it claims to be (a refresh that brought another list
    /// fails here).
    #[test]
    fn bundled_lists_carry_their_titles_and_fixed_https_addresses() {
        let mut ids: Vec<&str> = LISTS.iter().map(|list| list.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), LISTS.len());
        for list in &LISTS {
            assert!(list.address.starts_with("https://"), "{}", list.id);
            let header = ListHeader::parse(list.bundled);
            assert_eq!(header.title.as_deref(), Some(list.title), "{}", list.id);
            assert!(header.last_modified.is_some(), "{}", list.id);
            assert!(filter_count(list.bundled) > 100, "{}", list.id);
        }
    }

    /// Security review M2: a stored update older than a newer release's
    /// bundled copy must not win over it.
    #[test]
    fn copies_are_ordered_by_version_then_date() {
        let header = |version: Option<&str>, modified: Option<&str>| ListHeader {
            title: None,
            version: version.map(str::to_string),
            last_modified: modified.map(str::to_string),
        };
        let older = header(Some("202611190918"), Some("19 Nov 2026 09:18 UTC"));
        let newer = header(Some("202611230100"), Some("23 Nov 2026 01:00 UTC"));
        assert!(newer.is_newer_than(&older));
        assert!(!older.is_newer_than(&newer));
        assert!(!older.is_newer_than(&older));
        assert!(header(Some("2.0.71.0"), None).is_newer_than(&header(Some("2.0.70.2"), None)));
        assert!(header(Some("2.0.100.0"), None).is_newer_than(&header(Some("2.0.99.9"), None)));
        for (later, earlier) in [
            (
                "Thu, 19 Nov 2026 02:49:41 +0000",
                "Fri, 13 Nov 2026 20:03:01 +0000",
            ),
            ("2026-11-19 20:50 UTC", "2026-11-18 20:50 UTC"),
            ("2026-11-19T03:10:07+00:00", "2026-11-19T03:10:06+00:00"),
            ("1 Dec 2026 00:00 UTC", "30 Nov 2026 23:59 UTC"),
        ] {
            assert!(
                header(None, Some(later)).is_newer_than(&header(None, Some(earlier))),
                "{later} after {earlier}"
            );
            assert!(!header(None, Some(earlier)).is_newer_than(&header(None, Some(later))));
        }
        // Undated copies are never taken for newer.
        assert!(!header(None, None).is_newer_than(&older));
        assert!(!header(None, Some("soon")).is_newer_than(&header(None, Some("19 Nov 2026"))));
        // Every bundled list has a date wong can read.
        for list in &LISTS {
            assert!(
                ListHeader::parse(list.bundled)
                    .last_modified
                    .as_deref()
                    .and_then(moment)
                    .is_some(),
                "{}",
                list.id
            );
        }
    }

    /// Security review L7: the licence shown is the one the bundled
    /// copy's header points to.
    #[test]
    fn licences_follow_the_bundled_headers() {
        for list in &LISTS {
            let header: String = list
                .bundled
                .lines()
                .take(HEADER_LINES)
                .filter(|line| line.starts_with("! Licen"))
                .collect();
            if header.contains("creativecommons.org/licenses/by/3.0") {
                assert_eq!(list.licence, COOKIE_LICENCE, "{}", list.id);
            } else if header.contains("easylist.to/pages/licence") {
                assert_eq!(list.licence, EASYLIST_LICENCE, "{}", list.id);
            } else {
                assert_eq!(list.id, "adguard-turkish");
                assert_eq!(list.licence, "GPL-3.0");
            }
        }
    }

    #[test]
    fn headers_are_read_in_both_styles() {
        let easylist = "[Adblock Plus 2.0]\n! Version: 202611190918\n! Title: EasyList\n! Last modified: 19 Nov 2026 09:18 UTC\n||ads.example^";
        assert_eq!(
            ListHeader::parse(easylist),
            ListHeader {
                title: Some("EasyList".into()),
                version: Some("202611190918".into()),
                last_modified: Some("19 Nov 2026 09:18 UTC".into()),
            }
        );
        let adguard = "! Checksum: x\n! Title: AdGuard Turkish filter\n! Version: 2.0.70.2\n! TimeUpdated: 2026-11-19T03:10:07+00:00\n";
        let header = ListHeader::parse(adguard);
        assert_eq!(header.title.as_deref(), Some("AdGuard Turkish filter"));
        assert_eq!(
            header.last_modified.as_deref(),
            Some("2026-11-19T03:10:07+00:00")
        );
        assert_eq!(filter_count(easylist), 1);
    }
}
