//! Copying a password to the pasteboard, from Settings only (ADR 0048,
//! "Data flow").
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
    let clear = RcBlock::new(move |_timer| {
        let pasteboard = NSPasteboard::generalPasteboard();
        if pasteboard.changeCount() == written {
            pasteboard.clearContents();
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
