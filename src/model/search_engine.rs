//! The search engines the address field can use (project decisions 7 and
//! 32, 8e). DuckDuckGo stays the default; the others are privacy-minded
//! alternatives the user can pick in Settings > General.
//!
//! The user can add engines of their own (decision 57, ADR 0036 "Custom
//! search engines"): a name, an address with `%s` where the words go, and
//! optionally a keyword. Typing `<keyword> <words>` in the address field
//! searches with that engine; a custom engine can also be the default.
//! [`validated`] is the gate every added engine passes: https only,
//! exactly one `%s`, and not in the host, so typed words can never
//! choose which server they are sent to.
//!
//! wong never contacts an engine by itself: no suggestions, no icons.
//! An engine's address is only ever loaded in a tab, when the user
//! searches with it.
//!
//! Pure Rust and tested; `settings` stores the default by its code and
//! the custom engines as JSON.

use serde::{Deserialize, Serialize};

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
/// query survives as a single `q` parameter value.
fn percent_encode(text: &str) -> String {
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

/// The longest name, keyword and address a custom engine may have.
const NAME_LIMIT: usize = 40;
const KEYWORD_LIMIT: usize = 20;
const ADDRESS_LIMIT: usize = 2000;

/// A search engine the user added.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomEngine {
    /// How the engine is called in Settings and in the address field.
    pub name: String,
    /// An https address with one [`PLACEHOLDER`] after its host.
    pub address: String,
    /// The word that picks this engine in the address field
    /// (`<keyword> <words>`), if it has one.
    #[serde(default)]
    pub keyword: Option<String>,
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
    /// The keyword has a space or control character, or is too long.
    KeywordMalformed,
    /// Another added engine already has the keyword.
    KeywordTaken,
}

/// Checks a custom engine as typed in Settings and returns it cleaned
/// up (trimmed; an empty keyword is none). `existing` are the engines
/// already added.
pub fn validated(
    name: &str,
    address: &str,
    keyword: &str,
    existing: &[CustomEngine],
) -> Result<CustomEngine, EngineProblem> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > NAME_LIMIT || name.chars().any(char::is_control) {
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

    let address = address.trim();
    let after_scheme = address
        .get(..HTTPS_PREFIX.len())
        .filter(|scheme| scheme.eq_ignore_ascii_case(HTTPS_PREFIX))
        .map(|_| &address[HTTPS_PREFIX.len()..])
        .ok_or(EngineProblem::AddressNotHttps)?;
    let has_odd_characters = address.chars().any(|c| c.is_whitespace() || c.is_control());
    let authority = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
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

    let keyword = keyword.trim();
    let keyword_is_odd = keyword.chars().count() > KEYWORD_LIMIT
        || keyword.chars().any(|c| c.is_whitespace() || c.is_control());
    if keyword_is_odd {
        return Err(EngineProblem::KeywordMalformed);
    }
    let keyword_taken = !keyword.is_empty()
        && existing.iter().any(|engine| {
            engine
                .keyword
                .as_deref()
                .is_some_and(|taken| taken.to_lowercase() == keyword.to_lowercase())
        });
    if keyword_taken {
        return Err(EngineProblem::KeywordTaken);
    }

    Ok(CustomEngine {
        name: name.to_string(),
        address: format!("{HTTPS_PREFIX}{after_scheme}"),
        keyword: (!keyword.is_empty()).then(|| keyword.to_string()),
    })
}

const HTTPS_PREFIX: &str = "https://";

/// What a search from the address field will do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchPlan {
    /// The engine that will be used, by its name.
    pub engine_name: String,
    /// The words that will be searched for (without a keyword).
    pub query: String,
    /// The results page to load.
    pub url: String,
}

/// The engines the address field searches with: the built-in ones, the
/// ones the user added, and which of them is the default.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchEngines {
    default_built_in: SearchEngine,
    /// The name of the custom engine that is the default, when one is.
    default_custom: Option<String>,
    custom: Vec<CustomEngine>,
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
        }
    }
}

/// The custom engines as they are stored.
#[derive(Default, Serialize, Deserialize)]
struct StoredEngines {
    #[serde(default)]
    engines: Vec<CustomEngine>,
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
            let keyword = engine.keyword.as_deref().unwrap_or_default();
            if let Ok(engine) = validated(&engine.name, &engine.address, keyword, &custom) {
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

    /// Adds an engine after checking it ([`validated`]).
    pub fn add(&mut self, name: &str, address: &str, keyword: &str) -> Result<(), EngineProblem> {
        let engine = validated(name, address, keyword, &self.custom)?;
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

    /// The added engine whose keyword starts `text`, and the words after
    /// the keyword. A keyword alone, without words, picks nothing.
    fn keyword_search<'a>(&'a self, text: &'a str) -> Option<(&'a CustomEngine, &'a str)> {
        let (first_word, rest) = text.split_once(char::is_whitespace)?;
        let words = rest.trim();
        if words.is_empty() {
            return None;
        }
        let engine = self.custom.iter().find(|engine| {
            engine
                .keyword
                .as_deref()
                .is_some_and(|keyword| keyword.to_lowercase() == first_word.to_lowercase())
        })?;
        Some((engine, words))
    }

    /// What searching for `text` (as typed in the address field) will
    /// do: with the engine its first word is the keyword of, else with
    /// the default engine.
    pub fn plan(&self, text: &str) -> SearchPlan {
        let text = text.trim();
        if let Some((engine, words)) = self.keyword_search(text) {
            return SearchPlan {
                engine_name: engine.name.clone(),
                query: words.to_string(),
                url: engine.search_url(words),
            };
        }
        self.default_search(text)
    }

    /// A search for `text` with the default engine, whatever its first
    /// word is: for words that were not typed into the address field (a
    /// selection on a page), where a keyword would be a surprise.
    pub fn default_search(&self, text: &str) -> SearchPlan {
        let text = text.trim();
        match self.default_custom_engine() {
            Some(engine) => SearchPlan {
                engine_name: engine.name.clone(),
                query: text.to_string(),
                url: engine.search_url(text),
            },
            None => SearchPlan {
                engine_name: self.default_built_in.name().to_string(),
                query: text.to_string(),
                url: self.default_built_in.search_url(text),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engines_with_wiki() -> SearchEngines {
        let mut engines = SearchEngines::default();
        engines
            .add("Wiki", "https://wiki.example/search?q=%s&lang=en", "w")
            .expect("a valid engine");
        engines
    }

    #[test]
    fn an_added_engine_must_be_https_with_one_placeholder_after_the_host() {
        let none: &[CustomEngine] = &[];
        let check =
            |address: &str| validated("Mine", address, "", none).map(|engine| engine.address);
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
    fn names_and_keywords_must_be_usable_and_free() {
        let engines = engines_with_wiki();
        let existing = engines.custom();
        let address = "https://other.example/?q=%s";
        assert_eq!(
            validated("  ", address, "", existing),
            Err(EngineProblem::NameMissing)
        );
        assert_eq!(
            validated("wiki", address, "", existing),
            Err(EngineProblem::NameTaken)
        );
        assert_eq!(
            validated("duckduckgo", address, "", existing),
            Err(EngineProblem::NameTaken)
        );
        assert_eq!(
            validated("Other", address, "W", existing),
            Err(EngineProblem::KeywordTaken)
        );
        assert_eq!(
            validated("Other", address, "two words", existing),
            Err(EngineProblem::KeywordMalformed)
        );
        let other = validated(" Other ", address, " o ", existing).expect("valid");
        assert_eq!(other.name, "Other");
        assert_eq!(other.keyword.as_deref(), Some("o"));
        assert_eq!(
            validated("Plain", address, "", existing).map(|engine| engine.keyword),
            Ok(None)
        );
    }

    #[test]
    fn a_keyword_and_words_search_with_that_engine() {
        let engines = engines_with_wiki();
        let plan = engines.plan("w rust & wong");
        assert_eq!(plan.engine_name, "Wiki");
        assert_eq!(plan.query, "rust & wong");
        assert_eq!(
            plan.url,
            "https://wiki.example/search?q=rust%20%26%20wong&lang=en"
        );
        assert_eq!(engines.plan("W  tabs").engine_name, "Wiki");
    }

    #[test]
    fn everything_else_goes_to_the_default_engine() {
        let engines = engines_with_wiki();
        for typed in ["w", "w ", "wong browser", "ww rust", "rust w"] {
            let plan = engines.plan(typed);
            assert_eq!(plan.engine_name, "DuckDuckGo", "{typed}");
            assert_eq!(plan.query, typed.trim(), "{typed}");
        }
        assert_eq!(
            engines.plan(" wong browser ").url,
            "https://duckduckgo.com/?q=wong%20browser"
        );
    }

    #[test]
    fn the_typed_words_cannot_leave_their_place_in_the_address() {
        let engines = engines_with_wiki();
        let plan = engines.plan("w a/../b?x=1#y %s &lang=tr");
        assert_eq!(
            plan.url,
            "https://wiki.example/search?q=a%2F..%2Fb%3Fx%3D1%23y%20%25s%20%26lang%3Dtr&lang=en"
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
        engines
            .add("Docs", "https://docs.example/?q=%s", "")
            .unwrap();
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
    }

    #[test]
    fn stored_engines_are_checked_again_and_a_lost_default_falls_back() {
        let stored = r#"{"engines":[
            {"name":"Plain","address":"http://plain.example/?q=%s"},
            {"name":"Good","address":"https://good.example/?q=%s","keyword":"g"},
            {"name":"Twin","address":"https://twin.example/?q=%s","keyword":"G"},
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
    fn a_selection_is_searched_with_the_default_engine_even_after_a_keyword() {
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
