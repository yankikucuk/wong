//! The search engines the address field can use (project decisions 7 and
//! 32, 8e). DuckDuckGo stays the default; the others are privacy-minded
//! alternatives the user can pick in Settings > General.
//!
//! Pure Rust and tested; `settings` stores the choice by its code.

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

#[cfg(test)]
mod tests {
    use super::*;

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
}
