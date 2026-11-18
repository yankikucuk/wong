//! The system events that lock the password manager at once (project
//! decision 80, 2A; ADR 0048, "The lock"): the screen locking or its
//! saver starting, the displays sleeping, the Mac going to sleep, and the
//! user session being switched away. Quitting locks too
//! (`app_delegate`).
//!
//! Sleep matters twice: someone may wake the Mac in another room, and
//! Rust's `Instant`, which the timeout is measured with, reads an uptime
//! clock on macOS that does not count time asleep, so without this an
//! unlock would last its minutes of awake time however long the Mac slept.

use std::cell::OnceCell;

use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSWorkspace, NSWorkspaceScreensDidSleepNotification,
    NSWorkspaceSessionDidResignActiveNotification, NSWorkspaceWillSleepNotification,
};
use objc2_foundation::{
    MainThreadMarker, NSDistributedNotificationCenter, NSNotification,
    NSNotificationSuspensionBehavior, NSObjectProtocol, NSString,
};

/// Posted by the login window when the screen locks.
const SCREEN_LOCKED: &str = "com.apple.screenIsLocked";
/// Posted when the screen saver starts.
const SCREEN_SAVER_STARTED: &str = "com.apple.screensaver.didstart";

thread_local! {
    static OBSERVER: OnceCell<Retained<LockEventObserver>> = const { OnceCell::new() };
}

define_class!(
    /// Receives the notifications and locks the manager.
    // SAFETY: NSObject has no subclassing requirements; no Drop impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongPasswordLockEvents"]
    struct LockEventObserver;

    unsafe impl NSObjectProtocol for LockEventObserver {}

    impl LockEventObserver {
        #[unsafe(method(lockPasswords:))]
        fn lock_passwords(&self, notification: &NSNotification) {
            crate::services::crash_journal::note("passwords locked");
            let _ = notification;
            super::lock_now();
        }
    }
);

impl LockEventObserver {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

/// Starts listening; call once at launch.
pub fn start(mtm: MainThreadMarker) {
    OBSERVER.with(|cell| {
        cell.get_or_init(|| {
            let observer = LockEventObserver::new(mtm);
            let workspace_center = NSWorkspace::sharedWorkspace().notificationCenter();
            for name in [
                // SAFETY: AppKit's notification names live for the process.
                unsafe { NSWorkspaceWillSleepNotification },
                unsafe { NSWorkspaceScreensDidSleepNotification },
                unsafe { NSWorkspaceSessionDidResignActiveNotification },
            ] {
                // SAFETY: the observer lives for the process (kept in
                // OBSERVER) and answers the selector.
                unsafe {
                    workspace_center.addObserver_selector_name_object(
                        &observer,
                        sel!(lockPasswords:),
                        Some(name),
                        None,
                    );
                }
            }
            let distributed = NSDistributedNotificationCenter::defaultCenter();
            for name in [SCREEN_LOCKED, SCREEN_SAVER_STARTED] {
                // SAFETY: as above.
                unsafe {
                    // Delivered at once even while wong is in the
                    // background (where macOS would otherwise hold
                    // distributed notifications back): the screen locking
                    // must lock wong now (security review L3).
                    distributed.addObserver_selector_name_object_suspensionBehavior(
                        &observer,
                        sel!(lockPasswords:),
                        Some(&NSString::from_str(name)),
                        None,
                        NSNotificationSuspensionBehavior::DeliverImmediately,
                    );
                }
            }
            observer
        });
    });
}
