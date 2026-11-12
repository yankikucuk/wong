//! User preferences, stored in `NSUserDefaults` (the standard macOS
//! preferences store, kept on this Mac only).
//!
//! Values are stored as short strings so they stay readable with
//! `defaults read` and survive enum reordering.

use objc2_foundation::{NSArray, NSLocale, NSString, NSUserDefaults};

use crate::localization::Language;

const TAB_LAYOUT_KEY: &str = "TabLayout";
const LANGUAGE_KEY: &str = "Language";
const PROTECTION_DISABLED_SITES_KEY: &str = "ProtectionDisabledSites";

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

fn protection_disabled_sites() -> Vec<String> {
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
