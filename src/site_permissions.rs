//! Remembered camera and microphone decisions per site (project decision
//! 30, 7g).
//!
//! When a page asks for the camera or microphone, wong asks the user; with
//! "Remember my decision" the answer is stored here and reused for that
//! site. Private windows never store answers. Location is not offered:
//! WebKit only exposes it on macOS through private interfaces, so wong
//! leaves it at WebKit's default, which refuses every request.
//!
//! Entries are stored in `NSUserDefaults` as `"camera:example.com" =
//! "allow"`, readable with `defaults read`. The parsing is pure Rust and
//! tested; `settings` does the storing.

/// Something a site can ask to use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Capability {
    Camera,
    Microphone,
}

impl Capability {
    pub const ALL: [Capability; 2] = [Capability::Camera, Capability::Microphone];

    fn code(self) -> &'static str {
        match self {
            Capability::Camera => "camera",
            Capability::Microphone => "microphone",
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
    pub fn code(self) -> &'static str {
        match self {
            Decision::Allow => "allow",
            Decision::Deny => "deny",
        }
    }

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
    pub site: String,
    pub capability: Capability,
    pub decision: Decision,
}

/// The storage key for a site and capability.
pub fn key(site: &str, capability: Capability) -> String {
    format!("{}:{site}", capability.code())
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

/// The answer for a request needing all of `capabilities`, from the saved
/// decisions: any saved "deny" denies, all saved "allow" allows, anything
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_round_trip() {
        let entry = parse_entry(&key("meet.example.com", Capability::Camera), "allow").unwrap();
        assert_eq!(entry.site, "meet.example.com");
        assert_eq!(entry.capability, Capability::Camera);
        assert_eq!(entry.decision, Decision::Allow);
        assert_eq!(parse_entry("location:example.com", "allow"), None);
        assert_eq!(parse_entry("camera:example.com", "maybe"), None);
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
