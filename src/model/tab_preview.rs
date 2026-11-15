//! When a tab's hover preview may show and what it holds (decision 57,
//! ADR 0036 "Tab preview on hover").
//!
//! Resting the pointer on a tab that is not the shown one brings up a
//! small card with the page's title, its host and, for an awake tab, a
//! picture of the page. The window controller
//! (`browser_window::tab_preview`) does the showing; these are its
//! rules. Pure and tested.

/// How long the pointer rests on a tab before its preview shows.
pub const HOVER_DELAY_SECONDS: f64 = 0.5;

/// How wide the picture of the page is asked for, in points: enough for
/// the card on a Retina display, far less than the page.
pub const SNAPSHOT_WIDTH: f64 = 280.0;

/// How long the card takes to appear, in seconds, when things may move.
const FADE_SECONDS: f64 = 0.12;

/// What is known when a preview would show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hover {
    /// Settings > Tabs > "Show a preview when the pointer rests on a
    /// tab".
    pub previews_enabled: bool,
    /// The tab is on screen already (selected, or a pane of the shown
    /// split view): a preview would show what is beside it.
    pub tab_is_shown: bool,
    /// The pointer is still on the tab's row.
    pub pointer_on_tab: bool,
    /// A mouse button is down: a click or a drag is under way.
    pub button_down: bool,
}

/// Whether the preview may show, and stay, for `hover`.
pub fn may_show(hover: Hover) -> bool {
    hover.previews_enabled && !hover.tab_is_shown && hover.pointer_on_tab && !hover.button_down
}

/// Whether the card gets a picture of the page. Only an awake tab has a
/// page to take one of; a sleeping tab is never woken for a preview.
pub fn shows_picture(tab_is_asleep: bool) -> bool {
    !tab_is_asleep
}

/// How long the card fades in: not at all with Reduce Motion on.
pub fn fade_seconds(reduce_motion: bool) -> f64 {
    if reduce_motion { 0.0 } else { FADE_SECONDS }
}

/// The card's second line: the page's host without a leading `www.`.
/// Nothing for a page that has none (wong's own pages, local files) and
/// when the `title` above it already is the host (a tab that has not
/// loaded yet), so the card does not say the same thing twice.
pub fn host_line(host: Option<&str>, title: &str) -> Option<String> {
    let host = host?.trim().trim_end_matches('.');
    let host = host.strip_prefix("www.").unwrap_or(host);
    (!host.is_empty() && host != title.trim()).then(|| host.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const RESTING: Hover = Hover {
        previews_enabled: true,
        tab_is_shown: false,
        pointer_on_tab: true,
        button_down: false,
    };

    #[test]
    fn a_preview_shows_for_a_hidden_tab_under_a_resting_pointer() {
        assert!(may_show(RESTING));
    }

    #[test]
    fn no_preview_when_switched_off_shown_left_or_pressed() {
        assert!(!may_show(Hover {
            previews_enabled: false,
            ..RESTING
        }));
        assert!(!may_show(Hover {
            tab_is_shown: true,
            ..RESTING
        }));
        assert!(!may_show(Hover {
            pointer_on_tab: false,
            ..RESTING
        }));
        assert!(!may_show(Hover {
            button_down: true,
            ..RESTING
        }));
    }

    #[test]
    fn a_sleeping_tab_gets_no_picture() {
        assert!(shows_picture(false));
        assert!(!shows_picture(true));
    }

    #[test]
    fn reduce_motion_takes_the_fade_away() {
        assert!(fade_seconds(false) > 0.0);
        assert_eq!(fade_seconds(true), 0.0);
    }

    #[test]
    fn the_host_line_drops_www_and_is_absent_without_a_host() {
        assert_eq!(
            host_line(Some("www.example.com"), "Example").as_deref(),
            Some("example.com")
        );
        assert_eq!(
            host_line(Some("docs.example.com."), "Docs").as_deref(),
            Some("docs.example.com")
        );
        assert_eq!(host_line(Some(""), "Page"), None);
        assert_eq!(host_line(None, "Start"), None);
        // A tab titled by its host says it once.
        assert_eq!(host_line(Some("www.example.com"), "example.com"), None);
    }

    #[test]
    fn the_delay_is_about_half_a_second() {
        assert!((0.4..=0.6).contains(&HOVER_DELAY_SECONDS));
    }
}
