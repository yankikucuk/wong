//! Fetching live folders' entries (project decision 39; see
//! `live_folders`).
//!
//! Requests go through `own_requests`: no cookies, cache or stored
//! credentials, https only. GitHub sources carry the user's token when they
//! signed in to GitHub (`github_auth`, decision 42), so private
//! repositories show; nothing else ever does. Entries are kept in memory
//! only and fetched again at launch, every 30 minutes, and on Refresh.
//!
//! While a folder is fetched again its entries stay as they are, and a
//! fetch that fails is tried again after a minute. Times are wall-clock
//! times, so the half hour also passes while the Mac sleeps (ADR 0035,
//! F20). The bookkeeping ([`FetchBook`]) takes the time as an argument
//! and is tested without the network.

use crate::services::change_notices::{self, Change};
use std::cell::RefCell;
use std::collections::HashMap;

use crate::model::live_folders::{Item, LiveFolder, Source};
use crate::services::own_requests::{self, Request};

/// How often entries are fetched again, in seconds.
const REFRESH_INTERVAL_SECONDS: i64 = 30 * 60;

/// How long after a failed fetch the next one is tried, in seconds. The
/// timer that asks runs once a minute.
const RETRY_INTERVAL_SECONDS: i64 = 60;

/// After this many seconds a fetch that never answered is given up and
/// may be started again. Requests time out after 20 seconds
/// (`own_requests`), so this only guards against an answer that got lost.
const LOST_ANSWER_SECONDS: i64 = 2 * 60;

/// Where a live folder's entries stand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FetchState {
    /// The first fetch is on its way; there is nothing to show yet.
    Loading,
    /// The entries of the last fetch that worked.
    Ready(Vec<Item>),
    /// The last fetch failed and there are no earlier entries; the
    /// folder shows a short note.
    Failed,
}

/// One folder's place in the [`FetchBook`].
struct Entry {
    /// What the folder shows.
    state: FetchState,
    /// A fetch is on its way.
    in_flight: bool,
    /// The last fetch failed (the entries shown, if any, are older).
    last_failed: bool,
    /// When the last fetch started, in seconds since 1970.
    started_at: i64,
    /// The source fetched, so a changed source is fetched again.
    source: Source,
}

/// The fetched entries of every live folder, by folder id.
#[derive(Default)]
struct FetchBook {
    entries: HashMap<String, Entry>,
}

impl FetchBook {
    /// What folder `id` shows; `None` when it was never fetched.
    fn state(&self, id: &str) -> Option<FetchState> {
        self.entries.get(id).map(|entry| entry.state.clone())
    }

    /// Whether folder `id` with `source` should be fetched at `now`: it
    /// was never fetched, its source changed, its last fetch failed a
    /// while ago, or its entries are older than the refresh interval.
    fn is_due(&self, id: &str, source: &Source, now: i64) -> bool {
        let Some(entry) = self.entries.get(id) else {
            return true;
        };
        if entry.source != *source {
            return true;
        }
        // A clock that was set back makes the age negative; the entries
        // are then fetched rather than kept for an unknown time.
        let age = now - entry.started_at;
        let wait = if entry.in_flight {
            LOST_ANSWER_SECONDS
        } else if entry.last_failed {
            RETRY_INTERVAL_SECONDS
        } else {
            REFRESH_INTERVAL_SECONDS
        };
        age < 0 || age >= wait
    }

    /// A fetch of `id` starts at `now`. Entries fetched earlier from the
    /// same source stay on show meanwhile; replacing them with the
    /// loading note made them vanish every half hour, and a click in
    /// that moment did nothing.
    fn begin(&mut self, id: &str, source: &Source, now: i64) {
        let kept = self
            .entries
            .remove(id)
            .filter(|entry| entry.source == *source)
            .map(|entry| entry.state)
            .filter(|state| matches!(state, FetchState::Ready(_)));
        self.entries.insert(
            id.to_string(),
            Entry {
                state: kept.unwrap_or(FetchState::Loading),
                in_flight: true,
                last_failed: false,
                started_at: now,
                source: source.clone(),
            },
        );
    }

    /// The fetch of `id` from `source` ended with `items` (`None`: it
    /// failed). Returns whether the answer was used: one for a folder
    /// that was removed meanwhile, or whose source changed, is dropped
    /// (it used to bring the removed folder's entry back).
    fn finish(&mut self, id: &str, source: &Source, items: Option<Vec<Item>>) -> bool {
        let Some(entry) = self
            .entries
            .get_mut(id)
            .filter(|entry| entry.source == *source)
        else {
            return false;
        };
        entry.in_flight = false;
        entry.last_failed = items.is_none();
        match items {
            Some(items) => entry.state = FetchState::Ready(items),
            // Earlier entries are better than a note; they are tried
            // again soon.
            None if matches!(entry.state, FetchState::Ready(_)) => {}
            None => entry.state = FetchState::Failed,
        }
        true
    }

    /// Drops folder `id`; a late answer for it is then ignored.
    fn forget(&mut self, id: &str) {
        self.entries.remove(id);
    }
}

thread_local! {
    static BOOK: RefCell<FetchBook> = RefCell::new(FetchBook::default());
}

/// The entries of live folder `id` as last fetched (`None`: never asked).
pub fn state(id: &str) -> Option<FetchState> {
    BOOK.with_borrow(|book| book.state(id))
}

/// Fetches every live folder that was never fetched, changed source,
/// failed a minute ago or is older than the refresh interval. A timer and
/// the windows call this.
pub fn refresh_due(folders: &[LiveFolder]) {
    let now = crate::services::library::now();
    for folder in folders {
        if BOOK.with_borrow(|book| book.is_due(&folder.id, &folder.source, now)) {
            fetch(folder);
        }
    }
}

/// Fetches `folder` now (its menu's Refresh).
pub fn fetch(folder: &LiveFolder) {
    let now = crate::services::library::now();
    BOOK.with_borrow_mut(|book| book.begin(&folder.id, &folder.source, now));
    let mut request = Request::get(folder.source.request_address());
    if matches!(
        folder.source,
        Source::GitHubIssues { .. } | Source::GitHubPullRequests { .. }
    ) {
        request = request.header("Accept", "application/vnd.github+json");
        if let Some(token) = crate::services::github_auth::token() {
            request = request.header("Authorization", &format!("Bearer {token}"));
        }
    }
    let id = folder.id.clone();
    let source = folder.source.clone();
    own_requests::send(request, move |response| {
        // `own_requests` stops at its size limit and `Source::parse`
        // refuses a body over the live folders' own, so the size needs no
        // check here.
        let items = response
            .filter(|response| response.is_success())
            .and_then(|response| source.parse(&response.body).ok());
        if BOOK.with_borrow_mut(|book| book.finish(&id, &source, items)) {
            change_notices::post(Change::LiveFolders);
        }
    });
}

/// Signing in or out of GitHub changes what GitHub folders may show: they
/// are fetched again.
pub fn refetch_github() {
    for folder in crate::services::settings::live_folders().list {
        if matches!(
            folder.source,
            Source::GitHubIssues { .. } | Source::GitHubPullRequests { .. }
        ) {
            fetch(&folder);
        }
    }
}

/// Forgets the entries of a removed live folder.
pub fn forget(id: &str) {
    BOOK.with_borrow_mut(|book| book.forget(id));
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: i64 = 1_794_000_000;

    fn feed(address: &str) -> Source {
        Source::Feed {
            address: address.to_string(),
        }
    }

    fn items(title: &str) -> Vec<Item> {
        vec![Item {
            title: title.to_string(),
            address: "https://news.example/1".to_string(),
        }]
    }

    #[test]
    fn entries_stay_on_show_while_they_are_fetched_again() {
        let source = feed("https://news.example/feed");
        let mut book = FetchBook::default();
        assert!(book.is_due("f", &source, START));
        book.begin("f", &source, START);
        assert_eq!(book.state("f"), Some(FetchState::Loading));
        assert!(book.finish("f", &source, Some(items("First"))));

        // Half an hour later the folder is due; its entries stay.
        let later = START + REFRESH_INTERVAL_SECONDS;
        assert!(!book.is_due("f", &source, later - 1));
        assert!(book.is_due("f", &source, later));
        book.begin("f", &source, later);
        assert_eq!(book.state("f"), Some(FetchState::Ready(items("First"))));
        // Asked again while the fetch runs: not started twice.
        assert!(!book.is_due("f", &source, later + 5));
        assert!(book.finish("f", &source, Some(items("Second"))));
        assert_eq!(book.state("f"), Some(FetchState::Ready(items("Second"))));
    }

    #[test]
    fn a_failed_fetch_is_tried_again_after_a_minute() {
        let source = feed("https://news.example/feed");
        let mut book = FetchBook::default();
        book.begin("f", &source, START);
        assert!(book.finish("f", &source, None));
        assert_eq!(book.state("f"), Some(FetchState::Failed));
        assert!(!book.is_due("f", &source, START + RETRY_INTERVAL_SECONDS - 1));
        assert!(book.is_due("f", &source, START + RETRY_INTERVAL_SECONDS));

        // A failed refresh keeps the earlier entries and retries soon.
        book.begin("f", &source, START + 60);
        book.finish("f", &source, Some(items("First")));
        let later = START + 60 + REFRESH_INTERVAL_SECONDS;
        book.begin("f", &source, later);
        assert!(book.finish("f", &source, None));
        assert_eq!(book.state("f"), Some(FetchState::Ready(items("First"))));
        assert!(book.is_due("f", &source, later + RETRY_INTERVAL_SECONDS));
    }

    #[test]
    fn answers_for_removed_or_changed_folders_are_dropped() {
        let source = feed("https://news.example/feed");
        let mut book = FetchBook::default();
        book.begin("f", &source, START);
        book.forget("f");
        assert!(!book.finish("f", &source, Some(items("Late"))));
        assert_eq!(book.state("f"), None);

        // The source was edited while the old one was being fetched.
        let edited = feed("https://other.example/feed");
        book.begin("f", &source, START);
        assert!(book.is_due("f", &edited, START + 1));
        book.begin("f", &edited, START + 1);
        assert!(!book.finish("f", &source, Some(items("Old source"))));
        assert_eq!(book.state("f"), Some(FetchState::Loading));
        assert!(book.finish("f", &edited, Some(items("New source"))));
    }

    #[test]
    fn a_lost_answer_or_a_clock_set_back_does_not_block_a_folder() {
        let source = feed("https://news.example/feed");
        let mut book = FetchBook::default();
        book.begin("f", &source, START);
        assert!(!book.is_due("f", &source, START + LOST_ANSWER_SECONDS - 1));
        assert!(book.is_due("f", &source, START + LOST_ANSWER_SECONDS));
        book.finish("f", &source, Some(items("First")));
        assert!(book.is_due("f", &source, START - 3600));
    }
}
