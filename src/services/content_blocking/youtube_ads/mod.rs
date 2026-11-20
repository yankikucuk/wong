//! The "YouTube ads" category (project decision 88, ADR 0051): wong's own
//! rule lists and its page-world script for youtube.com.
//!
//! YouTube serves video ads from its own hosts and decides them in the
//! player's data, so content rules alone do not stop them (the research
//! of 2026-11-19 saw pre-rolls play with the rules attached). The category
//! is therefore two parts:
//!
//! - two WebKit rule lists written for wong, `network-rules.json` (ad and
//!   ad-beacon requests, every rule limited with `if-top-url` to
//!   www.youtube.com and m.youtube.com pages) and `hiding-rules.json` (ad
//!   cards and slots). They are used as they are, not converted from
//!   Adblock Plus text, and are compiled, cached and attached like every
//!   other category's lists (`catalog::Category::own_rule_lists`);
//! - `youtube-ads.js`, a user script that removes the ad decisions from
//!   the player's data before the player reads them. It runs in the
//!   page's content world because only there can it see the page's
//!   `fetch` and `JSON.parse`; see its header and ADR 0051 for what it
//!   does, the rules it keeps and why the page world is acceptable here.
//!
//! Both ship with app releases only: there is no list address, so the
//! "Update Lists" button skips the category (decision 88 note).
//!
//! The script is attached per navigation, together with the rule lists
//! (`content_blocking::configure_for_page`, ADR 0004), and only when
//! [`script_applies`] says so. `WKUserContentController` has no way to
//! remove one user script, only all of them, so taking it away re-adds
//! every other script the controller had, the same objects in the same
//! order ([`configure_script`]).

use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2_foundation::{MainThreadMarker, NSString};
use objc2_web_kit::{
    WKContentWorld, WKUserContentController, WKUserScript, WKUserScriptInjectionTime,
};

/// The network rule list (WebKit content rule JSON).
pub const NETWORK_RULES: &str = include_str!("network-rules.json");

/// The element hiding rule list (WebKit content rule JSON).
pub const HIDING_RULES: &str = include_str!("hiding-rules.json");

/// The page-world script.
pub const SCRIPT: &str = include_str!("youtube-ads.js");

/// The hosts the script is attached for, and the only ones it acts on
/// (it checks again itself). `youtube.com` without `www.` redirects to
/// `www.youtube.com`, and the redirect is decided again, so it needs no
/// entry. Other YouTube hosts (music, studio, embeds on other sites) are
/// left alone.
pub const YOUTUBE_HOSTS: [&str; 2] = ["www.youtube.com", "m.youtube.com"];

/// What decides whether a page gets the script.
#[derive(Clone, Copy, Debug)]
pub struct ScriptConditions<'a> {
    /// The "YouTube ads" category is on.
    pub category_on: bool,
    /// Its rule lists are loaded (`CategoryStatus::Ready`). The script
    /// is never attached without them: lists WebKit refused, or still
    /// compiling, mean the category does not work as a whole, and the
    /// script alone was not what the research tested (review L9).
    pub lists_ready: bool,
    /// The switch for all blocking is on (decision 28).
    pub protection_on: bool,
    /// Protection is off for the destination's site (the shield's
    /// per-site switch).
    pub site_switched_off: bool,
    /// The page is one wong generates itself on the site's address (an
    /// error page or the reader view, loaded as HTML with the site as its
    /// base): it gets no script, whatever its address says (review L2).
    pub generated_page: bool,
    /// The destination's scheme, lowercase; `None` for a tab with no page.
    pub scheme: Option<&'a str>,
    /// The destination's host as NSURL reports it.
    pub host: Option<&'a str>,
}

/// Whether a main-frame navigation with these conditions gets the script:
/// the category and protection are on, its lists are loaded, the site's
/// switch is not off, and
/// the destination is an https page on www.youtube.com or m.youtube.com.
/// wong's own pages (`wong://`), the pages wong generates on a site's
/// address (error pages, the reader view), extension pages, local files
/// and every other host never get it. Private windows and containers decide the
/// same way: nothing here depends on the window or the data store.
pub fn script_applies(conditions: ScriptConditions<'_>) -> bool {
    conditions.category_on
        && conditions.lists_ready
        && conditions.protection_on
        && !conditions.site_switched_off
        && !conditions.generated_page
        && conditions.scheme == Some("https")
        && conditions.host.is_some_and(is_youtube_host)
}

/// Whether `host` is one of [`YOUTUBE_HOSTS`], in any case. A host with a
/// trailing dot (`www.youtube.com.`) is not: the script compares
/// `location.hostname` exactly and the rules' `if-top-url` patterns end
/// the host with `/`, so neither would act there, and the script is not
/// attached where it would do nothing (review L7).
pub fn is_youtube_host(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    YOUTUBE_HOSTS.contains(&host.as_str())
}

thread_local! {
    /// The one script object, shared by every content controller, so
    /// whether a controller has it is a pointer comparison.
    static USER_SCRIPT: std::cell::OnceCell<Retained<WKUserScript>> = const { std::cell::OnceCell::new() };
}

/// The script as a document-start, main-frame-only user script in the
/// page's content world.
fn user_script(mtm: MainThreadMarker) -> Retained<WKUserScript> {
    USER_SCRIPT.with(|cell| {
        cell.get_or_init(|| unsafe {
            WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
                WKUserScript::alloc(mtm),
                &NSString::from_str(SCRIPT),
                WKUserScriptInjectionTime::AtDocumentStart,
                true,
                &WKContentWorld::pageWorld(mtm),
            )
        })
        .clone()
    })
}

/// Adds the script to `controller` or takes it away, so that it has the
/// script exactly when `wanted`. Changes reach the next document the
/// controller's web view loads; the page shown keeps what it has.
///
/// Taking it away is the delicate part: the only public way is
/// `removeAllUserScripts`, which also removes wong's other scripts (tab
/// sound, Boosts and Zaps, page scroll, the page menu, JSON, passwords in
/// the `wong-passwords` world) and the content scripts of web extensions,
/// which WebKit keeps in the same list. So the scripts the controller has
/// are read first and every one except this script is added back, the
/// same objects in the same order. Scripts that call leaves in place (web
/// extensions' content scripts) are not added a second time. Debug
/// builds check the result afterwards.
///
/// Returns whether the script was attached or removed.
pub fn configure_script(controller: &WKUserContentController, wanted: bool) -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let ours = user_script(mtm);
    let current: Vec<Retained<WKUserScript>> = unsafe { controller.userScripts() }.to_vec();
    let attached = current.iter().any(|script| same_script(script, &ours));
    if wanted == attached {
        // Debug builds say so for every page, so a check can see that a
        // page did not get the script.
        #[cfg(debug_assertions)]
        eprintln!(
            "wong: youtube-ads script {} ({} user scripts: {})",
            if attached { "kept" } else { "absent" },
            current.len(),
            describe_scripts(&current)
        );
        return false;
    }
    if wanted {
        unsafe { controller.addUserScript(&ours) };
    } else {
        let kept = scripts_to_keep(&current, |script| same_script(script, &ours));
        unsafe { controller.removeAllUserScripts() };
        // `removeAllUserScripts` does not take web extensions' content
        // scripts away (seen 2026-11-19 with a test extension: they are
        // in `userScripts` but stay after it). Adding them back as well
        // made them run twice, so only what it actually removed is added
        // back, in the order it had.
        let survivors: Vec<Retained<WKUserScript>> = unsafe { controller.userScripts() }.to_vec();
        let missing = scripts_to_keep(&kept, |script| {
            survivors
                .iter()
                .any(|survivor| same_script(survivor, script))
        });
        for script in &missing {
            unsafe { controller.addUserScript(script) };
        }
        #[cfg(debug_assertions)]
        {
            eprintln!(
                "wong: youtube-ads script: {} survived removeAllUserScripts ({}), {} added back",
                survivors.len(),
                describe_scripts(&survivors),
                missing.len()
            );
            let after: Vec<Retained<WKUserScript>> = unsafe { controller.userScripts() }.to_vec();
            debug_assert_eq!(after.len(), kept.len(), "user scripts lost or doubled");
            debug_assert!(
                kept.iter().all(|expected| after
                    .iter()
                    .filter(|found| same_script(found, expected))
                    .count()
                    == 1),
                "a user script is missing or there twice"
            );
        }
    }
    #[cfg(debug_assertions)]
    {
        let after: Vec<Retained<WKUserScript>> = unsafe { controller.userScripts() }.to_vec();
        eprintln!(
            "wong: youtube-ads script {} ({} user scripts before, {} after: {})",
            if wanted { "attached" } else { "removed" },
            current.len(),
            after.len(),
            describe_scripts(&after)
        );
    }
    true
}

/// Debug builds: each user script as `<source length><frames>`, `m` for
/// main frame only and `a` for all frames, with this script marked `YT`.
/// WebKit keeps web extensions' content scripts in the same list as
/// wong's own, so they show here as the entries beyond wong's (six in a
/// standard tab, five in a private one); a GUI check reads this to see
/// that they survive the script's removal (review M2).
#[cfg(debug_assertions)]
fn describe_scripts(scripts: &[Retained<WKUserScript>]) -> String {
    let ours = MainThreadMarker::new().map(user_script);
    scripts
        .iter()
        .map(|script| {
            if ours
                .as_deref()
                .is_some_and(|ours| same_script(script, ours))
            {
                return "YT".to_string();
            }
            let length = unsafe { script.source() }.length();
            let frames = if unsafe { script.isForMainFrameOnly() } {
                "m"
            } else {
                "a"
            };
            format!("{length}{frames}")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether `first` and `second` are the same script object.
fn same_script(first: &WKUserScript, second: &WKUserScript) -> bool {
    std::ptr::eq(first, second)
}

/// The scripts of `current` that are not `is_ours`, in their order: what
/// a controller gets back after `removeAllUserScripts`.
fn scripts_to_keep<T: Clone>(current: &[T], is_ours: impl Fn(&T) -> bool) -> Vec<T> {
    current
        .iter()
        .filter(|script| !is_ours(script))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The defaults of a navigation that gets the script; each test row
    /// changes one thing.
    fn youtube_page() -> ScriptConditions<'static> {
        ScriptConditions {
            category_on: true,
            lists_ready: true,
            protection_on: true,
            site_switched_off: false,
            generated_page: false,
            scheme: Some("https"),
            host: Some("www.youtube.com"),
        }
    }

    #[test]
    fn the_script_is_attached_only_when_every_condition_holds() {
        let page = youtube_page();
        assert!(script_applies(page));
        assert!(script_applies(ScriptConditions {
            host: Some("m.youtube.com"),
            ..page
        }));
        let refused = [
            (
                "category off",
                ScriptConditions {
                    category_on: false,
                    ..page
                },
            ),
            (
                "error page or reader view on a YouTube address",
                ScriptConditions {
                    generated_page: true,
                    ..page
                },
            ),
            (
                "lists refused or not compiled yet",
                ScriptConditions {
                    lists_ready: false,
                    ..page
                },
            ),
            (
                "protection off",
                ScriptConditions {
                    protection_on: false,
                    ..page
                },
            ),
            (
                "site switched off",
                ScriptConditions {
                    site_switched_off: true,
                    ..page
                },
            ),
            (
                "wong page",
                ScriptConditions {
                    scheme: Some("wong"),
                    host: Some("start"),
                    ..page
                },
            ),
            (
                "wong page named like YouTube",
                ScriptConditions {
                    scheme: Some("wong"),
                    ..page
                },
            ),
            (
                "extension page",
                ScriptConditions {
                    scheme: Some("webkit-extension"),
                    ..page
                },
            ),
            (
                "local file",
                ScriptConditions {
                    scheme: Some("file"),
                    host: None,
                    ..page
                },
            ),
            (
                "plain http",
                ScriptConditions {
                    scheme: Some("http"),
                    ..page
                },
            ),
            (
                "no page yet",
                ScriptConditions {
                    scheme: None,
                    host: None,
                    ..page
                },
            ),
            (
                "another site",
                ScriptConditions {
                    host: Some("example.com"),
                    ..page
                },
            ),
            (
                "YouTube Music",
                ScriptConditions {
                    host: Some("music.youtube.com"),
                    ..page
                },
            ),
            (
                "bare youtube.com",
                ScriptConditions {
                    host: Some("youtube.com"),
                    ..page
                },
            ),
            (
                "look-alike",
                ScriptConditions {
                    host: Some("www.youtube.com.example"),
                    ..page
                },
            ),
            (
                "suffix",
                ScriptConditions {
                    host: Some("notwww.youtube.com"),
                    ..page
                },
            ),
            (
                "localhost",
                ScriptConditions {
                    host: Some("127.0.0.1"),
                    ..page
                },
            ),
        ];
        for (name, conditions) in refused {
            assert!(!script_applies(conditions), "{name}");
        }
    }

    /// The per-site switch is keyed like the shield's (`site_key`):
    /// switching off youtube.com covers www.youtube.com, and m.youtube.com
    /// has its own key.
    #[test]
    fn the_site_switch_is_the_shields() {
        assert_eq!(super::super::site_key("www.youtube.com"), "youtube.com");
        assert_eq!(super::super::site_key("m.youtube.com"), "m.youtube.com");
    }

    #[test]
    fn youtube_hosts_ignore_case_but_not_a_trailing_dot() {
        assert!(is_youtube_host("WWW.YouTube.com"));
        assert!(is_youtube_host("m.youtube.com"));
        // As in the script, which compares `location.hostname` exactly.
        assert!(!is_youtube_host("m.youtube.com."));
        assert!(!is_youtube_host("www.youtube.com."));
        assert!(!is_youtube_host("youtube.com"));
        assert!(!is_youtube_host(""));
    }

    /// Taking the script away keeps every other script, in order.
    #[test]
    fn removing_the_script_keeps_the_others_in_order() {
        let current = [
            "tab audio",
            "youtube",
            "page scroll",
            "passwords",
            "extension",
        ];
        assert_eq!(
            scripts_to_keep(&current, |script| *script == "youtube"),
            vec!["tab audio", "page scroll", "passwords", "extension"]
        );
        assert_eq!(scripts_to_keep(&current, |_| false), current.to_vec());
    }

    /// Every network rule is limited to YouTube's own pages, so the list
    /// cannot block anything on another site.
    #[test]
    fn every_network_rule_is_limited_to_youtube_pages() {
        let rules: Vec<serde_json::Value> = serde_json::from_str(NETWORK_RULES).unwrap();
        assert!(!rules.is_empty());
        for rule in &rules {
            let top_urls: Vec<&str> = rule["trigger"]["if-top-url"]
                .as_array()
                .unwrap_or_else(|| panic!("no if-top-url: {rule}"))
                .iter()
                .map(|value| value.as_str().unwrap())
                .collect();
            assert_eq!(
                top_urls,
                [
                    "^https?://www\\.youtube\\.com/",
                    "^https?://m\\.youtube\\.com/"
                ],
                "{rule}"
            );
            // Only blocks: an exception here would cancel only this
            // list's rules, never the Ads category's (review L4).
            assert_eq!(rule["action"]["type"], "block", "{rule}");
        }
    }

    /// The hiding list only hides, and only on www.youtube.com and
    /// m.youtube.com.
    #[test]
    fn every_hiding_rule_hides_on_youtube_only() {
        let rules: Vec<serde_json::Value> = serde_json::from_str(HIDING_RULES).unwrap();
        assert!(!rules.is_empty());
        for rule in &rules {
            assert_eq!(rule["action"]["type"], "css-display-none", "{rule}");
            // Exactly the two hosts the script acts on, not every
            // subdomain (review L3).
            assert_eq!(
                rule["trigger"]["if-domain"],
                serde_json::json!(["www.youtube.com", "m.youtube.com"])
            );
            assert!(rule["trigger"].get("if-top-url").is_none(), "{rule}");
            let selector = rule["action"]["selector"].as_str().unwrap();
            assert!(!selector.is_empty() && selector.is_ascii(), "{rule}");
        }
    }

    /// Both lists use only what WebKit's content rule compiler accepts,
    /// so a release does not ship a list it refuses (the app compiles
    /// them at run time; this catches the usual mistakes before that).
    #[test]
    fn the_rule_lists_use_webkit_syntax_only() {
        for json in [NETWORK_RULES, HIDING_RULES] {
            let rules: Vec<serde_json::Value> = serde_json::from_str(json).unwrap();
            for rule in &rules {
                let trigger = rule["trigger"].as_object().unwrap();
                for key in trigger.keys() {
                    assert!(
                        matches!(
                            key.as_str(),
                            "url-filter" | "if-top-url" | "if-domain" | "resource-type"
                        ),
                        "unexpected trigger key {key}"
                    );
                }
                // A trigger takes one condition at most.
                assert!(
                    !(trigger.contains_key("if-top-url") && trigger.contains_key("if-domain")),
                    "{rule}"
                );
                let mut patterns = vec![trigger["url-filter"].as_str().unwrap()];
                if let Some(top_urls) = trigger.get("if-top-url") {
                    patterns.extend(
                        top_urls
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|v| v.as_str().unwrap()),
                    );
                }
                for pattern in patterns {
                    assert!(
                        is_webkit_pattern(pattern),
                        "not a WebKit pattern: {pattern}"
                    );
                }
            }
        }
    }

    /// Whether `pattern` keeps to the regular expression subset WebKit's
    /// content rules support: no alternation (`|`), no counted
    /// repetition (`{n}`), no character class escapes (`\d`, `\w`, …),
    /// `^` only at the start and `$` only at the end, ASCII only.
    fn is_webkit_pattern(pattern: &str) -> bool {
        if !pattern.is_ascii() || pattern.contains(['|', '{', '}']) {
            return false;
        }
        let bytes = pattern.as_bytes();
        let mut index = 0;
        while index < bytes.len() {
            match bytes[index] {
                b'\\' => {
                    let Some(escaped) = bytes.get(index + 1) else {
                        return false;
                    };
                    if escaped.is_ascii_alphanumeric() {
                        return false;
                    }
                    index += 1;
                }
                b'^' if index != 0 && bytes[index - 1] != b'[' => return false,
                b'$' if index != bytes.len() - 1 => return false,
                _ => {}
            }
            index += 1;
        }
        true
    }

    #[test]
    fn the_pattern_check_refuses_what_webkit_refuses() {
        assert!(is_webkit_pattern(
            "^https?://([^/]+\\.)?youtube\\.com/pagead/"
        ));
        assert!(is_webkit_pattern(".*"));
        assert!(!is_webkit_pattern("^https://(www|m)\\.youtube\\.com/"));
        assert!(!is_webkit_pattern("^https://a{2}"));
        assert!(!is_webkit_pattern("\\d+"));
        assert!(!is_webkit_pattern("a^b"));
    }

    /// The shipped script keeps decision 88's rules in its text: no
    /// message handlers, no requests or storage of its own, no debug
    /// switch, and the host check before anything else.
    #[test]
    fn the_script_keeps_its_rules() {
        for forbidden in [
            "messageHandlers",
            "webkit.",
            "document.cookie",
            "localStorage",
            "sessionStorage",
            "indexedDB",
            "sendBeacon",
            "WebSocket",
            "DEBUG",
            "__wong",
            "setRequestHeader",
            "eval(",
            "new Function",
        ] {
            assert!(!SCRIPT.contains(forbidden), "{forbidden}");
        }
        let host_check = SCRIPT
            .find("if (!YOUTUBE_HOSTS.has(location.hostname))")
            .unwrap();
        let first_change = SCRIPT.find("Object.defineProperty(window").unwrap();
        assert!(host_check < first_change);
        for host in YOUTUBE_HOSTS {
            assert!(SCRIPT.contains(&format!("\"{host}\"")), "{host}");
        }
    }
}
