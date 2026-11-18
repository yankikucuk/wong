//! Quitting and opening wong again, for a change that only a fresh start
//! fully applies (a proxy change: connections WebKit already keeps open
//! go on without the new proxy; ADR 0037).
//!
//! A small shell waits for this process to end and then starts wong
//! again: the app bundle through `open`, or, for a development build
//! without a bundle, the executable itself. The new run restores the
//! saved windows like any launch. When the quit is cancelled (the
//! question about unfinished downloads), the shell gives up after a
//! minute instead of starting wong at some later quit.

use objc2_app_kit::NSApplication;
use objc2_foundation::{MainThreadMarker, NSBundle};

/// How long the shell waits for wong to end, in tenths of a second.
const WAIT_STEPS: u32 = 600;

/// Waits for process `$1` to end, then runs the rest of its arguments.
/// Paths are passed as arguments, never put into the script's text.
const WAIT_THEN_START_SCRIPT: &str = r#"pid="$1"; steps="$2"; shift 2
while [ "$steps" -gt 0 ]; do
  kill -0 "$pid" 2>/dev/null || exec "$@"
  sleep 0.1
  steps=$((steps - 1))
done"#;

/// Quits wong (asking about unfinished downloads as any quit does) and
/// starts it again once this process has ended.
pub fn relaunch(mtm: MainThreadMarker) {
    let bundle_path = NSBundle::mainBundle().bundlePath().to_string();
    let start: Vec<String> = if bundle_path.ends_with(".app") {
        vec!["/usr/bin/open".into(), "-n".into(), bundle_path]
    } else {
        match std::env::current_exe() {
            Ok(executable) => vec![executable.to_string_lossy().into_owned()],
            Err(_) => return,
        }
    };
    let spawned = std::process::Command::new("/bin/sh")
        .arg("-c")
        .arg(WAIT_THEN_START_SCRIPT)
        .arg("wong-relaunch")
        .arg(std::process::id().to_string())
        .arg(WAIT_STEPS.to_string())
        .args(&start)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    if spawned.is_ok() {
        NSApplication::sharedApplication(mtm).terminate(None);
    }
}
