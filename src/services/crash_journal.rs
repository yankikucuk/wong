//! A temporary, local-only crash journal (decision 71, ADR 0046).
//!
//! When wong panics, the hook installed by [`install`] writes a plain text
//! file to `~/Library/Logs/wong/crash-<UTC time>.txt` with the panic
//! message and place, the thread, a symbolised backtrace, the version and
//! build, the macOS version, the time since launch and the last
//! [`BREADCRUMB_CAPACITY`] breadcrumbs: short notes of what the user and
//! the pages were doing, recorded by [`note`] at a few points in the app.
//! macOS's own crash report shows only the function that aborted; build
//! 212's report could not say which site was open or what was typed.
//!
//! Privacy rules (enforced here, unit tested below):
//! - A web address is recorded as its host only ([`site`]): no path, no
//!   query string, no fragment, no user name, no port, never page content.
//! - In a private window no host is recorded at all, only
//!   [`PRIVATE_WINDOW`].
//! - Typed search words are never recorded: an address field submission is
//!   recorded as the host it opens, "search", or the shortcut used
//!   ("bang !w"), see [`address_target`].
//! - As a safety net, [`note`] reduces any word that looks like a web
//!   address to its host and caps every note's length.
//!
//! Nothing leaves the Mac: the files are written with plain std I/O and
//! never read by wong except to name the newest one. Decision 5 (no crash
//! reporting) therefore holds.
//!
//! **Temporary and removable.** This file is the whole feature. Removing
//! it means deleting this file and the handful of one-line calls that use
//! it: `crash_journal::install()` in `main.rs`, `crash_notice::offer_after_crash`
//! and the `showCrashLogs:` action in `app/app_delegate.rs`, the
//! next-launch notice `ui/dialogs/crash_notice.rs` (and its `pub mod`
//! line in `ui/dialogs/mod.rs`), the Help menu item in
//! `app/main_menu.rs`, the `crash_journal::note(…)` calls (search for
//! `crash_journal::`), the `pub mod crash_journal;` line in
//! `services/mod.rs`, and the five `Text` keys whose names start with
//! `CrashNotice` or are `MenuShowCrashLogs` in `localization/`.
//!
//! Debug builds only: `WONG_CRASH_JOURNAL_DIR` points the journal at
//! another folder (tests, self-tests), and `WONG_CRASH_JOURNAL_SELF_TEST=1`
//! panics a few seconds after launch to prove the hook end to end. Neither
//! is compiled into a release build.

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, TryLockError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use objc2_foundation::{NSBundle, NSProcessInfo, NSString, NSURL};

/// How many breadcrumbs the journal keeps; older ones are dropped.
pub const BREADCRUMB_CAPACITY: usize = 50;
/// How many crash files stay in the folder; the oldest go first.
pub const KEPT_CRASH_FILES: usize = 20;
/// What a private window records instead of a host.
pub const PRIVATE_WINDOW: &str = "private window";
/// The longest a breadcrumb's text may be, in characters.
const MAXIMUM_NOTE_LENGTH: usize = 160;
/// Crash file names: `crash-2026-11-18T21-02-33Z.txt` (no colons, which
/// Finder shows as slashes), and `…Z-2.txt`, `…Z-3.txt` for further
/// crashes in the same second. Plain text order puts `…Z-2.txt` before
/// `…Z.txt` (`-` sorts before `.`), so files are ordered by
/// [`chronological_order`], never by comparing names.
const CRASH_FILE_PREFIX: &str = "crash-";
const CRASH_FILE_SUFFIX: &str = ".txt";
/// The hidden file that holds the name of the newest crash file the
/// next-launch note already offered, so it is offered once.
const NOTICED_MARKER: &str = ".last-noticed";

/// One breadcrumb: when it happened and what happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Breadcrumb {
    /// Time since launch.
    pub at: Duration,
    /// A short, already redacted description.
    pub text: String,
    /// How many times in a row the same text was noted (a page with many
    /// frames repeats itself); 1 for a single note.
    pub repeats: u32,
}

/// The last breadcrumbs, oldest first, at most `capacity` of them.
#[derive(Debug)]
pub struct Breadcrumbs {
    entries: VecDeque<Breadcrumb>,
    capacity: usize,
}

impl Breadcrumbs {
    /// An empty ring that keeps at most `capacity` entries.
    pub const fn new(capacity: usize) -> Breadcrumbs {
        Breadcrumbs {
            entries: VecDeque::new(),
            capacity,
        }
    }

    /// Adds a breadcrumb, dropping the oldest when full. The same text
    /// twice in a row counts up the last entry instead of taking a second
    /// place, so a burst of identical frame loads cannot push out what
    /// the user did.
    pub fn push(&mut self, at: Duration, text: String) {
        if let Some(last) = self.entries.back_mut()
            && last.text == text
        {
            last.repeats = last.repeats.saturating_add(1);
            return;
        }
        if self.capacity == 0 {
            return;
        }
        while self.entries.len() >= self.capacity {
            self.entries.pop_front();
        }
        self.entries.push_back(Breadcrumb {
            at,
            text,
            repeats: 1,
        });
    }

    /// A copy of the entries, oldest first.
    pub fn snapshot(&self) -> Vec<Breadcrumb> {
        self.entries.iter().cloned().collect()
    }
}

/// The app-wide ring. A `Mutex` so the panic hook can read it from any
/// thread; notes come from the main thread and hold it for a moment.
static BREADCRUMBS: Mutex<Breadcrumbs> = Mutex::new(Breadcrumbs::new(BREADCRUMB_CAPACITY));
/// When wong started, for "time since launch".
static LAUNCHED_AT: OnceLock<Instant> = OnceLock::new();
/// What the report says about this run, gathered once at launch so the
/// hook makes no Objective-C calls.
static ENVIRONMENT: OnceLock<Environment> = OnceLock::new();

/// Facts about this run that do not change while it runs.
#[derive(Clone, Debug)]
struct Environment {
    /// "0.1.0 (213)", or the cargo version when run unbundled.
    version: String,
    /// "Version 27.0 (Build 27A123)".
    macos: String,
    /// Where crash files go; `None` without a home folder.
    directory: Option<PathBuf>,
}

/// Starts the journal: notes the launch time, gathers the version and
/// macOS version, and installs the panic hook in front of the one already
/// set (Rust's default, which prints to standard error and still runs).
/// Call first thing in `main`, on the main thread.
pub fn install() {
    LAUNCHED_AT.get_or_init(Instant::now);
    ENVIRONMENT.get_or_init(gather_environment);
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        write_crash_file(info);
        previous(info);
    }));
    #[cfg(debug_assertions)]
    schedule_self_test();
}

/// Records a breadcrumb. `event` must already follow the privacy rules
/// (use [`site`] and [`address_target`] for anything from a page); as a
/// safety net, words that look like web addresses are cut to their host
/// and the text is capped at a short length.
pub fn note(event: impl AsRef<str>) {
    let text = clean_note(event.as_ref());
    let at = launched_at().elapsed();
    let mut ring = BREADCRUMBS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    ring.push(at, text);
}

/// What a breadcrumb says about the page at `address`: its host, or
/// [`PRIVATE_WINDOW`] in a private window. See [`host_of`] for addresses
/// that have no host.
pub fn site(address: Option<&str>, private: bool) -> String {
    if private {
        return PRIVATE_WINDOW.to_string();
    }
    match address {
        Some(address) => host_of(address),
        None => "no address".to_string(),
    }
}

/// [`site`] for an `NSURL`, as WebKit hands addresses over.
pub fn site_of_url(url: Option<&NSURL>, private: bool) -> String {
    let address = url
        .and_then(|url| url.absoluteString())
        .map(|address| address.to_string());
    site(address.as_deref(), private)
}

/// What the address field was asked to open, as a breadcrumb sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AddressKind {
    /// An address (typed, or a bookmark or history row).
    Address,
    /// A search with the default engine.
    Search,
    /// A search shortcut; holds its trigger without the `!`.
    Shortcut(String),
}

/// The target of an address field submission: the host of `url` for an
/// address, "search" for a search, "bang !w" for a search shortcut. The
/// typed words never appear.
pub fn address_target(kind: &AddressKind, url: &str, private: bool) -> String {
    match kind {
        AddressKind::Address => site(Some(url), private),
        AddressKind::Search => "search".to_string(),
        AddressKind::Shortcut(trigger) => format!("bang !{}", clean_trigger(trigger)),
    }
}

/// Help > Show Crash Logs: opens the journal's folder in Finder, creating
/// it first when it is missing.
pub fn show_folder() {
    let Some(directory) = directory() else {
        return;
    };
    if let Err(error) = std::fs::create_dir_all(&directory) {
        eprintln!("wong: could not create {}: {error}", directory.display());
        return;
    }
    let url = NSURL::fileURLWithPath(&NSString::from_str(&directory.to_string_lossy()));
    objc2_app_kit::NSWorkspace::sharedWorkspace().openURL(&url);
}

/// A crash file written since the last one the next-launch notice
/// offered. The service finds it and acts on the answer; the interface
/// (`ui::dialogs::crash_notice`) asks the question, since services never
/// call `ui` (ADR 0030).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnofferedCrash {
    /// The journal's folder.
    directory: PathBuf,
    /// The crash file's name in it.
    file_name: String,
}

impl UnofferedCrash {
    /// Remembers this crash file as offered, so the notice offers it
    /// once whatever the answer.
    pub fn mark_offered(&self) {
        if let Err(error) = std::fs::write(self.directory.join(NOTICED_MARKER), &self.file_name) {
            eprintln!("wong: could not note the crash file as offered: {error}");
        }
    }

    /// Selects the crash file in a Finder window.
    pub fn reveal_in_finder(&self) {
        reveal_file(&self.directory.join(&self.file_name));
    }
}

/// At launch: the newest crash file, when it was written since the last
/// one offered; `None` when there is nothing new to offer. Reads the
/// folder only, nothing is sent anywhere.
pub fn unoffered_crash() -> Option<UnofferedCrash> {
    unoffered_crash_in(&directory()?)
}

/// [`unoffered_crash`] for the journal folder `directory`.
fn unoffered_crash_in(directory: &Path) -> Option<UnofferedCrash> {
    let newest = newest_crash_file(directory)?;
    let noticed = std::fs::read_to_string(directory.join(NOTICED_MARKER)).unwrap_or_default();
    is_new_crash(&newest, noticed.trim()).then(|| UnofferedCrash {
        directory: directory.to_path_buf(),
        file_name: newest,
    })
}

/// Selects `file` in a Finder window.
fn reveal_file(file: &Path) {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&file.to_string_lossy()));
    let urls = objc2_foundation::NSArray::from_retained_slice(&[url]);
    objc2_app_kit::NSWorkspace::sharedWorkspace().activateFileViewerSelectingURLs(&urls);
}

/// Whether `newest` (a crash file name) is newer than the one last
/// offered (`noticed`, empty when none was).
fn is_new_crash(newest: &str, noticed: &str) -> bool {
    chronological_order(newest) > chronological_order(noticed)
}

/// The newest crash file's name in `directory`, if there is one.
fn newest_crash_file(directory: &Path) -> Option<String> {
    crash_file_names(directory)
        .into_iter()
        .max_by(|first, second| chronological_order(first).cmp(&chronological_order(second)))
}

/// A sort key that orders crash file names by when they were written:
/// the time stamp, then the sequence within that second (1 for the plain
/// `…Z.txt`, `n` for `…Z-n.txt`). The stamp is zero-padded and fixed in
/// width, so it compares correctly as text. Files written before this
/// order existed keep their names and sort the same way.
fn chronological_order(name: &str) -> (&str, u32) {
    let stem = name
        .strip_prefix(CRASH_FILE_PREFIX)
        .and_then(|rest| rest.strip_suffix(CRASH_FILE_SUFFIX))
        .unwrap_or(name);
    if let Some((stamp, sequence)) = stem.rsplit_once("Z-")
        && let Ok(sequence) = sequence.parse::<u32>()
    {
        return (stamp, sequence);
    }
    (stem.strip_suffix('Z').unwrap_or(stem), 1)
}

// MARK: The panic hook

/// Writes the crash file for `info`. Runs inside the panic hook, before
/// a release build aborts, so it only uses std: no Objective-C, no locks
/// it could wait on, and every failure is reported to standard error
/// instead of panicking again (a panic in the hook aborts at once).
fn write_crash_file(info: &std::panic::PanicHookInfo<'_>) {
    let Some(environment) = ENVIRONMENT.get() else {
        return;
    };
    let Some(directory) = &environment.directory else {
        return;
    };
    let message = panic_message(info);
    let location = info
        .location()
        .map(|place| format!("{}:{}:{}", place.file(), place.line(), place.column()));
    let thread = std::thread::current();
    let breadcrumbs = breadcrumbs_for_report();
    let backtrace = std::backtrace::Backtrace::force_capture().to_string();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let report = format_report(&Report {
        written_at: utc_text(now),
        version: &environment.version,
        macos: &environment.macos,
        uptime: launched_at().elapsed(),
        thread: thread.name().unwrap_or("unnamed"),
        message: &message,
        location: location.as_deref(),
        breadcrumbs: &breadcrumbs,
        backtrace: &backtrace,
    });
    match save_report(directory, &crash_file_name(now), &report) {
        Ok(path) => eprintln!("wong: crash journal written to {}", path.display()),
        Err(error) => eprintln!("wong: could not write the crash journal: {error}"),
    }
    prune(directory, KEPT_CRASH_FILES);
}

/// The panic's message: the text given to `panic!`, `expect` or
/// `unwrap`, or a placeholder for a payload that is not text.
fn panic_message(info: &std::panic::PanicHookInfo<'_>) -> String {
    info.payload_as_str()
        .unwrap_or("(the panic carried no text)")
        .to_string()
}

/// The breadcrumbs as the hook can read them. The panicking thread may
/// hold the lock itself (a panic inside [`note`]), so the hook does not
/// wait for it.
fn breadcrumbs_for_report() -> Vec<Breadcrumb> {
    match BREADCRUMBS.try_lock() {
        Ok(ring) => ring.snapshot(),
        Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner().snapshot(),
        Err(TryLockError::WouldBlock) => vec![Breadcrumb {
            at: launched_at().elapsed(),
            text: "(breadcrumbs unavailable: the ring was in use when the panic happened)"
                .to_string(),
            repeats: 1,
        }],
    }
}

/// Writes `report` to a new file named `file_name` in `directory` (made
/// when missing) and flushes it to disk. A file of that name already
/// there (two panics in the same second) gets a counter added instead of
/// being overwritten.
fn save_report(directory: &Path, file_name: &str, report: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(directory)?;
    let stem = file_name.trim_end_matches(CRASH_FILE_SUFFIX);
    for attempt in 1..100 {
        let name = if attempt == 1 {
            file_name.to_string()
        } else {
            format!("{stem}-{attempt}{CRASH_FILE_SUFFIX}")
        };
        let path = directory.join(name);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                file.write_all(report.as_bytes())?;
                file.sync_all()?;
                return Ok(path);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "too many crash files in the same second",
    ))
}

/// Deletes the oldest crash files in `directory` so at most `keep` stay.
/// Other files in the folder are left alone.
fn prune(directory: &Path, keep: usize) {
    for name in files_to_prune(crash_file_names(directory), keep) {
        if let Err(error) = std::fs::remove_file(directory.join(&name)) {
            eprintln!("wong: could not remove the old crash file {name}: {error}");
        }
    }
}

/// Which of `names` (crash file names) to delete so `keep` stay: the
/// oldest by [`chronological_order`].
fn files_to_prune(mut names: Vec<String>, keep: usize) -> Vec<String> {
    names.sort_by(|first, second| chronological_order(first).cmp(&chronological_order(second)));
    let excess = names.len().saturating_sub(keep);
    names.truncate(excess);
    names
}

/// The crash files' names in `directory`; empty when it cannot be read.
fn crash_file_names(directory: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    entries
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| is_crash_file_name(name))
        .collect()
}

/// Whether `name` is one of the journal's crash files.
fn is_crash_file_name(name: &str) -> bool {
    name.starts_with(CRASH_FILE_PREFIX) && name.ends_with(CRASH_FILE_SUFFIX)
}

/// `crash-2026-11-18T21-02-33Z.txt` for `seconds` since 1970.
fn crash_file_name(seconds: u64) -> String {
    let time = UtcTime::from_unix_seconds(seconds);
    format!(
        "{CRASH_FILE_PREFIX}{:04}-{:02}-{:02}T{:02}-{:02}-{:02}Z{CRASH_FILE_SUFFIX}",
        time.year, time.month, time.day, time.hour, time.minute, time.second
    )
}

/// `2026-11-18 21:02:33 UTC` for `seconds` since 1970.
fn utc_text(seconds: u64) -> String {
    let time = UtcTime::from_unix_seconds(seconds);
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02} UTC",
        time.year, time.month, time.day, time.hour, time.minute, time.second
    )
}

/// A calendar time in UTC, worked out without a date crate.
#[derive(Debug, PartialEq, Eq)]
struct UtcTime {
    year: i64,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
}

impl UtcTime {
    /// The UTC calendar time `seconds` after 1970-01-01 00:00:00, by
    /// Howard Hinnant's `civil_from_days` (proleptic Gregorian calendar).
    fn from_unix_seconds(seconds: u64) -> UtcTime {
        const DAY: u64 = 86_400;
        let days = (seconds / DAY) as i64;
        let in_day = seconds % DAY;
        let shifted = days + 719_468;
        let era = shifted.div_euclid(146_097);
        let day_of_era = shifted.rem_euclid(146_097);
        let year_of_era =
            (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let month_index = (5 * day_of_year + 2) / 153;
        let day = (day_of_year - (153 * month_index + 2) / 5 + 1) as u32;
        let month = if month_index < 10 {
            month_index + 3
        } else {
            month_index - 9
        } as u32;
        let year = year_of_era + era * 400 + i64::from(month <= 2);
        UtcTime {
            year,
            month,
            day,
            hour: (in_day / 3_600) as u32,
            minute: (in_day % 3_600 / 60) as u32,
            second: (in_day % 60) as u32,
        }
    }
}

/// Everything a crash file says.
struct Report<'a> {
    written_at: String,
    version: &'a str,
    macos: &'a str,
    uptime: Duration,
    thread: &'a str,
    message: &'a str,
    location: Option<&'a str>,
    breadcrumbs: &'a [Breadcrumb],
    backtrace: &'a str,
}

/// The crash file's text: a header, the panic, the breadcrumbs (oldest
/// first, so the last line is what happened just before the crash) and
/// the backtrace.
fn format_report(report: &Report<'_>) -> String {
    let mut out = String::new();
    // Writing to a String cannot fail.
    let _ = writeln!(out, "wong crash journal (temporary, local only; ADR 0046)");
    let _ = writeln!(out, "Written:  {}", report.written_at);
    let _ = writeln!(out, "Version:  {}", report.version);
    let _ = writeln!(out, "macOS:    {}", report.macos);
    let _ = writeln!(out, "Uptime:   {}", seconds_text(report.uptime));
    let _ = writeln!(out, "Thread:   {}", report.thread);
    let _ = writeln!(out);
    let _ = writeln!(out, "Panic");
    let _ = writeln!(out, "-----");
    let _ = writeln!(out, "{}", report.message);
    let _ = writeln!(out, "at {}", report.location.unwrap_or("(unknown place)"));
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "Breadcrumbs (last {}, oldest first; hosts only)",
        report.breadcrumbs.len()
    );
    let _ = writeln!(out, "-----------");
    if report.breadcrumbs.is_empty() {
        let _ = writeln!(out, "(none)");
    }
    for crumb in report.breadcrumbs {
        let repeats = if crumb.repeats > 1 {
            format!(" (x{})", crumb.repeats)
        } else {
            String::new()
        };
        let _ = writeln!(
            out,
            "{:>12}  {}{}",
            seconds_text(crumb.at),
            crumb.text,
            repeats
        );
    }
    let _ = writeln!(out);
    let _ = writeln!(out, "Backtrace");
    let _ = writeln!(out, "---------");
    let _ = writeln!(out, "{}", report.backtrace.trim_end());
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "This file was written on this Mac and is never sent anywhere."
    );
    out
}

/// `+742.305 s`.
fn seconds_text(duration: Duration) -> String {
    format!("+{:.3} s", duration.as_secs_f64())
}

// MARK: Redaction

/// The host of a web address, lower case, without user name, password
/// or port. Addresses without a host say what they are: "local file",
/// "wong://history" (wong's own pages, by page name), "about:blank",
/// "data address", or "other address".
pub fn host_of(address: &str) -> String {
    let address = address.trim();
    let Some((scheme, rest)) = address.split_once(':') else {
        return bare_host(address).unwrap_or_else(|| "other address".to_string());
    };
    let scheme = scheme.to_ascii_lowercase();
    match scheme.as_str() {
        "file" => "local file".to_string(),
        "about" => format!("about:{}", before_query(rest).to_ascii_lowercase()),
        "data" | "blob" | "javascript" => format!("{scheme} address"),
        _ => match rest.strip_prefix("//").and_then(authority_host) {
            Some(host) if scheme == "wong" => format!("wong://{host}"),
            Some(host) => host,
            // `localhost:8080` typed without a scheme: a port follows.
            None if rest.starts_with(|character: char| character.is_ascii_digit()) => {
                bare_host(address).unwrap_or_else(|| "other address".to_string())
            }
            None => "other address".to_string(),
        },
    }
}

/// The host in `rest`, the part of an address after `scheme://`.
fn authority_host(rest: &str) -> Option<String> {
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_and_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = if let Some(bracketed) = host_and_port.strip_prefix('[') {
        // An IPv6 literal keeps its brackets; the port after them goes.
        format!("[{}]", bracketed.split(']').next().unwrap_or(""))
    } else {
        host_and_port.split(':').next().unwrap_or("").to_string()
    };
    let host = host.to_lowercase();
    (!host.is_empty() && host != "[]").then_some(host)
}

/// The host of a scheme-less address (`en.wikipedia.org/wiki/…`,
/// `localhost:8080`): what comes before the first `/`, `?`, `#` or `:`,
/// if it is one word made of host characters.
fn bare_host(address: &str) -> Option<String> {
    let host = address
        .split(['/', '?', '#', ':'])
        .next()
        .unwrap_or("")
        .to_lowercase();
    let is_host = !host.is_empty()
        && host
            .chars()
            .all(|character| character.is_alphanumeric() || character == '.' || character == '-');
    is_host.then_some(host)
}

/// `rest` up to its query string or fragment.
fn before_query(rest: &str) -> &str {
    rest.split(['?', '#']).next().unwrap_or(rest)
}

/// A shortcut's trigger as a breadcrumb shows it: letters and digits
/// only, short.
fn clean_trigger(trigger: &str) -> String {
    trigger
        .chars()
        .filter(|character| character.is_alphanumeric())
        .take(16)
        .collect()
}

/// A note made safe to keep: control characters become spaces, any word
/// that looks like a web address (`scheme://…`) becomes its host, and the
/// text is cut to [`MAXIMUM_NOTE_LENGTH`] characters.
fn clean_note(event: &str) -> String {
    let words: Vec<String> = event
        .split(|character: char| character.is_whitespace() || character.is_control())
        .filter(|word| !word.is_empty())
        .map(|word| {
            if word.contains("://") {
                host_of(word)
            } else {
                word.to_string()
            }
        })
        .collect();
    let joined = words.join(" ");
    match joined.char_indices().nth(MAXIMUM_NOTE_LENGTH) {
        Some((cut, _)) => format!("{}…", &joined[..cut]),
        None => joined,
    }
}

// MARK: Environment

/// When the journal started (or now, for a note before [`install`]).
fn launched_at() -> Instant {
    *LAUNCHED_AT.get_or_init(Instant::now)
}

/// The journal's folder for this run, as gathered at launch.
fn directory() -> Option<PathBuf> {
    ENVIRONMENT
        .get_or_init(gather_environment)
        .directory
        .clone()
}

/// Reads the facts of [`Environment`]; Objective-C calls, so never from
/// inside the panic hook.
fn gather_environment() -> Environment {
    Environment {
        version: app_version(),
        macos: NSProcessInfo::processInfo()
            .operatingSystemVersionString()
            .to_string(),
        directory: log_directory(),
    }
}

/// `CFBundleShortVersionString (CFBundleVersion)` from the bundle's
/// Info.plist, or the cargo version when wong runs unbundled.
fn app_version() -> String {
    let bundle = NSBundle::mainBundle();
    let value = |key: &str| {
        bundle
            .objectForInfoDictionaryKey(&NSString::from_str(key))
            .and_then(|value| value.downcast::<NSString>().ok())
            .map(|value| value.to_string())
    };
    match (
        value("CFBundleShortVersionString"),
        value("CFBundleVersion"),
    ) {
        (Some(version), Some(build)) => format!("{version} ({build})"),
        (Some(version), None) => version,
        _ => format!("{} (cargo, unbundled)", env!("CARGO_PKG_VERSION")),
    }
}

/// `~/Library/Logs/wong`. Debug builds honour `WONG_CRASH_JOURNAL_DIR`
/// so tests and self-tests never write into the real folder.
fn log_directory() -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(directory) = std::env::var_os("WONG_CRASH_JOURNAL_DIR") {
        return Some(PathBuf::from(directory));
    }
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/Logs/wong"))
}

/// Debug builds: `WONG_CRASH_JOURNAL_SELF_TEST=1` panics on the main
/// thread a few seconds after launch, from inside a run loop callback as
/// a real crash would, so the whole path (hook, file, breadcrumbs,
/// backtrace) can be checked without touching the interface.
#[cfg(debug_assertions)]
fn schedule_self_test() {
    const SELF_TEST_DELAY_SECONDS: f64 = 6.0;
    if std::env::var("WONG_CRASH_JOURNAL_SELF_TEST").as_deref() != Ok("1") {
        return;
    }
    let tick = block2::RcBlock::new(|_timer: std::ptr::NonNull<objc2_foundation::NSTimer>| {
        note("crash journal self-test: panicking now");
        panic!("crash journal self-test (WONG_CRASH_JOURNAL_SELF_TEST=1)");
    });
    let timer = unsafe {
        objc2_foundation::NSTimer::scheduledTimerWithTimeInterval_repeats_block(
            SELF_TEST_DELAY_SECONDS,
            false,
            &tick,
        )
    };
    drop(timer);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds(value: u64) -> Duration {
        Duration::from_secs(value)
    }

    #[test]
    fn the_ring_keeps_the_newest_entries_oldest_first() {
        let mut ring = Breadcrumbs::new(3);
        for index in 0..5 {
            ring.push(seconds(index), format!("event {index}"));
        }
        let texts: Vec<String> = ring
            .snapshot()
            .into_iter()
            .map(|crumb| crumb.text)
            .collect();
        assert_eq!(texts, ["event 2", "event 3", "event 4"]);
    }

    #[test]
    fn the_ring_holds_fifty_by_default() {
        let mut ring = Breadcrumbs::new(BREADCRUMB_CAPACITY);
        for index in 0..120 {
            ring.push(seconds(index), format!("event {index}"));
        }
        let snapshot = ring.snapshot();
        assert_eq!(snapshot.len(), 50);
        assert_eq!(snapshot[0].text, "event 70");
        assert_eq!(snapshot[49].text, "event 119");
    }

    #[test]
    fn repeated_notes_count_up_instead_of_filling_the_ring() {
        let mut ring = Breadcrumbs::new(3);
        ring.push(seconds(1), "tab opened".to_string());
        for index in 0..10 {
            ring.push(seconds(2 + index), "frame loaded".to_string());
        }
        ring.push(seconds(20), "tab closed".to_string());
        let snapshot = ring.snapshot();
        assert_eq!(snapshot.len(), 3);
        assert_eq!(snapshot[0].text, "tab opened");
        assert_eq!(snapshot[1].text, "frame loaded");
        assert_eq!(snapshot[1].repeats, 10);
        assert_eq!(snapshot[1].at, seconds(2));
        assert_eq!(snapshot[2].text, "tab closed");
    }

    #[test]
    fn an_empty_ring_keeps_nothing() {
        let mut ring = Breadcrumbs::new(0);
        ring.push(seconds(1), "lost".to_string());
        assert!(ring.snapshot().is_empty());
    }

    #[test]
    fn an_address_becomes_its_host_only() {
        assert_eq!(
            host_of("https://tr.wikipedia.org/wiki/Rust_(programlama_dili)?action=edit#history"),
            "tr.wikipedia.org"
        );
        assert_eq!(
            host_of("https://user:secret@Example.COM:8443/private/path?token=abc"),
            "example.com"
        );
        assert_eq!(host_of("http://[::1]:8080/x"), "[::1]");
        assert_eq!(
            host_of("en.wikipedia.org/wiki/Main_Page?x=1"),
            "en.wikipedia.org"
        );
        assert_eq!(host_of("localhost:8080/app"), "localhost");
    }

    #[test]
    fn addresses_without_a_host_say_what_they_are() {
        assert_eq!(
            host_of("file:///Users/someone/Secret%20Plans.pdf"),
            "local file"
        );
        assert_eq!(host_of("wong://history?q=bank"), "wong://history");
        assert_eq!(host_of("about:blank?x"), "about:blank");
        assert_eq!(host_of("data:text/html,<p>hello</p>"), "data address");
        assert_eq!(host_of("javascript:alert(1)"), "javascript address");
        assert_eq!(host_of("mailto:someone@example.com"), "other address");
        assert_eq!(host_of("two words"), "other address");
    }

    #[test]
    fn private_windows_record_no_host() {
        assert_eq!(
            site(Some("https://secret.example/path"), true),
            PRIVATE_WINDOW
        );
        assert_eq!(
            site(Some("https://open.example/path"), false),
            "open.example"
        );
        assert_eq!(site(None, false), "no address");
        let target = address_target(&AddressKind::Address, "https://secret.example/", true);
        assert_eq!(target, PRIVATE_WINDOW);
    }

    #[test]
    fn search_words_are_never_recorded() {
        let url = "https://duckduckgo.com/?q=my%20secret%20search";
        let target = address_target(&AddressKind::Search, url, false);
        assert_eq!(target, "search");
        let shortcut = AddressKind::Shortcut("w".to_string());
        let target = address_target(&shortcut, "https://en.wikipedia.org/w/?search=rust", false);
        assert_eq!(target, "bang !w");
        let odd = AddressKind::Shortcut("w rust?q=1".to_string());
        assert_eq!(address_target(&odd, "", false), "bang !wrustq1");
    }

    #[test]
    fn notes_cut_web_addresses_to_hosts_and_stay_short() {
        let cleaned = clean_note("loaded https://bank.example/account?id=42 in\ntab");
        assert_eq!(cleaned, "loaded bank.example in tab");
        let long = "x".repeat(400);
        let cleaned = clean_note(&long);
        assert_eq!(cleaned.chars().count(), MAXIMUM_NOTE_LENGTH + 1);
        assert!(cleaned.ends_with('…'));
    }

    #[test]
    fn utc_times_are_worked_out_without_a_date_crate() {
        assert_eq!(utc_text(0), "1970-01-01 00:00:00 UTC");
        // Checked against `date -u -r`.
        assert_eq!(utc_text(1_795_000_000), "2026-11-18 11:06:40 UTC");
        assert_eq!(utc_text(951_782_400), "2000-02-29 00:00:00 UTC");
        assert_eq!(
            crash_file_name(1_795_000_000),
            "crash-2026-11-18T11-06-40Z.txt"
        );
    }

    #[test]
    fn the_report_holds_every_part_in_order() {
        let breadcrumbs = vec![
            Breadcrumb {
                at: Duration::from_millis(1_250),
                text: "window opened (standard)".to_string(),
                repeats: 1,
            },
            Breadcrumb {
                at: Duration::from_millis(9_500),
                text: "navigation response: en.wikipedia.org (main frame)".to_string(),
                repeats: 3,
            },
        ];
        let report = format_report(&Report {
            written_at: "2026-11-18 21:02:33 UTC".to_string(),
            version: "0.1.0 (213)",
            macos: "Version 27.0 (Build 27A1)",
            uptime: Duration::from_millis(12_345),
            thread: "main",
            message: "called `Option::unwrap()` on a `None` value",
            location: Some("src/ui/browser_window/mod.rs:700:10"),
            breadcrumbs: &breadcrumbs,
            backtrace: "   0: wong::main\n",
        });
        let expected_in_order = [
            "Written:  2026-11-18 21:02:33 UTC",
            "Version:  0.1.0 (213)",
            "macOS:    Version 27.0 (Build 27A1)",
            "Uptime:   +12.345 s",
            "Thread:   main",
            "called `Option::unwrap()` on a `None` value",
            "at src/ui/browser_window/mod.rs:700:10",
            "Breadcrumbs (last 2, oldest first; hosts only)",
            "    +1.250 s  window opened (standard)",
            "    +9.500 s  navigation response: en.wikipedia.org (main frame) (x3)",
            "Backtrace",
            "   0: wong::main",
            "never sent anywhere",
        ];
        let mut from = 0;
        for expected in expected_in_order {
            let found = report[from..]
                .find(expected)
                .unwrap_or_else(|| panic!("{expected:?} missing or out of order in:\n{report}"));
            from += found + expected.len();
        }
    }

    #[test]
    fn a_report_without_breadcrumbs_says_so() {
        let report = format_report(&Report {
            written_at: String::new(),
            version: "",
            macos: "",
            uptime: Duration::ZERO,
            thread: "main",
            message: "boom",
            location: None,
            breadcrumbs: &[],
            backtrace: "",
        });
        assert!(report.contains("(none)"));
        assert!(report.contains("at (unknown place)"));
    }

    /// A folder of its own under the system's temporary folder.
    fn scratch_folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!(
            "wong-crash-journal-test-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("scratch folder");
        folder
    }

    #[test]
    fn pruning_picks_the_oldest_names() {
        let names = vec![
            "crash-2026-11-18T10-00-00Z.txt".to_string(),
            "crash-2026-11-16T10-00-00Z.txt".to_string(),
            "crash-2026-11-17T10-00-00Z.txt".to_string(),
        ];
        assert_eq!(
            files_to_prune(names.clone(), 2),
            ["crash-2026-11-16T10-00-00Z.txt"]
        );
        assert!(files_to_prune(names, 20).is_empty());
    }

    #[test]
    fn pruning_keeps_twenty_crash_files_and_nothing_else_is_touched() {
        let folder = scratch_folder("prune");
        for index in 0..25u64 {
            let name = crash_file_name(1_795_000_000 + index * 60);
            std::fs::write(folder.join(name), "report").expect("write");
        }
        std::fs::write(folder.join(NOTICED_MARKER), "x").expect("write");
        std::fs::write(folder.join("notes.txt"), "keep me").expect("write");
        prune(&folder, KEPT_CRASH_FILES);
        let mut left = crash_file_names(&folder);
        left.sort();
        assert_eq!(left.len(), 20);
        assert_eq!(left[0], crash_file_name(1_795_000_000 + 5 * 60));
        assert!(folder.join(NOTICED_MARKER).exists());
        assert!(folder.join("notes.txt").exists());
        std::fs::remove_dir_all(&folder).expect("clean up");
    }

    #[test]
    fn saving_never_overwrites_and_creates_the_folder() {
        let folder = scratch_folder("save").join("Logs/wong");
        let name = crash_file_name(1_795_000_000);
        let first = save_report(&folder, &name, "first").expect("first");
        let second = save_report(&folder, &name, "second").expect("second");
        assert_ne!(first, second);
        assert_eq!(std::fs::read_to_string(&first).expect("read"), "first");
        assert_eq!(std::fs::read_to_string(&second).expect("read"), "second");
        assert!(is_crash_file_name(
            &second.file_name().unwrap().to_string_lossy()
        ));
        // The second crash of the same second is the newest, although its
        // name sorts first as plain text.
        assert_eq!(
            newest_crash_file(&folder).as_deref(),
            Some("crash-2026-11-18T11-06-40Z-2.txt")
        );
        std::fs::remove_dir_all(folder.parent().unwrap().parent().unwrap()).expect("clean up");
    }

    #[test]
    fn a_crash_is_offered_once() {
        let newest = "crash-2026-11-18T11-06-40Z.txt";
        assert!(is_new_crash(newest, ""));
        assert!(is_new_crash(newest, "crash-2026-11-17T09-00-00Z.txt"));
        assert!(!is_new_crash(newest, newest));
    }

    #[test]
    fn the_newest_crash_is_offered_until_it_is_marked_offered() {
        let folder = scratch_folder("offer");
        assert_eq!(unoffered_crash_in(&folder), None);
        let name = crash_file_name(1_795_000_000);
        save_report(&folder, &name, "first").expect("first");
        save_report(&folder, &name, "second").expect("second");
        let crash = unoffered_crash_in(&folder).expect("a new crash");
        assert_eq!(crash.file_name, "crash-2026-11-18T11-06-40Z-2.txt");
        crash.mark_offered();
        assert_eq!(unoffered_crash_in(&folder), None);
        // A later crash is offered again.
        save_report(&folder, &crash_file_name(1_795_000_060), "third").expect("third");
        assert_eq!(
            unoffered_crash_in(&folder).map(|crash| crash.file_name),
            Some("crash-2026-11-18T11-07-40Z.txt".to_string())
        );
        std::fs::remove_dir_all(&folder).expect("clean up");
    }

    #[test]
    fn crashes_in_the_same_second_are_ordered_by_their_sequence() {
        let first = "crash-2026-11-18T11-06-40Z.txt";
        let second = "crash-2026-11-18T11-06-40Z-2.txt";
        let tenth = "crash-2026-11-18T11-06-40Z-10.txt";
        let next_second = "crash-2026-11-18T11-06-41Z.txt";
        // The plain text order that misled the notice.
        assert!(second < first && tenth < second);
        assert!(is_new_crash(second, first));
        assert!(is_new_crash(tenth, second));
        assert!(is_new_crash(next_second, tenth));
        assert!(!is_new_crash(first, second));
        assert_eq!(
            files_to_prune(
                vec![
                    next_second.to_string(),
                    tenth.to_string(),
                    first.to_string(),
                    second.to_string(),
                ],
                1
            ),
            [first, second, tenth]
        );
    }
}
