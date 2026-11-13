//! User preferences, stored in `NSUserDefaults` (the standard macOS
//! preferences store, kept on this Mac only).
//!
//! Values are stored as short strings so they stay readable with
//! `defaults read` and survive enum reordering.

use objc2::rc::Retained;
use objc2_foundation::{NSArray, NSDictionary, NSLocale, NSString, NSUserDefaults};

use crate::localization::Language;

const TAB_LAYOUT_KEY: &str = "TabLayout";
const LANGUAGE_KEY: &str = "Language";
const PROTECTION_DISABLED_SITES_KEY: &str = "ProtectionDisabledSites";
const HISTORY_RETENTION_KEY: &str = "HistoryRetention";
const PROTECTION_ENABLED_KEY: &str = "ProtectionEnabled";
const PAGE_ZOOM_KEY: &str = "PageZoom";

/// How long visits stay in the history (project decisions 16 and 23).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryRetention {
    Days(i64),
    Forever,
}

impl HistoryRetention {
    /// The choices the settings window offers, shortest first.
    pub const CHOICES: [HistoryRetention; 5] = [
        HistoryRetention::Days(1),
        HistoryRetention::Days(7),
        HistoryRetention::Days(30),
        HistoryRetention::Days(365),
        HistoryRetention::Forever,
    ];

    fn code(self) -> String {
        match self {
            HistoryRetention::Days(days) => days.to_string(),
            HistoryRetention::Forever => "forever".to_string(),
        }
    }

    fn from_code(code: &str) -> Option<HistoryRetention> {
        match code {
            "forever" => Some(HistoryRetention::Forever),
            days => days
                .parse()
                .ok()
                .filter(|days| *days > 0)
                .map(HistoryRetention::Days),
        }
    }
}

/// Where a window shows its tabs (decision 6 in the project rules).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabLayout {
    /// A horizontal tab strip under the toolbar, like Safari and Chrome.
    Top,
    /// A vertical list in a collapsible sidebar.
    Sidebar,
}

impl TabLayout {
    fn code(self) -> &'static str {
        match self {
            TabLayout::Top => "top",
            TabLayout::Sidebar => "sidebar",
        }
    }

    fn from_code(code: &str) -> Option<TabLayout> {
        match code {
            "top" => Some(TabLayout::Top),
            "sidebar" => Some(TabLayout::Sidebar),
            _ => None,
        }
    }
}

/// Which language the interface uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LanguagePreference {
    /// Follow the macOS language list (the default).
    System,
    Fixed(Language),
}

/// The saved tab layout. Classic top tabs until the user picks otherwise.
pub fn tab_layout() -> TabLayout {
    read_string(TAB_LAYOUT_KEY)
        .and_then(|code| TabLayout::from_code(&code))
        .unwrap_or(TabLayout::Top)
}

pub fn set_tab_layout(layout: TabLayout) {
    write_string(TAB_LAYOUT_KEY, Some(layout.code()));
}

pub fn language_preference() -> LanguagePreference {
    read_string(LANGUAGE_KEY)
        .and_then(|code| Language::from_code(&code))
        .map_or(LanguagePreference::System, LanguagePreference::Fixed)
}

pub fn set_language_preference(preference: LanguagePreference) {
    match preference {
        LanguagePreference::System => write_string(LANGUAGE_KEY, None),
        LanguagePreference::Fixed(language) => write_string(LANGUAGE_KEY, Some(language.code())),
    }
}

/// The language the interface should use right now: the fixed choice, or
/// the first supported one from the macOS language list.
pub fn resolved_language() -> Language {
    match language_preference() {
        LanguagePreference::Fixed(language) => language,
        LanguagePreference::System => {
            let preferred: Vec<String> = NSLocale::preferredLanguages()
                .iter()
                .map(|tag| tag.to_string())
                .collect();
            Language::from_system_preferences(preferred.iter().map(String::as_str))
        }
    }
}

/// The saved history retention; 30 days until the user picks otherwise.
pub fn history_retention() -> HistoryRetention {
    read_string(HISTORY_RETENTION_KEY)
        .and_then(|code| HistoryRetention::from_code(&code))
        .unwrap_or(HistoryRetention::Days(30))
}

pub fn set_history_retention(retention: HistoryRetention) {
    write_string(HISTORY_RETENTION_KEY, Some(&retention.code()));
}

/// Whether tracker and ad blocking is on (decision 28). On unless the user
/// turned it off in Settings: privacy first.
pub fn protection_enabled() -> bool {
    read_string(PROTECTION_ENABLED_KEY).is_none_or(|value| value != "off")
}

pub fn set_protection_enabled(enabled: bool) {
    write_string(
        PROTECTION_ENABLED_KEY,
        Some(if enabled { "on" } else { "off" }),
    );
}

/// The zoom level saved for `site`, if the user changed it there.
pub fn page_zoom(site: &str) -> Option<f64> {
    let saved = NSUserDefaults::standardUserDefaults()
        .dictionaryForKey(&NSString::from_str(PAGE_ZOOM_KEY))?;
    let value = saved.objectForKey(&NSString::from_str(site))?;
    let value = value.downcast_ref::<NSString>()?.to_string();
    value.parse().ok()
}

/// Saves `level` for `site`; actual size removes the entry.
pub fn set_page_zoom(site: &str, level: f64) {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str(PAGE_ZOOM_KEY);
    let mut entries: Vec<(String, String)> = defaults
        .dictionaryForKey(&key)
        .map(|saved| {
            saved
                .allKeys()
                .iter()
                .filter_map(|name| {
                    let value = saved.objectForKey(&name)?;
                    let value = value.downcast_ref::<NSString>()?.to_string();
                    Some((name.to_string(), value))
                })
                .collect()
        })
        .unwrap_or_default();
    entries.retain(|(name, _)| name != site);
    if (level - crate::zoom::ACTUAL_SIZE).abs() > f64::EPSILON {
        entries.push((site.to_string(), format!("{level}")));
    }
    let names: Vec<Retained<NSString>> = entries
        .iter()
        .map(|(name, _)| NSString::from_str(name))
        .collect();
    let values: Vec<Retained<NSString>> = entries
        .iter()
        .map(|(_, value)| NSString::from_str(value))
        .collect();
    let name_references: Vec<&NSString> = names.iter().map(|name| &**name).collect();
    let dictionary = NSDictionary::from_retained_objects(&name_references, &values);
    unsafe { defaults.setObject_forKey(Some(&dictionary), &key) };
}

/// Whether the user turned tracker and ad blocking off for `site` (a key
/// from `content_blocking::site_key`).
pub fn is_protection_disabled_for(site: &str) -> bool {
    protection_disabled_sites()
        .iter()
        .any(|entry| entry == site)
}

/// Turns blocking off (`disabled = true`) or back on for `site`.
pub fn set_protection_disabled_for(site: &str, disabled: bool) {
    let mut sites = protection_disabled_sites();
    sites.retain(|entry| entry != site);
    if disabled {
        sites.push(site.to_string());
        sites.sort();
    }
    let values: Vec<_> = sites.iter().map(|site| NSString::from_str(site)).collect();
    let array = NSArray::from_retained_slice(&values);
    unsafe {
        NSUserDefaults::standardUserDefaults().setObject_forKey(
            Some(&array),
            &NSString::from_str(PROTECTION_DISABLED_SITES_KEY),
        );
    }
}

/// Sites with tracker and ad blocking turned off, sorted.
pub fn protection_disabled_sites() -> Vec<String> {
    NSUserDefaults::standardUserDefaults()
        .stringArrayForKey(&NSString::from_str(PROTECTION_DISABLED_SITES_KEY))
        .map(|sites| sites.iter().map(|site| site.to_string()).collect())
        .unwrap_or_default()
}

fn read_string(key: &str) -> Option<String> {
    NSUserDefaults::standardUserDefaults()
        .stringForKey(&NSString::from_str(key))
        .map(|value| value.to_string())
}

/// Writes `value`, or removes the key when `value` is `None`.
fn write_string(key: &str, value: Option<&str>) {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str(key);
    match value {
        Some(value) => unsafe { defaults.setObject_forKey(Some(&NSString::from_str(value)), &key) },
        None => defaults.removeObjectForKey(&key),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_retention_codes_round_trip() {
        for choice in HistoryRetention::CHOICES {
            assert_eq!(HistoryRetention::from_code(&choice.code()), Some(choice));
        }
        assert_eq!(HistoryRetention::from_code("0"), None);
        assert_eq!(HistoryRetention::from_code("soon"), None);
    }
}
