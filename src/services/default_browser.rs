//! "Make wong the default browser" in Settings > General (project decision
//! 35, 10f; ADR 0010).
//!
//! macOS keeps one handler per URL scheme. wong counts as the default only
//! when it handles both `http` and `https`. Becoming the default goes
//! through `NSWorkspace setDefaultApplicationAtURL:toOpenURLsWithScheme:`,
//! after which macOS itself asks the user to confirm; wong never changes it
//! silently, and only the installed `wong.app` (with its URL types in
//! Info.plist) can be chosen. The rules are pure Rust and tested; the
//! AppKit calls are thin.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSBundle, NSError, NSFileManager, NSOperationQueue, NSString, NSURL};

/// wong's bundle identifier (decision 21).
pub const BUNDLE_IDENTIFIER: &str = "com.playerberry.wong";

/// The schemes a default browser handles.
const WEB_SCHEMES: [&str; 2] = ["http", "https"];

/// The app macOS opens a scheme with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Handler {
    /// `None` when the app's bundle could not be read.
    pub bundle_identifier: Option<String>,
    /// The app's name as Finder shows it ("Safari").
    pub name: String,
}

/// What Settings shows next to the button.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DefaultBrowserState {
    /// wong handles both http and https.
    IsDefault,
    /// Another app handles web links; its name, or names when http and
    /// https go to different apps.
    Other(String),
    /// No app handles web links (unusual; a broken Launch Services
    /// database).
    NoneSet,
    /// This wong is not running from an app bundle (`cargo run`), so macOS
    /// cannot register it.
    NotInstalled,
}

impl DefaultBrowserState {
    /// Works out the state from the handlers of `http` and `https`.
    /// `is_bundled` is false for the bare binary.
    pub fn from_handlers(
        is_bundled: bool,
        http: Option<&Handler>,
        https: Option<&Handler>,
    ) -> DefaultBrowserState {
        if !is_bundled {
            return DefaultBrowserState::NotInstalled;
        }
        let is_wong = |handler: Option<&Handler>| {
            handler
                .and_then(|handler| handler.bundle_identifier.as_deref())
                .is_some_and(|identifier| identifier.eq_ignore_ascii_case(BUNDLE_IDENTIFIER))
        };
        if is_wong(http) && is_wong(https) {
            return DefaultBrowserState::IsDefault;
        }
        let mut names: Vec<&str> = [http, https]
            .into_iter()
            .flatten()
            .map(|handler| handler.name.as_str())
            .collect();
        names.dedup();
        if names.is_empty() {
            DefaultBrowserState::NoneSet
        } else {
            DefaultBrowserState::Other(names.join(", "))
        }
    }

    /// Whether the button can do anything: wong is installed and not yet
    /// the default.
    pub fn can_make_default(&self) -> bool {
        matches!(
            self,
            DefaultBrowserState::Other(_) | DefaultBrowserState::NoneSet
        )
    }
}

/// Asks macOS which apps handle web links now.
pub fn current_state() -> DefaultBrowserState {
    let workspace = NSWorkspace::sharedWorkspace();
    let handler_for = |scheme: &str| -> Option<Handler> {
        let probe = NSURL::URLWithString(&NSString::from_str(&format!("{scheme}://example.com/")))?;
        let application = workspace.URLForApplicationToOpenURL(&probe)?;
        let bundle_identifier = NSBundle::bundleWithURL(&application)
            .and_then(|bundle| bundle.bundleIdentifier())
            .map(|identifier| identifier.to_string());
        let path = application.path()?;
        let name = NSFileManager::defaultManager()
            .displayNameAtPath(&path)
            .to_string();
        Some(Handler {
            bundle_identifier,
            name: name.trim_end_matches(".app").to_string(),
        })
    };
    let http = handler_for(WEB_SCHEMES[0]);
    let https = handler_for(WEB_SCHEMES[1]);
    DefaultBrowserState::from_handlers(is_bundled(), http.as_ref(), https.as_ref())
}

/// Whether this process runs from an app bundle.
fn is_bundled() -> bool {
    NSBundle::mainBundle()
        .bundlePath()
        .to_string()
        .ends_with(".app")
}

/// A [`make_default`] call still waiting for macOS's answers: what to run
/// on each answer, and how many answers are still to come.
struct PendingRequest {
    on_done: Box<dyn Fn()>,
    answers_left: usize,
}

thread_local! {
    /// The [`make_default`] calls macOS has not answered for every scheme
    /// yet, by request number. Main thread only: `on_done` updates the
    /// interface, so it never leaves the main thread.
    static PENDING_REQUESTS: RefCell<HashMap<u64, PendingRequest>> =
        RefCell::new(HashMap::new());
    static NEXT_REQUEST: Cell<u64> = const { Cell::new(1) };
}

/// Asks macOS to make wong the handler of http and https. macOS shows its
/// own confirmation first; `on_done` runs on the main thread after each
/// scheme's answer, so Settings can show the new state. Call on the main
/// thread.
///
/// The completion handler may be called on a queue of LaunchServices'
/// own, so it captures only the request number and carries the answer to
/// the main queue (as `passwords::authenticator` does), where `on_done`
/// is kept.
pub fn make_default(on_done: impl Fn() + 'static) {
    let application: Retained<NSURL> = NSBundle::mainBundle().bundleURL();
    let workspace = NSWorkspace::sharedWorkspace();
    let request = register(Box::new(on_done), WEB_SCHEMES.len());
    for scheme in WEB_SCHEMES {
        let completion = RcBlock::new(move |error: *mut NSError| {
            // SAFETY: AppKit passes a valid error or null. NSError is
            // immutable and may be read on any thread.
            if let Some(error) = unsafe { error.as_ref() } {
                eprintln!(
                    "wong: could not become the default browser: {}",
                    error.localizedDescription()
                );
            }
            let on_main = RcBlock::new(move || answer(request));
            // SAFETY: the block captures only a number, safe to send; the
            // main queue runs it on the main thread.
            unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&on_main) };
        });
        workspace.setDefaultApplicationAtURL_toOpenURLsWithScheme_completionHandler(
            &application,
            &NSString::from_str(scheme),
            Some(&completion),
        );
    }
}

/// Keeps `on_done` until `answers` answers have arrived; returns the
/// request number the answers are carried back with.
fn register(on_done: Box<dyn Fn()>, answers: usize) -> u64 {
    let request = NEXT_REQUEST.get();
    NEXT_REQUEST.set(request + 1);
    PENDING_REQUESTS.with_borrow_mut(|pending| {
        pending.insert(
            request,
            PendingRequest {
                on_done,
                answers_left: answers,
            },
        )
    });
    request
}

/// Runs the `on_done` of `request` for one scheme's answer, on the main
/// thread, and forgets the request after its last answer.
fn answer(request: u64) {
    // Taken out while `on_done` runs, so it may start another request.
    let Some(mut pending) = PENDING_REQUESTS.with_borrow_mut(|requests| requests.remove(&request))
    else {
        return;
    };
    (pending.on_done)();
    pending.answers_left = pending.answers_left.saturating_sub(1);
    if pending.answers_left > 0 {
        PENDING_REQUESTS.with_borrow_mut(|requests| requests.insert(request, pending));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn handler(identifier: &str, name: &str) -> Handler {
        Handler {
            bundle_identifier: Some(identifier.into()),
            name: name.into(),
        }
    }

    #[test]
    fn wong_is_default_only_for_both_schemes() {
        let wong = handler(BUNDLE_IDENTIFIER, "wong");
        let safari = handler("com.apple.Safari", "Safari");
        assert_eq!(
            DefaultBrowserState::from_handlers(true, Some(&wong), Some(&wong)),
            DefaultBrowserState::IsDefault
        );
        assert_eq!(
            DefaultBrowserState::from_handlers(true, Some(&wong), Some(&safari)),
            DefaultBrowserState::Other("wong, Safari".into())
        );
        assert_eq!(
            DefaultBrowserState::from_handlers(true, Some(&safari), Some(&safari)),
            DefaultBrowserState::Other("Safari".into())
        );
    }

    #[test]
    fn the_bare_binary_cannot_become_the_default() {
        let wong = handler(BUNDLE_IDENTIFIER, "wong");
        let state = DefaultBrowserState::from_handlers(false, Some(&wong), Some(&wong));
        assert_eq!(state, DefaultBrowserState::NotInstalled);
        assert!(!state.can_make_default());
    }

    #[test]
    fn the_button_works_only_when_it_would_change_something() {
        let safari = handler("com.apple.Safari", "Safari");
        let other = DefaultBrowserState::from_handlers(true, Some(&safari), Some(&safari));
        assert!(other.can_make_default());
        let none = DefaultBrowserState::from_handlers(true, None, None);
        assert_eq!(none, DefaultBrowserState::NoneSet);
        assert!(none.can_make_default());
        assert!(!DefaultBrowserState::IsDefault.can_make_default());
    }

    #[test]
    fn each_scheme_answer_runs_on_done_once_and_the_last_forgets_it() {
        let runs = std::rc::Rc::new(Cell::new(0));
        let counted = runs.clone();
        let request = register(Box::new(move || counted.set(counted.get() + 1)), 2);
        answer(request);
        assert_eq!(runs.get(), 1);
        assert!(PENDING_REQUESTS.with_borrow(|pending| pending.contains_key(&request)));
        answer(request);
        assert_eq!(runs.get(), 2);
        assert!(PENDING_REQUESTS.with_borrow(|pending| !pending.contains_key(&request)));
        // A late or repeated answer finds nothing to run.
        answer(request);
        assert_eq!(runs.get(), 2);
    }

    #[test]
    fn handlers_without_an_identifier_are_not_wong() {
        let unknown = Handler {
            bundle_identifier: None,
            name: "wong".into(),
        };
        assert_eq!(
            DefaultBrowserState::from_handlers(true, Some(&unknown), Some(&unknown)),
            DefaultBrowserState::Other("wong".into())
        );
    }
}
