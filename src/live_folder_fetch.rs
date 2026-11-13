//! Fetching live folders' entries (project decision 39; see
//! `live_folders`).
//!
//! wong's own requests go through one ephemeral `NSURLSession` that has no
//! cookie store, no cache and no credential store, so nothing the user's
//! browsing stored is sent and nothing is written to disk. Only `https`
//! responses that stay on `https` after redirects are read, up to
//! `MAXIMUM_RESPONSE_BYTES`. Entries are kept in memory only and fetched
//! again at launch, every 30 minutes, and on Refresh.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_foundation::{
    NSData, NSError, NSHTTPURLResponse, NSMutableURLRequest, NSOperationQueue, NSString, NSURL,
    NSURLResponse, NSURLSession, NSURLSessionConfiguration,
};

use crate::live_folders::{Item, LiveFolder, MAXIMUM_RESPONSE_BYTES, Source};

/// How often entries are fetched again.
const REFRESH_INTERVAL: Duration = Duration::from_secs(30 * 60);
/// How long one request may take.
const REQUEST_TIMEOUT_SECONDS: f64 = 20.0;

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
    static SESSION: RefCell<Option<Retained<NSURLSession>>> = const { RefCell::new(None) };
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
    let Some(url) = NSURL::URLWithString(&NSString::from_str(&folder.source.request_address()))
    else {
        set_state(&folder.id, &folder.source, FetchState::Failed);
        return;
    };
    set_state(&folder.id, &folder.source, FetchState::Loading);
    let request = NSMutableURLRequest::requestWithURL(&url);
    request.setTimeoutInterval(REQUEST_TIMEOUT_SECONDS);
    // GitHub's API refuses requests without a User-Agent; a plain name says
    // nothing about the system.
    request.setValue_forHTTPHeaderField(
        Some(&NSString::from_str("wong")),
        &NSString::from_str("User-Agent"),
    );
    let id = folder.id.clone();
    let source = folder.source.clone();
    let handler = RcBlock::new(
        move |data: *mut NSData, response: *mut NSURLResponse, error: *mut NSError| {
            // SAFETY: the session passes valid objects or null, on the main
            // queue (the session's delegate queue).
            let data = unsafe { data.as_ref() };
            let response = unsafe { response.as_ref() };
            let failed = !error.is_null();
            let items = if failed {
                None
            } else {
                read_response(&source, data, response)
            };
            let state = items.map_or(FetchState::Failed, FetchState::Ready);
            set_state(&id, &source, state);
            crate::browser_window::BrowserWindowController::live_folders_changed();
        },
    );
    // SAFETY: the handler matches the completion signature and is copied
    // by the session; it runs on the main queue (see `session`).
    let task = unsafe { session().dataTaskWithRequest_completionHandler(&request, &handler) };
    task.resume();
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

/// The entries in a successful `https` response, else `None`.
fn read_response(
    source: &Source,
    data: Option<&NSData>,
    response: Option<&NSURLResponse>,
) -> Option<Vec<Item>> {
    let response = response?;
    let final_scheme = response.URL().and_then(|url| url.scheme())?;
    if final_scheme.to_string() != "https" {
        return None;
    }
    let status = response
        .downcast_ref::<NSHTTPURLResponse>()
        .map(|http| http.statusCode())?;
    if !(200..300).contains(&status) {
        return None;
    }
    let data = data?;
    if data.length() > MAXIMUM_RESPONSE_BYTES {
        return None;
    }
    source.parse(&data.to_vec()).ok()
}

/// The one session for wong's own requests: no cookies, cache or stored
/// credentials; callbacks on the main queue.
fn session() -> Retained<NSURLSession> {
    SESSION.with_borrow_mut(|session| {
        session
            .get_or_insert_with(|| {
                let configuration = NSURLSessionConfiguration::ephemeralSessionConfiguration();
                configuration.setHTTPCookieStorage(None);
                configuration.setHTTPShouldSetCookies(false);
                configuration.setURLCache(None);
                configuration.setURLCredentialStorage(None);
                configuration.setTimeoutIntervalForRequest(REQUEST_TIMEOUT_SECONDS);
                // SAFETY: no delegate; the main queue outlives the session.
                unsafe {
                    NSURLSession::sessionWithConfiguration_delegate_delegateQueue(
                        &configuration,
                        None,
                        Some(&NSOperationQueue::mainQueue()),
                    )
                }
            })
            .clone()
    })
}
