//! Asking the person at the Mac to prove they own it before a password is
//! shown or handed out (project decision 80, 2A; ADR 0048, "The lock").
//!
//! [`LocalAuthenticator`] asks LocalAuthentication for device-owner
//! authentication: Touch ID, or the Mac's password when there is no Touch
//! ID or it fails. The system draws the prompt, so a page cannot imitate
//! or answer it. `LAContext` is called through the Objective-C runtime
//! (the framework is linked below); no crate outside the objc2 family is
//! needed.
//!
//! Debug builds started with [`TEST_AUTHENTICATOR_ARGUMENT`] use
//! [`TestAuthenticator`] instead, which says yes without any prompt (or no,
//! while the file named by `--wong-test-authenticator-refuse-file=` exists)
//! and logs each request, so a test run never shows the owner a Touch ID
//! sheet. It does not exist in release builds (`#[cfg(debug_assertions)]`).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use block2::RcBlock;
use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2_foundation::{NSError, NSOperationQueue, NSString};

use crate::model::passwords::lock::Authenticator;

// LAContext lives in LocalAuthentication.framework, which wong links
// itself because no binding crate is used.
#[link(name = "LocalAuthentication", kind = "framework")]
unsafe extern "C" {}

/// `LAPolicyDeviceOwnerAuthentication`: biometry, a watch, or the
/// account's password.
const DEVICE_OWNER_AUTHENTICATION: isize = 2;

/// A prompt on screen: its `LAContext`, kept alive until the answer, and
/// what to do with the answer.
type PendingPrompt = (Retained<AnyObject>, Box<dyn FnOnce(bool)>);

thread_local! {
    /// Prompts on screen by request number. Main thread only.
    static PENDING: RefCell<HashMap<u64, PendingPrompt>> = RefCell::new(HashMap::new());
    static NEXT_REQUEST: Cell<u64> = const { Cell::new(1) };
}

/// The real authenticator: LocalAuthentication's device-owner prompt.
pub struct LocalAuthenticator;

impl Authenticator for LocalAuthenticator {
    fn authenticate(&self, reason: &str, done: Box<dyn FnOnce(bool)>) {
        let Some(class) = AnyClass::get(c"LAContext") else {
            done(false);
            return;
        };
        // SAFETY: `+new` on an NSObject subclass returns a +1 object.
        let context: Option<Retained<AnyObject>> = unsafe { msg_send![class, new] };
        let Some(context) = context else {
            done(false);
            return;
        };
        let request = NEXT_REQUEST.get();
        NEXT_REQUEST.set(request + 1);
        PENDING.with_borrow_mut(|pending| pending.insert(request, (context.clone(), done)));
        // LocalAuthentication answers on a queue of its own; the answer is
        // carried to the main thread, where the gate and the UI live.
        let reply = RcBlock::new(move |passed: Bool, _error: *mut NSError| {
            let passed = passed.as_bool();
            let on_main = RcBlock::new(move || answer(request, passed));
            // SAFETY: the block captures only a number and a bool, both
            // safe to send; the main queue runs it on the main thread.
            unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&on_main) };
        });
        let reason = NSString::from_str(reason);
        // SAFETY: `evaluatePolicy:localizedReason:reply:` takes an
        // NSInteger policy, a non-empty NSString and a block of
        // `(BOOL, NSError *)`.
        unsafe {
            let _: () = msg_send![
                &*context,
                evaluatePolicy: DEVICE_OWNER_AUTHENTICATION,
                localizedReason: &*reason,
                reply: &*reply
            ];
        }
    }
}

/// Hands the answer to request `request` to whoever asked, on the main
/// thread, and lets its context go.
fn answer(request: u64, passed: bool) {
    let entry = PENDING.with_borrow_mut(|pending| pending.remove(&request));
    if let Some((_context, done)) = entry {
        done(passed);
    }
}

/// The launch argument that makes a debug build use [`TestAuthenticator`].
#[cfg(debug_assertions)]
pub const TEST_AUTHENTICATOR_ARGUMENT: &str = "--wong-test-authenticator";

/// Debug builds only: says yes at once, without a prompt, and writes each
/// request to standard error so a test can count them.
#[cfg(debug_assertions)]
pub struct TestAuthenticator;

#[cfg(debug_assertions)]
impl Authenticator for TestAuthenticator {
    fn authenticate(&self, reason: &str, done: Box<dyn FnOnce(bool)>) {
        if refusal_requested() {
            eprintln!("wong test authenticator: refused \"{reason}\"");
            done(false);
            return;
        }
        eprintln!("wong test authenticator: approved \"{reason}\"");
        done(true);
    }
}

/// Debug builds only: the launch argument naming a file whose presence
/// makes [`TestAuthenticator`] refuse, as a cancelled Touch ID would (the
/// GUI check of decision 84's cancel path). The path is never logged.
#[cfg(debug_assertions)]
const TEST_REFUSE_ARGUMENT: &str = "--wong-test-authenticator-refuse-file=";

/// Whether the refusal file named at launch exists now.
#[cfg(debug_assertions)]
fn refusal_requested() -> bool {
    std::env::args()
        .find_map(|argument| {
            argument
                .strip_prefix(TEST_REFUSE_ARGUMENT)
                .map(std::path::PathBuf::from)
        })
        .is_some_and(|file| file.exists())
}

/// Whether this debug build was started with
/// [`TEST_AUTHENTICATOR_ARGUMENT`].
#[cfg(debug_assertions)]
pub fn test_authenticator_requested() -> bool {
    std::env::args().any(|argument| argument == TEST_AUTHENTICATOR_ARGUMENT)
}

/// The authenticator wong uses: LocalAuthentication, or in a debug build
/// started for tests, the test one.
pub fn system_authenticator() -> Box<dyn Authenticator> {
    #[cfg(debug_assertions)]
    if test_authenticator_requested() {
        eprintln!("wong: the test authenticator replaces LocalAuthentication");
        return Box::new(TestAuthenticator);
    }
    Box::new(LocalAuthenticator)
}

impl Authenticator for Box<dyn Authenticator> {
    fn authenticate(&self, reason: &str, done: Box<dyn FnOnce(bool)>) {
        (**self).authenticate(reason, done);
    }
}
