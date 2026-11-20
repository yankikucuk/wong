//! Remembered camera, microphone, location and download decisions per
//! site (project decisions 30, 31 and 53).
//!
//! When a page asks for the camera or microphone, wong asks the user; with
//! "Remember my decision" the answer is stored here and reused for that
//! site. Private windows never store answers and never use stored ones
//! ([`answer_for_window`]): they ask every time. Location requests are refused
//! unless the user switched location to "Ask" in Settings; then they work
//! like camera requests (WebKit's public delegate for this is new in
//! macOS 27). Downloads are asked about the first time a site starts one
//! (decision 53b), so a page cannot fill the Downloads folder on its own.
//!
//! Answers are kept per origin (scheme, host and port; decision 53c), the
//! same boundary browsers use to keep sites apart: an answer given to
//! `https://example.com` says nothing about `https://example.com:8443`
//! or `https://www.example.com`.
//!
//! Entries are stored in `NSUserDefaults` as
//! `"camera:https://example.com" = "allow"`, readable with `defaults
//! read`. Entries from before decision 53c name a bare host
//! (`"camera:example.com"`); [`migrated`] turns them into the https
//! origin of that host. The parsing is pure Rust and tested; `settings`
//! does the storing.

/// Something a site can ask to use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Capability {
    Camera,
    Microphone,
    Location,
    /// Saving files into the Downloads folder.
    Downloads,
}

impl Capability {
    /// Every capability; stored codes are looked up among them.
    pub const ALL: [Capability; 4] = [
        Capability::Camera,
        Capability::Microphone,
        Capability::Location,
        Capability::Downloads,
    ];

    /// The capability's stable name (stored and used as an identifier).
    pub fn code(self) -> &'static str {
        match self {
            Capability::Camera => "camera",
            Capability::Microphone => "microphone",
            Capability::Location => "location",
            Capability::Downloads => "downloads",
        }
    }

    fn from_code(code: &str) -> Option<Capability> {
        Capability::ALL
            .into_iter()
            .find(|capability| capability.code() == code)
    }
}

/// A remembered answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Deny,
}

impl Decision {
    /// The decision for an answer the user gave in a permission question:
    /// `Allow` when they allowed, `Deny` when they refused. Kept here so
    /// every place that turns a dialog's yes/no into a stored answer agrees.
    pub fn from_allowed(allowed: bool) -> Decision {
        if allowed {
            Decision::Allow
        } else {
            Decision::Deny
        }
    }

    /// How the answer is stored in the settings.
    pub fn code(self) -> &'static str {
        match self {
            Decision::Allow => "allow",
            Decision::Deny => "deny",
        }
    }

    /// The answer stored as `code`; `None` for anything else, which counts
    /// as no remembered answer.
    pub fn from_code(code: &str) -> Option<Decision> {
        match code {
            "allow" => Some(Decision::Allow),
            "deny" => Some(Decision::Deny),
            _ => None,
        }
    }
}

/// One stored entry, as the Settings window lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The origin the answer is for (see [`origin`]).
    pub site: String,
    /// What the answer is about.
    pub capability: Capability,
    /// The answer.
    pub decision: Decision,
}

/// The origin of a page as answers are kept for it: `https://example.com`,
/// with the port only when it is not the scheme's own (`:8443`). `None`
/// for anything that is not a web origin (local files, internal pages):
/// nothing is remembered for those.
pub fn origin(scheme: &str, host: &str, port: Option<u16>) -> Option<String> {
    let scheme = scheme.to_ascii_lowercase();
    let default_port = match scheme.as_str() {
        "https" => 443,
        "http" => 80,
        _ => return None,
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return None;
    }
    Some(match port {
        Some(port) if port != 0 && port != default_port => format!("{scheme}://{host}:{port}"),
        _ => format!("{scheme}://{host}"),
    })
}

/// How an origin is named in questions and lists: without the scheme when
/// it is https (`example.com:8443`), in full otherwise so plain http
/// stands out.
pub fn display_name(origin: &str) -> &str {
    origin.strip_prefix("https://").unwrap_or(origin)
}

/// The storage key for an origin and capability.
pub fn key(origin: &str, capability: Capability) -> String {
    format!("{}:{origin}", capability.code())
}

/// Stored entries with every bare-host key from before decision 53c
/// rewritten to that host's https origin, and whether anything changed.
/// An https answer never widens what the old entry allowed: camera,
/// microphone and location only ever worked on secure pages.
pub fn migrated(entries: Vec<(String, String)>) -> (Vec<(String, String)>, bool) {
    let mut changed = false;
    let entries = entries
        .into_iter()
        .map(|(name, value)| match name.split_once(':') {
            Some((capability, site)) if !site.contains("://") => {
                changed = true;
                (format!("{capability}:https://{site}"), value)
            }
            _ => (name, value),
        })
        .collect();
    (entries, changed)
}

/// Reads one stored key/value pair; unknown entries are ignored.
pub fn parse_entry(key: &str, value: &str) -> Option<Entry> {
    let (capability, site) = key.split_once(':')?;
    Some(Entry {
        site: site.to_string(),
        capability: Capability::from_code(capability)?,
        decision: Decision::from_code(value)?,
    })
}

/// The answer for a request needing several capabilities, from the saved
/// `decisions` for each: any saved "deny" denies, all saved "allow" allows, anything
/// else means ask.
pub fn combined(decisions: &[Option<Decision>]) -> Option<Decision> {
    if decisions.contains(&Some(Decision::Deny)) {
        Some(Decision::Deny)
    } else if !decisions.is_empty()
        && decisions
            .iter()
            .all(|decision| *decision == Some(Decision::Allow))
    {
        Some(Decision::Allow)
    } else {
        None
    }
}

/// The stored answer a window may act on. A private window gets none,
/// whatever standard browsing remembered: a request granted or refused
/// without a question would tell the site what the person answered there,
/// which is exactly the link between the two a private window exists to
/// cut. `stored` is only called for a standard window, so a private one
/// does not even read the list.
pub fn answer_for_window(
    private_window: bool,
    stored: impl FnOnce() -> Option<Decision>,
) -> Option<Decision> {
    if private_window { None } else { stored() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_becomes_the_matching_decision() {
        assert_eq!(Decision::from_allowed(true), Decision::Allow);
        assert_eq!(Decision::from_allowed(false), Decision::Deny);
        // The stored form of a converted answer reads back as the same answer.
        for allowed in [true, false] {
            let decision = Decision::from_allowed(allowed);
            assert_eq!(Decision::from_code(decision.code()), Some(decision));
        }
    }

    #[test]
    fn a_private_window_never_uses_a_stored_answer() {
        use Decision::{Allow, Deny};
        assert_eq!(answer_for_window(false, || Some(Allow)), Some(Allow));
        assert_eq!(answer_for_window(false, || Some(Deny)), Some(Deny));
        assert_eq!(answer_for_window(false, || None), None);
        // Neither a stored grant nor a stored refusal reaches a private
        // window, and the list is not read for it at all.
        assert_eq!(
            answer_for_window(true, || panic!("a private window read stored answers")),
            None
        );
    }

    #[test]
    fn keys_round_trip() {
        let entry = parse_entry(
            &key("https://meet.example.com", Capability::Camera),
            "allow",
        )
        .unwrap();
        assert_eq!(entry.site, "https://meet.example.com");
        assert_eq!(entry.capability, Capability::Camera);
        assert_eq!(entry.decision, Decision::Allow);
        assert_eq!(
            parse_entry("location:https://example.com:8443", "allow").map(|entry| entry.site),
            Some("https://example.com:8443".to_string())
        );
        assert_eq!(
            parse_entry("downloads:https://example.com", "deny").map(|entry| entry.capability),
            Some(Capability::Downloads)
        );
        assert_eq!(parse_entry("speaker:https://example.com", "allow"), None);
        assert_eq!(parse_entry("camera:https://example.com", "maybe"), None);
    }

    #[test]
    fn origins_keep_scheme_host_and_unusual_ports_apart() {
        assert_eq!(
            origin("HTTPS", "Example.com.", Some(443)).as_deref(),
            Some("https://example.com")
        );
        assert_eq!(
            origin("https", "example.com", None).as_deref(),
            Some("https://example.com")
        );
        assert_eq!(
            origin("https", "example.com", Some(0)).as_deref(),
            Some("https://example.com")
        );
        assert_eq!(
            origin("https", "example.com", Some(8443)).as_deref(),
            Some("https://example.com:8443")
        );
        assert_eq!(
            origin("http", "example.com", Some(80)).as_deref(),
            Some("http://example.com")
        );
        assert_ne!(
            origin("https", "www.example.com", None),
            origin("https", "example.com", None)
        );
        assert_eq!(origin("file", "", None), None);
        assert_eq!(origin("wong", "start", None), None);
        assert_eq!(origin("https", "", None), None);
    }

    #[test]
    fn display_names_drop_https_only() {
        assert_eq!(display_name("https://example.com:8443"), "example.com:8443");
        assert_eq!(display_name("http://example.com"), "http://example.com");
    }

    #[test]
    fn bare_host_entries_become_https_origins_once() {
        let stored = vec![
            ("camera:example.com".to_string(), "allow".to_string()),
            (
                "location:https://maps.example".to_string(),
                "deny".to_string(),
            ),
        ];
        let (entries, changed) = migrated(stored);
        assert!(changed);
        assert_eq!(
            entries,
            vec![
                (
                    "camera:https://example.com".to_string(),
                    "allow".to_string()
                ),
                (
                    "location:https://maps.example".to_string(),
                    "deny".to_string()
                ),
            ]
        );
        let (again, changed_again) = migrated(entries.clone());
        assert!(!changed_again);
        assert_eq!(again, entries);
    }

    #[test]
    fn combined_requests_need_every_answer() {
        use Decision::{Allow, Deny};
        assert_eq!(combined(&[Some(Allow), Some(Allow)]), Some(Allow));
        assert_eq!(combined(&[Some(Allow), None]), None);
        assert_eq!(combined(&[Some(Allow), Some(Deny)]), Some(Deny));
        assert_eq!(combined(&[None]), None);
    }
}
