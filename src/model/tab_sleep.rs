//! Tab sleeping (project decision 39), like Zen's tab unloading.
//!
//! A tab nobody looked at for a while gives back its memory: its web view
//! and the WebKit process behind it are released, and a fresh, empty web
//! view takes its place in the tab list. The page's back/forward history is
//! kept (WebKit's `interactionState`), so selecting the tab loads the page
//! again where it was. Shown, pinned, loading and sound-playing tabs never
//! sleep, and neither does a tab whose page holds the camera or the
//! microphone (decision 57): sleeping would end a call.
//!
//! This module is the pure part, tested: the setting and the rule.

use std::time::Duration;

/// Settings > General > Sleep tabs after.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SleepAfter {
    Never,
    Minutes(u64),
}

impl SleepAfter {
    /// In the order the Settings pop-up lists them.
    pub const CHOICES: [SleepAfter; 5] = [
        SleepAfter::Never,
        SleepAfter::Minutes(15),
        SleepAfter::Minutes(30),
        SleepAfter::Minutes(60),
        SleepAfter::Minutes(120),
    ];

    /// The setting of a fresh install.
    pub const DEFAULT: SleepAfter = SleepAfter::Minutes(30);

    /// How the setting is stored: `never` or the minutes.
    pub fn code(self) -> String {
        match self {
            SleepAfter::Never => "never".to_string(),
            SleepAfter::Minutes(minutes) => minutes.to_string(),
        }
    }

    /// The setting stored as `code`; `None` for anything else, which the
    /// caller reads as [`SleepAfter::DEFAULT`].
    pub fn from_code(code: &str) -> Option<SleepAfter> {
        if code == "never" {
            return Some(SleepAfter::Never);
        }
        // Digits only: Rust's parser would also take a leading `+`.
        if code.is_empty() || !code.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let minutes: u64 = code.parse().ok()?;
        SleepAfter::CHOICES
            .into_iter()
            .find(|choice| *choice == SleepAfter::Minutes(minutes))
    }

    fn threshold(self) -> Option<Duration> {
        match self {
            SleepAfter::Never => None,
            SleepAfter::Minutes(minutes) => Some(Duration::from_secs(minutes * 60)),
        }
    }
}

/// What the rule needs to know about one tab.
#[derive(Clone, Copy, Debug, Default)]
pub struct TabState {
    /// How long ago the tab was last on screen; `None` if never shown (a
    /// tab opened in the background), which counts from when it opened.
    pub away_for: Option<Duration>,
    /// On screen in its window.
    pub is_shown: bool,
    /// Pinned tabs never sleep.
    pub is_pinned: bool,
    /// Still loading: left awake until the page has loaded.
    pub is_loading: bool,
    /// Sleeping would stop the sound.
    pub is_playing_sound: bool,
    /// The page holds the camera or the microphone
    /// (`media_capture::TabCapture::is_capturing`).
    pub is_capturing: bool,
    /// Already asleep: nothing to do.
    pub is_asleep: bool,
}

/// Whether a tab should go to sleep now.
pub fn should_sleep(setting: SleepAfter, tab: TabState) -> bool {
    let Some(threshold) = setting.threshold() else {
        return false;
    };
    !tab.is_asleep
        && !tab.is_shown
        && !tab.is_pinned
        && !tab.is_loading
        && !tab.is_playing_sound
        && !tab.is_capturing
        && tab.away_for.is_some_and(|away| away >= threshold)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn idle(minutes: u64) -> TabState {
        TabState {
            away_for: Some(Duration::from_secs(minutes * 60)),
            ..TabState::default()
        }
    }

    #[test]
    fn a_stored_choice_is_read_from_digits_only() {
        assert_eq!(SleepAfter::from_code("30"), Some(SleepAfter::Minutes(30)));
        assert_eq!(SleepAfter::from_code("+30"), None);
        assert_eq!(SleepAfter::from_code(""), None);
    }

    #[test]
    fn idle_tabs_sleep_after_the_chosen_time() {
        let thirty = SleepAfter::Minutes(30);
        assert!(should_sleep(thirty, idle(31)));
        assert!(!should_sleep(thirty, idle(29)));
        assert!(!should_sleep(SleepAfter::Never, idle(10_000)));
    }

    #[test]
    fn some_tabs_never_sleep() {
        let thirty = SleepAfter::Minutes(30);
        for tab in [
            TabState {
                is_shown: true,
                ..idle(60)
            },
            TabState {
                is_pinned: true,
                ..idle(60)
            },
            TabState {
                is_loading: true,
                ..idle(60)
            },
            TabState {
                is_playing_sound: true,
                ..idle(60)
            },
            TabState {
                is_capturing: true,
                ..idle(60)
            },
            TabState {
                is_asleep: true,
                ..idle(60)
            },
            TabState {
                away_for: None,
                ..idle(60)
            },
        ] {
            assert!(!should_sleep(thirty, tab), "{tab:?}");
        }
    }

    #[test]
    fn codes_round_trip() {
        for choice in SleepAfter::CHOICES {
            assert_eq!(SleepAfter::from_code(&choice.code()), Some(choice));
        }
        assert_eq!(SleepAfter::from_code("7"), None);
    }
}
