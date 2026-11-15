//! The Developer switch (project decision 57, ADR 0036 "Developer tools
//! and View Source"): which pages developer tools may look into.
//!
//! WebKit lets an app mark a web view as inspectable
//! (`WKWebView.isInspectable`). Safari's Web Inspector, and any other
//! tool on this Mac that speaks WebKit's inspection protocol, can then
//! attach to the page: read it, run scripts in it, see its requests and
//! its storage. That is what a developer wants and nobody else, so it is
//! off unless the user switches it on in Settings, and a private window
//! is never inspectable whatever the switch says.
//!
//! Pure and tested.

/// Whether the pages of a window may be inspected: only with the
/// Developer switch on, and never in a private window.
pub fn pages_are_inspectable(developer_switch_on: bool, is_private_window: bool) -> bool {
    developer_switch_on && !is_private_window
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_are_inspectable_only_with_the_switch_on() {
        assert!(!pages_are_inspectable(false, false));
        assert!(pages_are_inspectable(true, false));
    }

    #[test]
    fn a_private_window_is_never_inspectable() {
        assert!(!pages_are_inspectable(true, true));
        assert!(!pages_are_inspectable(false, true));
    }
}
