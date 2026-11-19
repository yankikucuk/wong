//! Downloads: saving files from the web into the Downloads folder or
//! the folder chosen in Settings.
//!
//! WebKit turns a navigation into a `WKDownload` when the page asks for it
//! (`download` attribute, `Content-Disposition: attachment`) or cannot be
//! shown (the window controller decides; see `decide_navigation`). The
//! controller hands each download to [`attach`]; from then on the shared
//! [`DownloadManager`] is its delegate.
//!
//! - Files go to `~/Downloads`, or to the folder chosen in Settings,
//!   under a safe, unique name (`file_names`), never overwriting
//!   anything. With "Ask where to save each file" on, a save panel names
//!   each file first ([`set_destination_asker`]).
//! - A running download can be paused and resumed ([`pause`],
//!   [`resume`]). The data WebKit needs to go on is kept in memory only;
//!   quitting ends paused downloads ([`stop_all`]).
//! - Finished files get the macOS quarantine attribute, so Gatekeeper checks
//!   downloaded apps and scripts before they first open.
//! - The list lives in memory for this session only; nothing about
//!   downloads is written to disk besides the files themselves.
//! - Every private window has a list of its own ([`DownloadList`]), which
//!   ends with the window: what it downloaded is not shown in a private
//!   window opened later (ADR 0035, F27).

pub mod file_names;

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};

use block2::{DynBlock, RcBlock};
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{
    MainThreadMarker, NSArray, NSData, NSDictionary, NSError, NSFileManager, NSProgress, NSString,
    NSTimer, NSURL, NSURLResponse,
};
use objc2_web_kit::{WKDownload, WKDownloadDelegate, WKWebView};

use crate::model::download_rules::{self, Note, Stage};
use crate::services::settings;

/// How often the toolbar refreshes progress while files are downloading.
const PROGRESS_REFRESH_SECONDS: f64 = 0.5;

/// Where one download stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DownloadState {
    /// Waiting for a destination or receiving data; `fraction` is 0...1, or
    /// `None` when the size is unknown.
    InProgress { fraction: Option<f64> },
    /// Paused by the user; `fraction` is how far it was.
    Paused { fraction: Option<f64> },
    /// The whole file was written and quarantined.
    Finished,
    /// Ended without the file: stopped by the user, refused by the
    /// server, or a pause the server could not continue.
    Failed,
}

impl DownloadState {
    /// The stage the rules of `model::download_rules` speak of.
    pub fn stage(self) -> Stage {
        match self {
            DownloadState::InProgress { .. } => Stage::Running,
            DownloadState::Paused { .. } => Stage::Paused,
            DownloadState::Finished => Stage::Finished,
            DownloadState::Failed => Stage::Failed,
        }
    }

    /// Whether the download neither runs nor waits to be resumed.
    fn has_ended(self) -> bool {
        matches!(self, DownloadState::Finished | DownloadState::Failed)
    }
}

/// What the Downloads menu shows for one download.
#[derive(Clone, Debug)]
pub struct DownloadSummary {
    /// Position in the manager's list, for `reveal` and `cancel`.
    pub index: usize,
    /// The file's name as saved (or as the address names it until the
    /// destination is decided).
    pub file_name: String,
    /// Where it stands, with the fraction read from WebKit just now.
    pub state: DownloadState,
    /// Where the file is saved, once known.
    pub path: Option<PathBuf>,
    /// Something the row should say besides the state.
    pub note: Option<Note>,
}

/// What the save panel is asked when "Ask where to save each file" is
/// on.
pub struct SaveQuestion {
    /// The folder the panel opens in: the one from Settings.
    pub folder: PathBuf,
    /// The file's name, already sanitised.
    pub suggested_name: String,
    /// Asked for a private window: the panel must leave nothing behind
    /// about where the file went.
    pub private: bool,
}

/// Shows the save panel for a [`SaveQuestion`] and calls the closure
/// with the chosen file, or `None` when the panel was cancelled.
/// Registered by the application ([`set_destination_asker`]), because a
/// service shows no windows of its own.
pub type DestinationAsker = fn(SaveQuestion, Box<dyn FnOnce(Option<PathBuf>)>, MainThreadMarker);

/// The list a download is shown in: the one shared by all standard
/// windows, or the list of one private window. "Two private windows never
/// share anything" holds for their downloads too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadList {
    /// The list of every standard window.
    Standard,
    /// A private window's own list; the number only tells lists apart.
    Private(u64),
}

impl DownloadList {
    /// A list for a new private window, different from every other one
    /// of this run.
    pub fn new_private() -> DownloadList {
        thread_local! {
            static NEXT_PRIVATE_LIST: Cell<u64> = const { Cell::new(1) };
        }
        let number = NEXT_PRIVATE_LIST.get();
        NEXT_PRIVATE_LIST.set(number + 1);
        DownloadList::Private(number)
    }

    /// Whether this is a private window's list.
    pub fn is_private(self) -> bool {
        matches!(self, DownloadList::Private(_))
    }
}

/// One download of this session, as the manager keeps it.
struct DownloadRecord {
    /// Tells the record apart while its place in the list changes; used
    /// by answers that arrive later (a pause, a resume, the save panel).
    id: u64,
    download: Retained<WKDownload>,
    /// The web view the download started in, which resumes it with the
    /// right cookies and data store while it is still open.
    web_view: Weak<WKWebView>,
    /// What WebKit needs to go on with a paused download. In memory
    /// only, dropped as soon as the download resumes, stops or is
    /// forgotten.
    resume_data: Option<Retained<NSData>>,
    /// A pause was asked for and WebKit has not answered yet.
    pausing: bool,
    /// Stopped by the user while running; its file is gone, so a
    /// "finished" that WebKit still sends for it must not count.
    stopped: bool,
    /// The download went on from a pause at least once.
    resumed: bool,
    note: Option<Note>,
    /// Page the download started from, recorded in the quarantine data.
    page_url: Option<Retained<NSURL>>,
    /// Where the download is listed. For a private window's list the
    /// quarantine data also leaves out where the file came from.
    list: DownloadList,
    /// The private window of `list` closed while this download was still
    /// running. The transfer goes on (the file was asked for), but it is
    /// shown nowhere and forgotten as soon as it ends.
    unlisted: bool,
    /// The file being written; `None` until WebKit asked for it.
    destination: Option<PathBuf>,
    /// The name shown in the list.
    file_name: String,
    state: DownloadState,
    /// When the download started, in seconds since 1970, so "clear
    /// browsing data" can forget only the chosen period.
    started_at: i64,
}

define_class!(
    /// Delegate of every download. One instance per app.
    // SAFETY: NSObject has no subclassing requirements; no Drop impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongDownloadManager"]
    #[ivars = DownloadManagerState]
    pub struct DownloadManager;

    unsafe impl NSObjectProtocol for DownloadManager {}

    unsafe impl WKDownloadDelegate for DownloadManager {
        #[unsafe(method(download:decideDestinationUsingResponse:suggestedFilename:completionHandler:))]
        fn decide_destination(
            &self,
            download: &WKDownload,
            _response: &NSURLResponse,
            suggested_filename: &NSString,
            completion_handler: &DynBlock<dyn Fn(*mut NSURL)>,
        ) {
            let completion = completion_handler.copy();
            // A resumed download goes on in the file it began.
            let begun = self.read_record(download, |record| record.destination.clone());
            if let Some(Some(destination)) = begun {
                return answer_destination(&completion, Some(&destination));
            }
            let suggested_name = file_names::sanitize(&suggested_filename.to_string());
            let place = save_folder();
            let asker = self.ivars().ask_destination.get();
            let (true, Some(ask)) = (settings::ask_where_to_save(), asker) else {
                let destination = self.unique_destination(&place.folder, &suggested_name);
                let note = place.fell_back.then_some(Note::SavedToStandardFolder);
                self.use_destination(download, &destination, note);
                return answer_destination(&completion, Some(&destination));
            };
            let Some(id) = self.read_record(download, |record| record.id) else {
                return answer_destination(&completion, None);
            };
            let private = self
                .read_record(download, |record| record.list.is_private())
                .unwrap_or(true);
            let question = SaveQuestion {
                folder: place.folder,
                suggested_name,
                private,
            };
            let manager = self.retain();
            ask(
                question,
                Box::new(move |chosen| manager.destination_chosen(id, chosen, &completion)),
                self.mtm(),
            );
        }

        #[unsafe(method(downloadDidFinish:))]
        fn download_did_finish(&self, download: &WKDownload) {
            self.update_record(download, |record| {
                if record.stopped {
                    return;
                }
                record.state = DownloadState::Finished;
                record.resume_data = None;
                if let Some(destination) = &record.destination {
                    mark_as_quarantined(
                        destination,
                        &record.download,
                        record.page_url.as_deref(),
                        record.list.is_private(),
                    );
                }
            });
            self.forget_ended_unlisted_downloads();
            self.downloads_changed();
        }

        #[unsafe(method(download:didFailWithError:resumeData:))]
        fn download_did_fail(
            &self,
            download: &WKDownload,
            _error: &NSError,
            _resume_data: Option<&objc2_foundation::NSData>,
        ) {
            // Also reached after `cancel`, which marked the record already;
            // marking it twice changes nothing. A download that is being
            // paused or is paused did not fail: its answer comes through
            // the block given to `cancel:`.
            self.update_record(download, |record| {
                if record.pausing || record.state.stage() == Stage::Paused {
                    return;
                }
                record.state = DownloadState::Failed;
                if record.resumed {
                    record.note = Some(Note::CannotResume);
                }
            });
            self.forget_ended_unlisted_downloads();
            self.downloads_changed();
        }
    }
);

/// Instance variables of [`DownloadManager`].
pub struct DownloadManagerState {
    records: RefCell<Vec<DownloadRecord>>,
    /// Ticks while something is downloading, to refresh progress.
    progress_timer: RefCell<Option<Retained<NSTimer>>>,
    /// Called whenever the list changes or progress moves.
    on_change: Cell<Option<fn()>>,
    /// Shows the save panel when each file's place is asked for.
    ask_destination: Cell<Option<DestinationAsker>>,
    /// The id the next download gets.
    next_id: Cell<u64>,
}

thread_local! {
    static MANAGER: std::cell::OnceCell<Retained<DownloadManager>> = const { std::cell::OnceCell::new() };
}

/// The shared manager, created on first use. `on_change` runs after every
/// change (the window controllers refresh their toolbars).
pub fn manager(mtm: MainThreadMarker) -> Retained<DownloadManager> {
    MANAGER.with(|cell| {
        cell.get_or_init(|| {
            let this = DownloadManager::alloc(mtm).set_ivars(DownloadManagerState {
                records: RefCell::new(Vec::new()),
                progress_timer: RefCell::new(None),
                on_change: Cell::new(None),
                ask_destination: Cell::new(None),
                next_id: Cell::new(1),
            });
            unsafe { msg_send![super(this), init] }
        })
        .clone()
    })
}

/// Registers the function called when downloads change.
pub fn set_change_handler(handler: fn(), mtm: MainThreadMarker) {
    manager(mtm).ivars().on_change.set(Some(handler));
}

/// Registers what shows the save panel for "Ask where to save each
/// file". Without one, files go to the folder from Settings unasked.
pub fn set_destination_asker(asker: DestinationAsker, mtm: MainThreadMarker) {
    manager(mtm).ivars().ask_destination.set(Some(asker));
}

/// Takes over a download WebKit just started in `web_view` from
/// `page_url`; `list` is the list of the window it started in.
pub fn attach(
    download: &WKDownload,
    web_view: &WKWebView,
    page_url: Option<Retained<NSURL>>,
    list: DownloadList,
    mtm: MainThreadMarker,
) {
    super::crash_journal::note(format!(
        "download started from {}",
        super::crash_journal::site_of_url(page_url.as_deref(), list.is_private())
    ));
    let manager = manager(mtm);
    let id = manager.ivars().next_id.get();
    manager.ivars().next_id.set(id + 1);
    unsafe { download.setDelegate(Some(ProtocolObject::from_ref(&*manager))) };
    let file_name = unsafe { download.originalRequest() }
        .and_then(|request| request.URL())
        .and_then(|url| url.lastPathComponent())
        .map(|name| file_names::sanitize(&name.to_string()))
        .unwrap_or_default();
    manager.ivars().records.borrow_mut().push(DownloadRecord {
        id,
        download: download.retain(),
        web_view: Weak::from_retained(&web_view.retain()),
        resume_data: None,
        pausing: false,
        stopped: false,
        resumed: false,
        note: None,
        page_url,
        list,
        unlisted: false,
        destination: None,
        file_name,
        state: DownloadState::InProgress { fraction: None },
        started_at: crate::services::library::now(),
    });
    manager.start_progress_timer();
    manager.downloads_changed();
}

/// This session's downloads of `list`, oldest first: those of the
/// standard windows, or those of one private window. No window lists
/// another list's downloads.
pub fn summaries(list: DownloadList, mtm: MainThreadMarker) -> Vec<DownloadSummary> {
    let manager = manager(mtm);
    let records = manager.ivars().records.borrow();
    records
        .iter()
        .enumerate()
        .filter(|(_, record)| is_listed(record.list, record.unlisted, list))
        .map(|(index, record)| DownloadSummary {
            index,
            file_name: record.file_name.clone(),
            path: record.destination.clone(),
            note: record.note,
            state: match record.state {
                DownloadState::InProgress { .. } => DownloadState::InProgress {
                    fraction: progress_fraction(&record.download),
                },
                state => state,
            },
        })
        .collect()
}

/// Whether a downloaded file is a picture the library can preview (by its
/// extension).
pub fn is_previewable_image(path: &Path) -> bool {
    const IMAGE_EXTENSIONS: [&str; 8] =
        ["png", "jpg", "jpeg", "gif", "webp", "heic", "tiff", "bmp"];
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            IMAGE_EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str())
        })
}

/// Shows a finished download in Finder.
pub fn reveal(index: usize, mtm: MainThreadMarker) {
    let manager = manager(mtm);
    let destination = manager
        .ivars()
        .records
        .borrow()
        .get(index)
        .and_then(|record| record.destination.clone());
    if let Some(destination) = destination {
        let url = NSURL::fileURLWithPath(&NSString::from_str(&destination.to_string_lossy()));
        NSWorkspace::sharedWorkspace()
            .activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&[url]));
    }
}

/// Stops a running or paused download for good and removes what it
/// wrote so far. WebKit leaves the part it received at the destination
/// (measured, ADR 0036), where it would look like the whole file.
///
/// The record is marked as ended here. WebKit answers a cancel through
/// the block given to `cancel:` and is not known to call either delegate
/// method for it, so a cancelled download used to stay "in progress" for
/// the rest of the run: it could not be cleared, and the progress timer
/// kept refreshing every window twice a second (ADR 0035, F26).
pub fn cancel(index: usize, mtm: MainThreadMarker) {
    let manager = manager(mtm);
    {
        let mut records = manager.ivars().records.borrow_mut();
        let Some(record) = records.get_mut(index) else {
            return;
        };
        stop_record(record);
    }
    manager.downloads_changed();
}

/// Ends `record` if it runs or is paused; see [`cancel`].
fn stop_record(record: &mut DownloadRecord) {
    match record.state.stage() {
        Stage::Running => {
            record.state = DownloadState::Failed;
            record.pausing = false;
            record.stopped = true;
            unsafe { record.download.cancel(None) };
            // WebKit may still hold the file open; removing its name is
            // enough, and what is written after that goes nowhere.
            remove_partial_file(record.destination.as_deref());
        }
        Stage::Paused => {
            record.state = DownloadState::Failed;
            record.resume_data = None;
            remove_partial_file(record.destination.as_deref());
        }
        Stage::Finished | Stage::Failed => {}
    }
}

/// Removes what a download that will never finish wrote so far. WebKit
/// leaves the part it received at the destination (a paused download
/// goes on from it); once the download is over for good, the half file
/// would only look like the real one.
fn remove_partial_file(destination: Option<&Path>) {
    if let Some(destination) = destination
        && let Err(error) = std::fs::remove_file(destination)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        eprintln!("wong: could not remove a partial download: {error}");
    }
}

/// Pauses a running download: WebKit stops the transfer and hands over
/// what it needs to go on later, which is kept in memory. When it hands
/// over nothing (the server cannot continue a transfer), the download
/// is listed as failed with the reason, not as paused.
pub fn pause(index: usize, mtm: MainThreadMarker) {
    let manager = manager(mtm);
    let (id, download) = {
        let mut records = manager.ivars().records.borrow_mut();
        let Some(record) = records.get_mut(index) else {
            return;
        };
        if record.state.stage() != Stage::Running || record.pausing {
            return;
        }
        record.pausing = true;
        (record.id, record.download.clone())
    };
    let fraction = progress_fraction(&download);
    let answered = manager.clone();
    let paused = RcBlock::new(move |resume_data: *mut NSData| {
        // SAFETY: WebKit passes resume data that is valid for the call,
        // or null; it is retained before the block returns.
        let resume_data = unsafe { Retained::retain(resume_data) };
        answered.pause_answered(id, resume_data, fraction);
    });
    unsafe { download.cancel(Some(&paused)) };
}

/// Goes on with a paused download, in the web view it started in when
/// that is still open, else in `fallback` (a web view of the window the
/// download is listed in, so the cookies come from the same kind of
/// store).
pub fn resume(index: usize, fallback: &WKWebView, mtm: MainThreadMarker) {
    let manager = manager(mtm);
    let (id, resume_data, web_view) = {
        let mut records = manager.ivars().records.borrow_mut();
        let Some(record) = records.get_mut(index) else {
            return;
        };
        let Some(resume_data) = record.resume_data.take() else {
            return;
        };
        record.state = DownloadState::InProgress { fraction: None };
        record.resumed = true;
        let web_view = record.web_view.load().unwrap_or_else(|| fallback.retain());
        (record.id, resume_data, web_view)
    };
    let answered = manager.clone();
    let resumed = RcBlock::new(move |download: std::ptr::NonNull<WKDownload>| {
        // SAFETY: WebKit passes the download it just started.
        let download = unsafe { download.as_ref() };
        answered.resume_started(id, download);
    });
    unsafe { web_view.resumeDownloadFromResumeData_completionHandler(&resume_data, &resumed) };
    manager.start_progress_timer();
    manager.downloads_changed();
}

/// How many downloads quitting would stop: the running and the paused
/// ones of every window, including those of closed private windows.
pub fn unfinished_count(mtm: MainThreadMarker) -> usize {
    let manager = manager(mtm);
    let records = manager.ivars().records.borrow();
    download_rules::stopped_by_quitting(records.iter().map(|record| record.state.stage()))
}

/// Stops every running and paused download, before quitting: a paused
/// one could not be resumed in the next run anyway (its resume data is
/// never written to disk), and a half file must not stay behind looking
/// whole.
pub fn stop_all(mtm: MainThreadMarker) {
    let manager = manager(mtm);
    for record in manager.ivars().records.borrow_mut().iter_mut() {
        stop_record(record);
    }
    manager.downloads_changed();
}

/// A private window closed: its list ends with it. Downloads that ended
/// are forgotten (the files stay). One that is still running goes on,
/// because the file was asked for and stopping it would lose it without
/// a word; it is shown nowhere and forgotten when it ends. A paused one
/// is stopped: nothing is left that could resume it.
pub fn close_list(list: DownloadList, mtm: MainThreadMarker) {
    if !list.is_private() {
        return;
    }
    let manager = manager(mtm);
    {
        let mut records = manager.ivars().records.borrow_mut();
        for record in records.iter_mut().filter(|record| record.list == list) {
            if record.state.stage() == Stage::Paused {
                stop_record(record);
            }
        }
        records.retain(|record| record.list != list || !record.state.has_ended());
        for record in records.iter_mut().filter(|record| record.list == list) {
            record.unlisted = true;
        }
    }
    manager.downloads_changed();
}

/// Whether a download of `record_list` is shown in the list `asked`.
fn is_listed(record_list: DownloadList, unlisted: bool, asked: DownloadList) -> bool {
    record_list == asked && !unlisted
}

/// The folder downloads go to now, made ready: the one chosen in
/// Settings, created first when it is missing, or the standard
/// Downloads folder when there is none or it cannot be used
/// (`download_rules::save_folder`). When even the standard folder cannot
/// be made the reason is logged and the path returned anyway; the
/// download then fails and is listed as failed.
fn save_folder() -> download_rules::SaveFolder {
    download_rules::save_folder(
        settings::download_folder().as_deref(),
        &file_names::downloads_folder(),
        |folder| match file_names::ensure_folder(folder) {
            Ok(()) => true,
            Err(error) => {
                eprintln!("wong: could not create {}: {error}", folder.display());
                false
            }
        },
    )
}

/// Opens the folder downloads go to in Finder (creating it when it is
/// missing, so the command never does nothing).
pub fn show_downloads_folder() {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&save_folder().folder.to_string_lossy()));
    NSWorkspace::sharedWorkspace().openURL(&url);
}

/// Hands WebKit the place of a download, or none to cancel it.
fn answer_destination(completion: &RcBlock<dyn Fn(*mut NSURL)>, destination: Option<&Path>) {
    match destination {
        Some(destination) => {
            let url = NSURL::fileURLWithPath(&NSString::from_str(&destination.to_string_lossy()));
            completion.call((Retained::as_ptr(&url).cast_mut(),));
        }
        None => completion.call((std::ptr::null_mut(),)),
    }
}

/// Forgets the finished and failed downloads of `list` (the files stay):
/// "Clear list" in a window clears what that window lists.
pub fn clear_finished(list: DownloadList, mtm: MainThreadMarker) {
    let manager = manager(mtm);
    manager.ivars().records.borrow_mut().retain(|record| {
        record.list != list || !is_forgotten(record.state, record.started_at, i64::MIN)
    });
    manager.downloads_changed();
}

/// Forgets finished and failed downloads that started at or after
/// `cutoff` (seconds since 1970), for History > Clear History…. The files
/// stay on disk.
pub fn forget_finished_since(cutoff: i64, mtm: MainThreadMarker) {
    let manager = manager(mtm);
    manager
        .ivars()
        .records
        .borrow_mut()
        .retain(|record| !is_forgotten(record.state, record.started_at, cutoff));
    manager.downloads_changed();
}

/// Whether clearing from `cutoff` on removes a download from the list.
/// Running downloads always stay: removing one would hide a transfer that
/// is still writing a file, with no way left to cancel it. Paused ones
/// stay for the same reason: their half file is still there.
fn is_forgotten(state: DownloadState, started_at: i64, cutoff: i64) -> bool {
    state.has_ended() && started_at >= cutoff
}

impl DownloadManager {
    /// Applies `change` to the record of `download`, if it is listed.
    fn update_record(&self, download: &WKDownload, change: impl FnOnce(&mut DownloadRecord)) {
        let mut records = self.ivars().records.borrow_mut();
        if let Some(record) = records
            .iter_mut()
            .find(|record| std::ptr::eq(&*record.download, download))
        {
            change(record);
        }
    }

    /// Reads from the record of `download`; `None` when it is not listed.
    fn read_record<Value>(
        &self,
        download: &WKDownload,
        read: impl FnOnce(&DownloadRecord) -> Value,
    ) -> Option<Value> {
        let records = self.ivars().records.borrow();
        records
            .iter()
            .find(|record| std::ptr::eq(&*record.download, download))
            .map(read)
    }

    /// Applies `change` to the record with `id`, if it is still listed.
    fn update_record_with_id(&self, id: u64, change: impl FnOnce(&mut DownloadRecord)) {
        let mut records = self.ivars().records.borrow_mut();
        if let Some(record) = records.iter_mut().find(|record| record.id == id) {
            change(record);
        }
    }

    /// A free name for `suggested_name` in `folder`. Names promised to
    /// downloads that have not created their file yet count as taken.
    fn unique_destination(&self, folder: &Path, suggested_name: &str) -> PathBuf {
        let reserved: Vec<PathBuf> = self
            .ivars()
            .records
            .borrow()
            .iter()
            .filter(|record| !record.state.has_ended())
            .filter_map(|record| record.destination.clone())
            .collect();
        file_names::unique_destination(folder, suggested_name, &reserved, |path| path.exists())
    }

    /// Records the decided file and note on the record of `download`.
    fn use_destination(&self, download: &WKDownload, destination: &Path, note: Option<Note>) {
        let file_name = destination
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.update_record(download, |record| {
            record.file_name = file_name;
            record.destination = Some(destination.to_path_buf());
            record.note = note;
        });
    }

    /// The save panel answered for the download `id`. `chosen` is the
    /// file the user named; the name is sanitised again and made unique,
    /// so the rules hold wherever the file goes. A file the user agreed
    /// to replace in the panel is moved to the Trash first, never
    /// overwritten. No answer, or a download that was stopped while the
    /// panel was open, cancels the download and takes it off the list.
    fn destination_chosen(
        &self,
        id: u64,
        chosen: Option<PathBuf>,
        completion: &RcBlock<dyn Fn(*mut NSURL)>,
    ) {
        let download = {
            let records = self.ivars().records.borrow();
            records
                .iter()
                .find(|record| record.id == id && record.state.stage() == Stage::Running)
                .map(|record| record.download.clone())
        };
        let folder_and_name = chosen
            .as_deref()
            .and_then(|chosen| Some((chosen.parent()?, chosen.file_name()?.to_string_lossy())));
        let (Some(download), Some((folder, name))) = (download, folder_and_name) else {
            answer_destination(completion, None);
            self.ivars()
                .records
                .borrow_mut()
                .retain(|record| record.id != id);
            return self.downloads_changed();
        };
        if let Some(existing) = chosen.as_deref().filter(|chosen| chosen.exists()) {
            move_to_trash(existing);
        }
        let destination = self.unique_destination(folder, &file_names::sanitize(&name));
        self.use_destination(&download, &destination, None);
        answer_destination(completion, Some(&destination));
        self.downloads_changed();
    }

    /// WebKit answered a pause: with resume data the download is paused,
    /// without it it has failed (`download_rules::stage_after_pause`).
    fn pause_answered(
        &self,
        id: u64,
        resume_data: Option<Retained<NSData>>,
        fraction: Option<f64>,
    ) {
        self.update_record_with_id(id, |record| {
            if !record.pausing {
                // Stopped for good while WebKit was answering.
                return;
            }
            record.pausing = false;
            let (stage, note) = download_rules::stage_after_pause(resume_data.is_some());
            record.state = match stage {
                Stage::Paused => DownloadState::Paused { fraction },
                _ => DownloadState::Failed,
            };
            record.note = note.or(record.note);
            record.resume_data = resume_data;
            if stage != Stage::Paused {
                remove_partial_file(record.destination.as_deref());
            }
        });
        self.forget_ended_unlisted_downloads();
        self.downloads_changed();
    }

    /// WebKit started the download that goes on from a pause; it takes
    /// the paused one's place in the list. When the record is gone by
    /// now, or was stopped or paused again while WebKit was starting the
    /// transfer (those reached the old, finished `WKDownload`), the new
    /// transfer is unwanted: it is stopped and what it wrote is removed,
    /// as [`cancel`] does.
    fn resume_started(&self, id: u64, download: &WKDownload) {
        unsafe { download.setDelegate(Some(ProtocolObject::from_ref(self))) };
        let mut wanted = false;
        let mut unwanted_file = None;
        self.update_record_with_id(id, |record| {
            if record.state.has_ended() {
                unwanted_file = record.destination.clone();
            } else {
                record.download = download.retain();
                wanted = true;
            }
        });
        if !wanted {
            unsafe { download.cancel(None) };
            remove_partial_file(unwanted_file.as_deref());
        }
        self.downloads_changed();
    }

    /// Drops the downloads of closed private windows that have ended
    /// (`close_list`).
    fn forget_ended_unlisted_downloads(&self) {
        self.ivars()
            .records
            .borrow_mut()
            .retain(|record| !record.unlisted || !record.state.has_ended());
    }

    /// Tells the windows the list changed, and stops the progress timer
    /// once nothing is receiving data.
    fn downloads_changed(&self) {
        if let Some(handler) = self.ivars().on_change.get() {
            handler();
        }
        let any_running = self
            .ivars()
            .records
            .borrow()
            .iter()
            .any(|record| matches!(record.state, DownloadState::InProgress { .. }));
        if !any_running && let Some(timer) = self.ivars().progress_timer.borrow_mut().take() {
            timer.invalidate();
        }
    }

    /// Starts refreshing the windows every [`PROGRESS_REFRESH_SECONDS`]
    /// while a download runs; [`Self::downloads_changed`] stops it.
    fn start_progress_timer(&self) {
        if self.ivars().progress_timer.borrow().is_some() {
            return;
        }
        let tick = RcBlock::new(|_timer: std::ptr::NonNull<NSTimer>| {
            if let Some(mtm) = MainThreadMarker::new() {
                let manager = manager(mtm);
                if let Some(handler) = manager.ivars().on_change.get() {
                    handler();
                }
            }
        });
        let timer = unsafe {
            NSTimer::scheduledTimerWithTimeInterval_repeats_block(
                PROGRESS_REFRESH_SECONDS,
                true,
                &tick,
            )
        };
        *self.ivars().progress_timer.borrow_mut() = Some(timer);
    }
}

/// Moves a file the user agreed to replace to the Trash, so that
/// replacing loses nothing. When that fails the file stays and the
/// download gets a numbered name beside it.
fn move_to_trash(file: &Path) {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&file.to_string_lossy()));
    let result = NSFileManager::defaultManager().trashItemAtURL_resultingItemURL_error(&url, None);
    if let Err(error) = result {
        eprintln!(
            "wong: could not move {} to the Trash: {}",
            file.display(),
            error.localizedDescription()
        );
    }
}

/// Completed fraction, or `None` while the total size is unknown.
fn progress_fraction(download: &WKDownload) -> Option<f64> {
    // WKDownload adopts NSProgressReporting.
    let progress: Retained<NSProgress> = unsafe { msg_send![download, progress] };
    (progress.totalUnitCount() > 0).then(|| progress.fractionCompleted())
}

/// Sets the quarantine attribute Gatekeeper reads, with where the file came
/// from. Without it, downloaded apps and scripts would open unchecked.
/// Private downloads keep the attribute but not the addresses, which macOS
/// would otherwise also log in its quarantine events database.
fn mark_as_quarantined(
    destination: &Path,
    download: &WKDownload,
    page_url: Option<&NSURL>,
    private: bool,
) {
    let file_url = NSURL::fileURLWithPath(&NSString::from_str(&destination.to_string_lossy()));
    let mut keys = vec![
        NSString::from_str("LSQuarantineAgentName"),
        NSString::from_str("LSQuarantineType"),
    ];
    let mut values: Vec<Retained<AnyObject>> = vec![
        NSString::from_str("wong").into(),
        NSString::from_str("LSQuarantineTypeWebDownload").into(),
    ];
    let source = if private {
        None
    } else {
        unsafe { download.originalRequest() }.and_then(|request| request.URL())
    };
    let page_url = page_url.filter(|_| !private);
    if let Some(source) = source {
        keys.push(NSString::from_str("LSQuarantineDataURL"));
        values.push(source.into());
    }
    if let Some(page) = page_url {
        keys.push(NSString::from_str("LSQuarantineOriginURL"));
        values.push(page.retain().into());
    }
    let key_references: Vec<&NSString> = keys.iter().map(|key| &**key).collect();
    let properties = NSDictionary::from_retained_objects(&key_references, &values);
    let result = unsafe {
        file_url.setResourceValue_forKey_error(
            Some(&properties),
            objc2_foundation::NSURLQuarantinePropertiesKey,
        )
    };
    if let Err(error) = result {
        eprintln!(
            "wong: could not quarantine {}: {}",
            destination.display(),
            error.localizedDescription()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_recognised_by_extension() {
        assert!(is_previewable_image(Path::new("/d/Photo.JPG")));
        assert!(is_previewable_image(Path::new("a.webp")));
        assert!(!is_previewable_image(Path::new("a.pdf")));
        assert!(!is_previewable_image(Path::new("README")));
    }

    #[test]
    fn clearing_forgets_finished_downloads_in_the_period_only() {
        let cutoff = 1_000;
        assert!(is_forgotten(DownloadState::Finished, 1_000, cutoff));
        assert!(is_forgotten(DownloadState::Failed, 2_000, cutoff));
        assert!(!is_forgotten(DownloadState::Finished, 999, cutoff));
        assert!(!is_forgotten(
            DownloadState::InProgress {
                fraction: Some(0.5)
            },
            2_000,
            cutoff
        ));
        assert!(
            !is_forgotten(
                DownloadState::Paused {
                    fraction: Some(0.5)
                },
                2_000,
                cutoff
            ),
            "a paused download keeps its row"
        );
        assert!(is_forgotten(DownloadState::Finished, 0, i64::MIN));
    }

    #[test]
    fn a_private_window_lists_only_its_own_downloads() {
        let first = DownloadList::new_private();
        let second = DownloadList::new_private();
        assert_ne!(first, second);
        assert!(first.is_private() && !DownloadList::Standard.is_private());

        assert!(is_listed(first, false, first));
        assert!(!is_listed(first, false, second), "another private window");
        assert!(!is_listed(first, false, DownloadList::Standard));
        assert!(!is_listed(DownloadList::Standard, false, first));
        assert!(is_listed(
            DownloadList::Standard,
            false,
            DownloadList::Standard
        ));
        // Still running when its window closed: shown nowhere.
        assert!(!is_listed(first, true, first));
    }
}
