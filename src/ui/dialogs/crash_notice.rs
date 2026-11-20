//! The note shown at launch after wong crashed (decision 71, ADR 0046):
//! part of the temporary crash journal, removed with it.
//!
//! `services::crash_journal` finds the crash file and acts on the answer;
//! this module only asks, because services never call `ui` (ADR 0030).
//! The note is wong's own dialog (`design::dialog_window`) and not modal:
//! the other windows keep working while it is open.

use objc2_foundation::MainThreadMarker;

use crate::localization::{Text, text};
use crate::services::crash_journal::{self, UnofferedCrash};
use crate::ui::design::dialog_window::{Dialog, DialogIcon};

/// Seconds after launch before the note is shown: the restored windows
/// are on screen by then.
const NOTICE_DELAY_SECONDS: f64 = 1.5;

/// At launch: when a crash file was written since the last one offered,
/// shows the note a moment later, offering to show the file in Finder.
/// Nothing is sent anywhere.
pub fn offer_after_crash(mtm: MainThreadMarker) {
    let Some(crash) = crash_journal::unoffered_crash() else {
        return;
    };
    let tick = block2::RcBlock::new(
        move |_timer: std::ptr::NonNull<objc2_foundation::NSTimer>| {
            show(crash.clone(), mtm);
        },
    );
    // SAFETY: a one-shot timer on the main run loop, whose block only
    // captures data owned by the block.
    let timer = unsafe {
        objc2_foundation::NSTimer::scheduledTimerWithTimeInterval_repeats_block(
            NOTICE_DELAY_SECONDS,
            false,
            &tick,
        )
    };
    // The run loop keeps the timer until it fires.
    drop(timer);
}

/// Shows the note for `crash` and remembers it as offered, whatever the
/// answer.
fn show(crash: UnofferedCrash, mtm: MainThreadMarker) {
    crash.mark_offered();
    Dialog::titled(Text::CrashNoticeTitle)
        .message(text(Text::CrashNoticeMessage))
        .icon(DialogIcon::Warning("exclamationmark.triangle"))
        .confirm(text(Text::CrashNoticeShow))
        .dismiss(text(Text::CrashNoticeLater))
        .show_floating(
            move |answer| {
                if answer.is_confirmed() {
                    crash.reveal_in_finder();
                }
            },
            mtm,
        );
}
