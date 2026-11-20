//! The search engines the address field can use (project decisions 7 and
//! 32, 8e). DuckDuckGo stays the default; the others are privacy-minded
//! alternatives the user can pick in Settings > General.
//!
//! The user can add engines of their own (decision 57, ADR 0036 "Custom
//! search engines"): a name and an address with `%s` where the words go.
//! A custom engine can be the default. [`validated_address`] is the gate
//! every added engine, and every search shortcut (`search_shortcuts`),
//! passes: https only, exactly one `%s`, and not in the host, so typed
//! words can never choose which server they are sent to.
//!
//! Engines once had an optional keyword (`<keyword> <words>`). Search
//! shortcuts replaced it (decision 60d, ADR 0039): the keywords stored
//! before are read once by [`legacy_keywords`] and become shortcuts.
//! [`SearchEngines::plan`] looks for a shortcut first (`!w rust`), then
//! falls back to the default engine.
//!
//! wong never contacts an engine by itself: no suggestions, no icons.
//! An engine's address is only ever loaded in a tab, when the user
//! searches with it.
//!
//! Pure Rust and tested; `settings` stores the default by its code and
//! the custom engines as JSON.

use serde::{Deserialize, Serialize};

use crate::model::search_shortcuts::{SearchShortcut, find_bang};

/// A search engine wong can send typed text to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchEngine {
    DuckDuckGo,
    Startpage,
    BraveSearch,
    Kagi,
    Ecosia,
}

impl SearchEngine {
    /// In the order the Settings pop-up lists them.
    pub const ALL: [SearchEngine; 5] = [
        SearchEngine::DuckDuckGo,
        SearchEngine::Startpage,
        SearchEngine::BraveSearch,
        SearchEngine::Kagi,
        SearchEngine::Ecosia,
    ];

    /// The engine of a fresh install (decision 7).
    pub const DEFAULT: SearchEngine = SearchEngine::DuckDuckGo;

    /// The engine's name as shown in Settings (brand names, not translated).
    pub fn name(self) -> &'static str {
        match self {
            SearchEngine::DuckDuckGo => "DuckDuckGo",
            SearchEngine::Startpage => "Startpage",
            SearchEngine::BraveSearch => "Brave Search",
            SearchEngine::Kagi => "Kagi",
            SearchEngine::Ecosia => "Ecosia",
        }
    }

    /// Stored in the settings.
    pub fn code(self) -> &'static str {
        match self {
            SearchEngine::DuckDuckGo => "duckduckgo",
            SearchEngine::Startpage => "startpage",
            SearchEngine::BraveSearch => "brave",
            SearchEngine::Kagi => "kagi",
            SearchEngine::Ecosia => "ecosia",
        }
    }

    /// The built-in engine stored as `code`; `None` for a code this build
    /// does not ship (`SearchEngines::set_default` then changes nothing).
    pub fn from_code(code: &str) -> Option<SearchEngine> {
        SearchEngine::ALL
            .into_iter()
            .find(|engine| engine.code() == code)
    }

    /// The results page address with the query appended (already encoded).
    fn url_prefix(self) -> &'static str {
        match self {
            SearchEngine::DuckDuckGo => "https://duckduckgo.com/?q=",
            SearchEngine::Startpage => "https://www.startpage.com/do/search?q=",
            SearchEngine::BraveSearch => "https://search.brave.com/search?q=",
            SearchEngine::Kagi => "https://kagi.com/search?q=",
            SearchEngine::Ecosia => "https://www.ecosia.org/search?q=",
        }
    }

    /// The results page for `query`.
    pub fn search_url(self, query: &str) -> String {
        format!("{}{}", self.url_prefix(), percent_encode(query))
    }
}

/// Percent-encodes everything except RFC 3986 unreserved characters, so the
/// query survives as a single `q` parameter value (or a path segment).
/// Search shortcuts encode the same way.
pub(crate) fn percent_encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len() * 3);
    for byte in text.bytes() {
        let is_unreserved =
            byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if is_unreserved {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// Where the search words go in a custom engine's address.
pub const PLACEHOLDER: &str = "%s";

/// Before a custom engine's name in the stored default (`custom:Name`).
const CUSTOM_CODE_PREFIX: &str = "custom:";

/// The longest name and address a custom engine may have.
pub(crate) const NAME_LIMIT: usize = 40;
const ADDRESS_LIMIT: usize = 2000;

/// A search engine the user added.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomEngine {
    /// How the engine is called in Settings and in the address field.
    pub name: String,
    /// An https address with one [`PLACEHOLDER`] after its host.
    pub address: String,
}

impl CustomEngine {
    /// The results page for `query`.
    pub fn search_url(&self, query: &str) -> String {
        self.address
            .replacen(PLACEHOLDER, &percent_encode(query), 1)
    }
}

/// Why an engine cannot be added.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineProblem {
    /// No name, a name that is too long or one with control characters.
    NameMissing,
    /// A built-in or added engine already has the name.
    NameTaken,
    /// The address does not start with `https://`.
    AddressNotHttps,
    /// The address has no host, or has spaces or control characters, or
    /// is too long.
    AddressMalformed,
    /// The address has no `%s`.
    PlaceholderMissing,
    /// The address has more than one `%s`.
    PlaceholderRepeated,
    /// The `%s` is in the host (or before it), where the typed words
    /// would choose the server.
    PlaceholderInHost,
}

/// Whether `name` can name an engine or a shortcut: not empty, at most
/// [`NAME_LIMIT`] characters, no control characters. Expects it trimmed.
pub(crate) fn is_usable_name(name: &str) -> bool {
    !name.is_empty() && name.chars().count() <= NAME_LIMIT && !name.chars().any(char::is_control)
}

/// Checks a custom engine as typed in Settings and returns it cleaned
/// up (trimmed). `existing` are the engines already added.
pub fn validated(
    name: &str,
    address: &str,
    existing: &[CustomEngine],
) -> Result<CustomEngine, EngineProblem> {
    let name = name.trim();
    if !is_usable_name(name) {
        return Err(EngineProblem::NameMissing);
    }
    let same_name = |other: &str| other.to_lowercase() == name.to_lowercase();
    if SearchEngine::ALL
        .iter()
        .any(|engine| same_name(engine.name()))
        || existing.iter().any(|engine| same_name(&engine.name))
    {
        return Err(EngineProblem::NameTaken);
    }
    Ok(CustomEngine {
        name: name.to_string(),
        address: validated_address(address)?,
    })
}

/// Checks an address template typed for an engine or a search shortcut
/// and returns it trimmed, with its scheme in lower case: https only, a
/// plain host, no spaces, exactly one [`PLACEHOLDER`], and that one after
/// the host, so the typed words can never pick the server.
pub fn validated_address(address: &str) -> Result<String, EngineProblem> {
    let address = address.trim();
    let after_scheme = address
        .get(..HTTPS_PREFIX.len())
        .filter(|scheme| scheme.eq_ignore_ascii_case(HTTPS_PREFIX))
        .map(|_| &address[HTTPS_PREFIX.len()..])
        .ok_or(EngineProblem::AddressNotHttps)?;
    let has_odd_characters = address.chars().any(|c| c.is_whitespace() || c.is_control());
    let authority = authority_of(after_scheme);
    if has_odd_characters || address.len() > ADDRESS_LIMIT || authority.is_empty() {
        return Err(EngineProblem::AddressMalformed);
    }
    match address.matches(PLACEHOLDER).count() {
        0 => return Err(EngineProblem::PlaceholderMissing),
        1 => {}
        _ => return Err(EngineProblem::PlaceholderRepeated),
    }
    if authority.contains(PLACEHOLDER) {
        return Err(EngineProblem::PlaceholderInHost);
    }
    // A host of its own is needed: user names and odd characters in it
    // are refused rather than understood.
    let host_is_plain = authority
        .chars()
        .all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'));
    if !host_is_plain {
        return Err(EngineProblem::AddressMalformed);
    }
    Ok(format!("{HTTPS_PREFIX}{after_scheme}"))
}

/// The host (and port) of an address without its scheme: everything
/// before the first `/`, `?` or `#`.
fn authority_of(after_scheme: &str) -> &str {
    after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
}

/// The site's front page for an address [`validated_address`] accepted:
/// `https://`, its host and `/`. A search shortcut typed without words
/// opens it (`!w` alone opens Wikipedia).
pub fn home_of(address: &str) -> String {
    let after_scheme = address.get(HTTPS_PREFIX.len()..).unwrap_or_default();
    format!("{HTTPS_PREFIX}{}/", authority_of(after_scheme))
}

const HTTPS_PREFIX: &str = "https://";

/// What a search from the address field will do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchPlan {
    /// The engine or search shortcut that will be used, by its name.
    pub engine_name: String,
    /// The words that will be searched for (without a shortcut's `!w`).
    pub query: String,
    /// The results page to load.
    pub url: String,
    /// The search shortcut the typed text named, when it named one.
    pub shortcut: Option<ShortcutUse>,
}

/// How a search shortcut is used by a [`SearchPlan`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutUse {
    /// The shortcut's trigger, without the `!`.
    pub trigger: String,
    /// The shortcut was typed alone, without words: the plan opens the
    /// site's front page ([`home_of`]) instead of searching.
    pub opens_home: bool,
}

/// The engines the address field searches with: the built-in ones, the
/// ones the user added, which of them is the default, and the search
/// shortcuts that apply where the text is typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchEngines {
    default_built_in: SearchEngine,
    /// The name of the custom engine that is the default, when one is.
    default_custom: Option<String>,
    custom: Vec<CustomEngine>,
    /// The shortcuts that are switched on and apply in the window the
    /// text is typed in (`SearchShortcuts::active_for`). Empty unless
    /// [`SearchEngines::with_shortcuts`] gave some.
    shortcuts: Vec<SearchShortcut>,
}

impl Default for SearchEngines {
    fn default() -> Self {
        SearchEngines::from(SearchEngine::DEFAULT)
    }
}

impl From<SearchEngine> for SearchEngines {
    /// Only the built-in engines, with `engine` as the default.
    fn from(engine: SearchEngine) -> Self {
        SearchEngines {
            default_built_in: engine,
            default_custom: None,
            custom: Vec::new(),
            shortcuts: Vec::new(),
        }
    }
}

/// The custom engines as they are stored.
#[derive(Default, Serialize, Deserialize)]
struct StoredEngines {
    #[serde(default)]
    engines: Vec<CustomEngine>,
}

/// A custom engine as stored before search shortcuts existed, with the
/// keyword it may have had. Read only by [`legacy_keywords`].
#[derive(Deserialize)]
struct LegacyEngine {
    name: String,
    address: String,
    #[serde(default)]
    keyword: Option<String>,
}

#[derive(Default, Deserialize)]
struct LegacyEngines {
    #[serde(default)]
    engines: Vec<LegacyEngine>,
}

/// An engine's keyword from before search shortcuts (decision 60d).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyKeyword {
    /// The custom engine's name, which the shortcut takes.
    pub engine_name: String,
    /// Its address with `%s`, checked again when it becomes a shortcut.
    pub address: String,
    /// The keyword, trimmed and never empty.
    pub keyword: String,
}

/// The keywords of the custom engines stored in `custom_json`, in their
/// order, for the one-time move into search shortcuts. Engines without a
/// keyword, and text that is not the stored form, give nothing.
pub fn legacy_keywords(custom_json: Option<&str>) -> Vec<LegacyKeyword> {
    let stored: LegacyEngines = custom_json
        .and_then(|json| serde_json::from_str(json).ok())
        .unwrap_or_default();
    stored
        .engines
        .into_iter()
        .filter_map(|engine| {
            let keyword = engine.keyword?.trim().to_string();
            (!keyword.is_empty()).then_some(LegacyKeyword {
                engine_name: engine.name,
                address: engine.address,
                keyword,
            })
        })
        .collect()
}

impl SearchEngines {
    /// The engines from what is stored: the default's code and the
    /// custom engines as JSON. Stored engines pass [`validated`] again,
    /// so an entry edited by hand into something unsafe is dropped; a
    /// default that no longer exists falls back to DuckDuckGo.
    pub fn from_stored(default_code: Option<&str>, custom_json: Option<&str>) -> SearchEngines {
        let stored: StoredEngines = custom_json
            .and_then(|json| serde_json::from_str(json).ok())
            .unwrap_or_default();
        let mut custom: Vec<CustomEngine> = Vec::new();
        for engine in stored.engines {
            if let Ok(engine) = validated(&engine.name, &engine.address, &custom) {
                custom.push(engine);
            }
        }
        let mut engines = SearchEngines {
            custom,
            ..SearchEngines::default()
        };
        if let Some(code) = default_code {
            engines.set_default(code);
        }
        engines
    }

    /// The custom engines as JSON, for storing.
    pub fn custom_json(&self) -> String {
        serde_json::to_string(&StoredEngines {
            engines: self.custom.clone(),
        })
        .unwrap_or_default()
    }

    /// The default engine's code, for storing: a built-in engine's own
    /// code, or `custom:` and the name.
    pub fn default_code(&self) -> String {
        match &self.default_custom {
            Some(name) => format!("{CUSTOM_CODE_PREFIX}{name}"),
            None => self.default_built_in.code().to_string(),
        }
    }

    /// The engines the user added, in the order they were added.
    pub fn custom(&self) -> &[CustomEngine] {
        &self.custom
    }

    /// Every engine that can be the default, as code and name: the
    /// built-in ones, then the added ones.
    pub fn choices(&self) -> Vec<(String, String)> {
        let built_in = SearchEngine::ALL
            .iter()
            .map(|engine| (engine.code().to_string(), engine.name().to_string()));
        let custom = self.custom.iter().map(|engine| {
            (
                format!("{CUSTOM_CODE_PREFIX}{}", engine.name),
                engine.name.clone(),
            )
        });
        built_in.chain(custom).collect()
    }

    /// Makes the engine with `code` the default. An unknown code changes
    /// nothing.
    pub fn set_default(&mut self, code: &str) {
        if let Some(name) = code.strip_prefix(CUSTOM_CODE_PREFIX) {
            if self.custom.iter().any(|engine| engine.name == name) {
                self.default_custom = Some(name.to_string());
            }
        } else if let Some(engine) = SearchEngine::from_code(code) {
            self.default_built_in = engine;
            self.default_custom = None;
        }
    }

    /// These engines with `shortcuts` as the search shortcuts [`plan`]
    /// looks for: the ones switched on that apply where the text is
    /// typed (`SearchShortcuts::active_for`).
    ///
    /// [`plan`]: SearchEngines::plan
    pub fn with_shortcuts(mut self, shortcuts: Vec<SearchShortcut>) -> SearchEngines {
        self.shortcuts = shortcuts;
        self
    }

    /// Adds an engine after checking it ([`validated`]).
    pub fn add(&mut self, name: &str, address: &str) -> Result<(), EngineProblem> {
        let engine = validated(name, address, &self.custom)?;
        self.custom.push(engine);
        Ok(())
    }

    /// Removes the added engine called `name`. If it was the default,
    /// the built-in engine chosen before it is the default again.
    pub fn remove(&mut self, name: &str) {
        self.custom.retain(|engine| engine.name != name);
        if self.default_custom.as_deref() == Some(name) {
            self.default_custom = None;
        }
    }

    /// The custom engine that is the default, when one is.
    fn default_custom_engine(&self) -> Option<&CustomEngine> {
        let name = self.default_custom.as_deref()?;
        self.custom.iter().find(|engine| engine.name == name)
    }

    /// What searching for `text` (as typed in the address field) will
    /// do: with the search shortcut it names at its start or its end
    /// (`!w rust`, `rust !w`; `search_shortcuts::find_bang`), else with
    /// the default engine. A shortcut alone opens its site's front page.
    pub fn plan(&self, text: &str) -> SearchPlan {
        let text = text.trim();
        let Some(found) = find_bang(text, &self.shortcuts) else {
            return self.default_search(text);
        };
        let shortcut = found.shortcut;
        let opens_home = found.query.is_empty();
        SearchPlan {
            engine_name: shortcut.name.clone(),
            url: if opens_home {
                home_of(&shortcut.url)
            } else {
                shortcut.search_url(found.query)
            },
            query: found.query.to_string(),
            shortcut: Some(ShortcutUse {
                trigger: shortcut.trigger.clone(),
                opens_home,
            }),
        }
    }

    /// A search for `text` with the default engine, whatever it holds:
    /// for words that were not typed into the address field (a selection
    /// on a page), where a search shortcut would be a surprise.
    pub fn default_search(&self, text: &str) -> SearchPlan {
        let text = text.trim();
        let (engine_name, url) = match self.default_custom_engine() {
            Some(engine) => (engine.name.clone(), engine.search_url(text)),
            None => (
                self.default_built_in.name().to_string(),
                self.default_built_in.search_url(text),
            ),
        };
        SearchPlan {
            engine_name,
            query: text.to_string(),
            url,
            shortcut: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engines_with_wiki() -> SearchEngines {
        let mut engines = SearchEngines::default();
        engines
            .add("Wiki", "https://wiki.example/search?q=%s&lang=en")
            .expect("a valid engine");
        engines
    }

    #[test]
    fn an_added_engine_must_be_https_with_one_placeholder_after_the_host() {
        let none: &[CustomEngine] = &[];
        let check = |address: &str| validated("Mine", address, none).map(|engine| engine.address);
        assert_eq!(
            check(" HTTPS://search.example/?q=%s "),
            Ok("https://search.example/?q=%s".to_string())
        );
        assert_eq!(
            check("https://search.example/find/%s/all"),
            Ok("https://search.example/find/%s/all".to_string())
        );
        assert_eq!(
            check("http://search.example/?q=%s"),
            Err(EngineProblem::AddressNotHttps)
        );
        assert_eq!(
            check("search.example/?q=%s"),
            Err(EngineProblem::AddressNotHttps)
        );
        assert_eq!(
            check("javascript:alert(%s)"),
            Err(EngineProblem::AddressNotHttps)
        );
        assert_eq!(
            check("https://search.example/"),
            Err(EngineProblem::PlaceholderMissing)
        );
        assert_eq!(
            check("https://search.example/?q=%S"),
            Err(EngineProblem::PlaceholderMissing)
        );
        assert_eq!(
            check("https://search.example/?q=%s&again=%s"),
            Err(EngineProblem::PlaceholderRepeated)
        );
        assert_eq!(
            check("https://%s.example/"),
            Err(EngineProblem::PlaceholderInHost)
        );
        assert_eq!(check("https://%s"), Err(EngineProblem::PlaceholderInHost));
        assert_eq!(
            check("https:///?q=%s"),
            Err(EngineProblem::AddressMalformed)
        );
        assert_eq!(
            check("https://search.example/?q=%s more"),
            Err(EngineProblem::AddressMalformed)
        );
        assert_eq!(
            check("https://user@search.example/?q=%s"),
            Err(EngineProblem::AddressMalformed)
        );
    }

    #[test]
    fn names_must_be_usable_and_free() {
        let engines = engines_with_wiki();
        let existing = engines.custom();
        let address = "https://other.example/?q=%s";
        assert_eq!(
            validated("  ", address, existing),
            Err(EngineProblem::NameMissing)
        );
        assert_eq!(
            validated("wiki", address, existing),
            Err(EngineProblem::NameTaken)
        );
        assert_eq!(
            validated("duckduckgo", address, existing),
            Err(EngineProblem::NameTaken)
        );
        let other = validated(" Other ", address, existing).expect("valid");
        assert_eq!(other.name, "Other");
    }

    #[test]
    fn without_shortcuts_everything_goes_to_the_default_engine() {
        let engines = engines_with_wiki();
        for typed in ["w", "w rust", "!w rust", "wong browser", "rust !w"] {
            let plan = engines.plan(typed);
            assert_eq!(plan.engine_name, "DuckDuckGo", "{typed}");
            assert_eq!(plan.query, typed.trim(), "{typed}");
            assert_eq!(plan.shortcut, None, "{typed}");
        }
        assert_eq!(
            engines.plan(" wong browser ").url,
            "https://duckduckgo.com/?q=wong%20browser"
        );
    }

    #[test]
    fn a_custom_engine_can_be_the_default_until_it_is_removed() {
        let mut engines = engines_with_wiki();
        engines.set_default("kagi");
        engines.set_default("custom:Wiki");
        assert_eq!(engines.default_code(), "custom:Wiki");
        assert_eq!(engines.plan("tabs").engine_name, "Wiki");
        assert_eq!(
            engines.plan("tabs").url,
            "https://wiki.example/search?q=tabs&lang=en"
        );
        engines.remove("Wiki");
        assert_eq!(engines.default_code(), "kagi");
        assert_eq!(engines.plan("w tabs").engine_name, "Kagi");
        // An engine that does not exist cannot become the default.
        engines.set_default("custom:Gone");
        engines.set_default("nonsense");
        assert_eq!(engines.default_code(), "kagi");
    }

    #[test]
    fn the_engines_round_trip_through_storage() {
        let mut engines = engines_with_wiki();
        engines.add("Docs", "https://docs.example/?q=%s").unwrap();
        engines.set_default("custom:Docs");
        let restored =
            SearchEngines::from_stored(Some(&engines.default_code()), Some(&engines.custom_json()));
        assert_eq!(restored, engines);
        let names: Vec<String> = restored
            .choices()
            .into_iter()
            .map(|(_, name)| name)
            .collect();
        assert_eq!(names.len(), SearchEngine::ALL.len() + 2);
        assert_eq!(names[names.len() - 2..], ["Wiki", "Docs"]);
        // Keywords are no longer written.
        assert!(!engines.custom_json().contains("keyword"));
    }

    #[test]
    fn stored_engines_are_checked_again_and_a_lost_default_falls_back() {
        let stored = r#"{"engines":[
            {"name":"Plain","address":"http://plain.example/?q=%s"},
            {"name":"Good","address":"https://good.example/?q=%s","keyword":"g"},
            {"name":"good","address":"https://twin.example/?q=%s","keyword":"G"},
            {"name":"Host","address":"https://%s/"}
        ]}"#;
        let engines = SearchEngines::from_stored(Some("custom:Plain"), Some(stored));
        let names: Vec<&str> = engines
            .custom()
            .iter()
            .map(|engine| engine.name.as_str())
            .collect();
        assert_eq!(names, ["Good"]);
        assert_eq!(engines.default_code(), "duckduckgo");
        assert_eq!(
            SearchEngines::from_stored(None, Some("not json")),
            SearchEngines::default()
        );
        assert_eq!(
            SearchEngines::from_stored(Some("ecosia"), None).default_code(),
            "ecosia"
        );
    }

    #[test]
    fn the_keywords_stored_before_shortcuts_can_be_read_once() {
        let stored = r#"{"engines":[
            {"name":"Wiki","address":"https://wiki.example/?q=%s","keyword":" w "},
            {"name":"Plain","address":"https://plain.example/?q=%s"},
            {"name":"Empty","address":"https://empty.example/?q=%s","keyword":""}
        ]}"#;
        assert_eq!(
            legacy_keywords(Some(stored)),
            [LegacyKeyword {
                engine_name: "Wiki".into(),
                address: "https://wiki.example/?q=%s".into(),
                keyword: "w".into(),
            }]
        );
        assert!(legacy_keywords(None).is_empty());
        assert!(legacy_keywords(Some("[]")).is_empty());
    }

    #[test]
    fn an_address_has_a_front_page() {
        assert_eq!(
            home_of("https://en.wikipedia.org/w/index.php?search=%s"),
            "https://en.wikipedia.org/"
        );
        assert_eq!(
            home_of("https://search.example:8443?q=%s"),
            "https://search.example:8443/"
        );
    }

    #[test]
    fn every_engine_builds_an_https_results_address() {
        for engine in SearchEngine::ALL {
            let url = engine.search_url("rust & wong");
            assert!(url.starts_with("https://"), "{url}");
            assert!(url.ends_with("rust%20%26%20wong"), "{url}");
        }
    }

    #[test]
    fn codes_round_trip() {
        for engine in SearchEngine::ALL {
            assert_eq!(SearchEngine::from_code(engine.code()), Some(engine));
        }
        assert_eq!(SearchEngine::from_code("google"), None);
    }

    #[test]
    fn turkish_text_is_encoded_as_utf8() {
        assert_eq!(
            SearchEngine::DuckDuckGo.search_url("ığ"),
            "https://duckduckgo.com/?q=%C4%B1%C4%9F"
        );
    }

    #[test]
    fn a_selection_is_searched_with_the_default_engine() {
        let mut engines = engines_with_wiki();
        let plan = engines.default_search("  w tab sleeping ");
        assert_eq!(plan.engine_name, "DuckDuckGo");
        assert_eq!(plan.query, "w tab sleeping");
        assert!(plan.url.starts_with("https://duckduckgo.com/"));
        // An added engine as the default is used, and named.
        engines.set_default("custom:Wiki");
        let plan = engines.default_search("w tab");
        assert_eq!(plan.engine_name, "Wiki");
        assert_eq!(plan.url, "https://wiki.example/search?q=w%20tab&lang=en");
    }
}
