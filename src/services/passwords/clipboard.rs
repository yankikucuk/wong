//! Copying a password or a verification code to the pasteboard (ADR 0048,
//! "Data flow"; ADR 0049, "Delivery"): Copy and Copy Code in Settings >
//! Passwords, and the copy of a login's code right after a password fill
//! the user chose.
//!
//! The copy stays on this Mac (`NSPasteboardContentsCurrentHostOnly`, so
//! Universal Clipboard does not carry it to other devices).
//!
//! The password is marked `org.nspasteboard.ConcealedType`, the
//! convention clipboard managers follow to leave it out of their history,
//! and `org.nspasteboard.TransientType`, which asks them not to keep it at
//! all. After [`CLEAR_AFTER_SECONDS`] the pasteboard is emptied, unless
//! something else was copied meanwhile (its change count moved on), so
//! wong never wipes what the user copied next.

use block2::RcBlock;
use objc2_app_kit::{NSPasteboard, NSPasteboardContentsOptions, NSPasteboardTypeString};
use objc2_foundation::{NSString, NSTimer};

use crate::model::passwords::secret::Secret;

/// How long a copied password stays on the pasteboard.
pub const CLEAR_AFTER_SECONDS: f64 = 60.0;

/// Marks content clipboard managers must not show (nspasteboard.org).
const CONCEALED_TYPE: &str = "org.nspasteboard.ConcealedType";
/// Marks content clipboard managers must not keep (nspasteboard.org).
const TRANSIENT_TYPE: &str = "org.nspasteboard.TransientType";

thread_local! {
    /// The pasteboard's change count right after wong's last copy, until
    /// the copy is cleared. Main thread only.
    static LAST_COPY: std::cell::Cell<Option<isize>> = const { std::cell::Cell::new(None) };
}

/// Empties the pasteboard when it still holds the password wong copied
/// last (nothing was copied since): called when wong quits, so a copy
/// does not outlive the app (security review L2).
pub fn clear_on_quit() {
    if let Some(written) = LAST_COPY.take() {
        let pasteboard = NSPasteboard::generalPasteboard();
        if pasteboard.changeCount() == written {
            pasteboard.clearContents();
        }
    }
}

/// Puts `password` on the general pasteboard, marked concealed, and
/// clears it after a minute.
pub fn copy_concealed(password: &Secret) {
    let pasteboard = NSPasteboard::generalPasteboard();
    let concealed = NSString::from_str(CONCEALED_TYPE);
    let transient = NSString::from_str(TRANSIENT_TYPE);
    // SAFETY: AppKit's pasteboard type constant lives for the process.
    let string_type = unsafe { NSPasteboardTypeString };
    // This Mac only: no Universal Clipboard hand-off to other devices
    // (security review L1). It also removes what was there before.
    pasteboard.prepareForNewContentsWithOptions(NSPasteboardContentsOptions::CurrentHostOnly);
    pasteboard.setString_forType(&NSString::from_str(password.expose()), string_type);
    pasteboard.setString_forType(&NSString::from_str(""), &concealed);
    pasteboard.setString_forType(&NSString::from_str(""), &transient);
    let written = pasteboard.changeCount();
    LAST_COPY.set(Some(written));
    let clear = RcBlock::new(move |_timer| {
        let pasteboard = NSPasteboard::generalPasteboard();
        if pasteboard.changeCount() == written {
            pasteboard.clearContents();
        }
        if LAST_COPY.get() == Some(written) {
            LAST_COPY.set(None);
        }
    });
    // SAFETY: a one-shot timer on the main run loop; the block captures a
    // number only.
    unsafe {
        let _ = NSTimer::scheduledTimerWithTimeInterval_repeats_block(
            CLEAR_AFTER_SECONDS,
            false,
            &clear,
        );
    }
}
