//! Fetching live folders' entries (project decision 39; see
//! `live_folders`).
//!
//! Requests go through `own_requests`: no cookies, cache or stored
//! credentials, https only. GitHub sources carry the user's token when they
//! signed in to GitHub (`github_auth`, decision 42), so private
//! repositories show; nothing else ever does. Entries are kept in memory
//! only and fetched again at launch, every 30 minutes, and on Refresh.

use crate::services::change_notices::{self, Change};
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::model::live_folders::{Item, LiveFolder, MAXIMUM_RESPONSE_BYTES, Source};
use crate::services::own_requests::{self, Request};

/// How often entries are fetched again.
const REFRESH_INTERVAL: Duration = Duration::from_secs(30 * 60);

/// Where a live folder's entries stand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FetchState {
    Loading,
    Ready(Vec<Item>),
    /// The last fetch failed; the folder shows a short note.
    Failed,
}

struct Entry {
    state: FetchState,
    /// When the last fetch started.
    started: Instant,
    /// The source fetched, so a changed source is fetched again.
    source: Source,
}

thread_local! {
    static ENTRIES: RefCell<HashMap<String, Entry>> = RefCell::new(HashMap::new());
}

/// The entries of live folder `id` as last fetched (`None`: never asked).
pub fn state(id: &str) -> Option<FetchState> {
    ENTRIES.with_borrow(|entries| entries.get(id).map(|entry| entry.state.clone()))
}

/// Fetches every live folder that was never fetched, changed source, or
/// is older than the refresh interval. A timer and the windows call this.
pub fn refresh_due(folders: &[LiveFolder]) {
    for folder in folders {
        let due = ENTRIES.with_borrow(|entries| match entries.get(&folder.id) {
            None => true,
            Some(entry) => {
                entry.source != folder.source || entry.started.elapsed() > REFRESH_INTERVAL
            }
        });
        if due {
            fetch(folder);
        }
    }
}

/// Fetches `folder` now (its menu's Refresh).
pub fn fetch(folder: &LiveFolder) {
    set_state(&folder.id, &folder.source, FetchState::Loading);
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
        let items = response
            .filter(|response| {
                response.is_success() && response.body.len() <= MAXIMUM_RESPONSE_BYTES
            })
            .and_then(|response| source.parse(&response.body).ok());
        let state = items.map_or(FetchState::Failed, FetchState::Ready);
        set_state(&id, &source, state);
        change_notices::post(Change::LiveFolders);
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
    ENTRIES.with_borrow_mut(|entries| {
        entries.remove(id);
    });
}

fn set_state(id: &str, source: &Source, state: FetchState) {
    ENTRIES.with_borrow_mut(|entries| {
        let started = match (&state, entries.get(id)) {
            // Only starting a fetch moves the clock.
            (FetchState::Loading, _) | (_, None) => Instant::now(),
            (_, Some(entry)) => entry.started,
        };
        entries.insert(
            id.to_string(),
            Entry {
                state,
                started,
                source: source.clone(),
            },
        );
    });
}
