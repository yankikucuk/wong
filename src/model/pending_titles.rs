//! Page titles waiting to be written to the history.
//!
//! A page may change its title long after it loaded, and some change it
//! all the time: a chat tab that alternates "(1) New message" and "Inbox"
//! once a second, a page that scrolls its title like a ticker. Each
//! change used to be one write to the database, on the main thread, for
//! as long as the tab lived (ADR 0035, F17). A title is now written once
//! it has stayed the same for [`SETTLE_TIME`]; of a title that keeps
//! changing, nothing is written until it comes to rest.
//!
//! Pure and tested; the window controller notes the changes and a timer
//! writes what [`PendingTitles::take_settled`] hands out.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// How long a title must stay unchanged before it is written.
pub const SETTLE_TIME: Duration = Duration::from_secs(1);

/// The latest title of each address that changed its title, with the time
/// of that change.
#[derive(Default)]
pub struct PendingTitles {
    waiting: HashMap<String, (String, Instant)>,
}

impl PendingTitles {
    /// The page at `address` is titled `title` as of `now`. A title that
    /// is already waiting for the address keeps its time, so reporting
    /// the same title again does not delay it.
    pub fn note(&mut self, address: &str, title: &str, now: Instant) {
        match self.waiting.get_mut(address) {
            Some((waiting_title, _)) if waiting_title == title => {}
            Some(entry) => *entry = (title.to_string(), now),
            None => {
                self.waiting
                    .insert(address.to_string(), (title.to_string(), now));
            }
        }
    }

    /// Takes out the (address, title) pairs whose title has not changed
    /// for [`SETTLE_TIME`]; the others keep waiting.
    pub fn take_settled(&mut self, now: Instant) -> Vec<(String, String)> {
        let settled: Vec<String> = self
            .waiting
            .iter()
            .filter(|(_, (_, since))| now.duration_since(*since) >= SETTLE_TIME)
            .map(|(address, _)| address.clone())
            .collect();
        settled
            .into_iter()
            .filter_map(|address| {
                let (title, _) = self.waiting.remove(&address)?;
                Some((address, title))
            })
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "https://mail.example/";

    #[test]
    fn a_title_is_handed_out_once_it_has_settled() {
        let start = Instant::now();
        let mut titles = PendingTitles::default();
        titles.note(PAGE, "Inbox", start);
        assert!(titles.take_settled(start + SETTLE_TIME / 2).is_empty());
        assert_eq!(
            titles.take_settled(start + SETTLE_TIME),
            [(PAGE.to_string(), "Inbox".to_string())]
        );
        assert!(titles.is_empty());
        assert!(titles.take_settled(start + SETTLE_TIME * 3).is_empty());
    }

    #[test]
    fn a_title_that_keeps_changing_is_written_when_it_rests() {
        let start = Instant::now();
        let step = SETTLE_TIME / 4;
        let mut titles = PendingTitles::default();
        // Ten changes, four a second: none of them is written.
        for change in 0..10u32 {
            let now = start + step * change;
            titles.note(PAGE, &format!("({change}) Inbox"), now);
            assert!(titles.take_settled(now).is_empty());
        }
        let last_change = start + step * 9;
        assert_eq!(
            titles.take_settled(last_change + SETTLE_TIME),
            [(PAGE.to_string(), "(9) Inbox".to_string())]
        );
    }

    #[test]
    fn the_same_title_again_does_not_start_the_wait_anew() {
        let start = Instant::now();
        let mut titles = PendingTitles::default();
        titles.note(PAGE, "Inbox", start);
        titles.note(PAGE, "Inbox", start + SETTLE_TIME / 2);
        assert_eq!(titles.take_settled(start + SETTLE_TIME).len(), 1);
    }

    #[test]
    fn pages_settle_on_their_own() {
        let start = Instant::now();
        let mut titles = PendingTitles::default();
        titles.note("https://a.example/", "A", start);
        titles.note("https://b.example/", "B", start + SETTLE_TIME / 2);
        assert_eq!(
            titles.take_settled(start + SETTLE_TIME),
            [("https://a.example/".to_string(), "A".to_string())]
        );
        assert!(!titles.is_empty());
        assert_eq!(titles.take_settled(start + SETTLE_TIME * 2).len(), 1);
    }
}
