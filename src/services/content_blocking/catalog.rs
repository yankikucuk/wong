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
}

impl Category {
    /// Every category, in the order of the defaults first and then the
    /// optional ones (Settings reorders the optional ones by language,
    /// [`Category::settings_order`]).
    pub const ALL: [Category; 6] = [
        Category::Ads,
        Category::Trackers,
        Category::CookieNotices,
        Category::SocialWidgets,
        Category::Annoyances,
        Category::Turkish,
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

    /// The lists the category is made of, in the order they are read.
    pub fn lists(self) -> Vec<&'static FilterList> {
        LISTS.iter().filter(|list| list.category == self).collect()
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
/// Lists whose Fanboy-hosted header says CC BY 3.0 while the EasyList
/// licence page covers the project (both are recorded).
const FANBOY_LICENCE: &str = "CC BY 3.0 (Fanboy); GPL-3.0 or CC BY-SA 3.0 (EasyList)";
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
        licence: FANBOY_LICENCE,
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
        licence: FANBOY_LICENCE,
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
        licence: FANBOY_LICENCE,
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
        licence: FANBOY_LICENCE,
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
            assert!(!category.lists().is_empty(), "{category:?}");
            assert_eq!(Category::from_code(category.code()), Some(category));
        }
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
