//! Downloads: saving files from the web into ~/Downloads.
//!
//! WebKit turns a navigation into a `WKDownload` when the page asks for it
//! (`download` attribute, `Content-Disposition: attachment`) or cannot be
//! shown (the window controller decides; see `decide_navigation`). The
//! controller hands each download to [`attach`]; from then on the shared
//! [`DownloadManager`] is its delegate.
//!
//! - Files go to the Downloads folder under a safe, unique name
//!   (`file_names`), never overwriting anything.
//! - Finished files get the macOS quarantine attribute, so Gatekeeper checks
//!   downloaded apps and scripts before they first open.
//! - The list lives in memory for this session only; nothing about
//!   downloads is written to disk besides the files themselves.
//! - Every private window has a list of its own ([`DownloadList`]), which
//!   ends with the window: what it downloaded is not shown in a private
//!   window opened later (ADR 0035, F27).

pub mod file_names;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;

use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{
    MainThreadMarker, NSArray, NSDictionary, NSError, NSProgress, NSString, NSTimer, NSURL,
    NSURLResponse,
};
use objc2_web_kit::{WKDownload, WKDownloadDelegate};

/// How often the toolbar refreshes progress while files are downloading.
const PROGRESS_REFRESH_SECONDS: f64 = 0.5;

/// Where one download stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DownloadState {
    /// Waiting for a destination or receiving data; `fraction` is 0...1, or
    /// `None` when the size is unknown.
    InProgress {
        fraction: Option<f64>,
    },
    Finished,
    Failed,
}

/// What the Downloads menu shows for one download.
#[derive(Clone, Debug)]
pub struct DownloadSummary {
    /// Position in the manager's list, for `reveal` and `cancel`.
    pub index: usize,
    pub file_name: String,
    pub state: DownloadState,
    /// Where the file is saved, once known.
    pub path: Option<PathBuf>,
}

/// The list a download is shown in: the one shared by all standard
/// windows, or the list of one private window. "Two private windows never
/// share anything" holds for their downloads too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadList {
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

    pub fn is_private(self) -> bool {
        matches!(self, DownloadList::Private(_))
    }
}

struct DownloadRecord {
    download: Retained<WKDownload>,
    /// Page the download started from, recorded in the quarantine data.
    page_url: Option<Retained<NSURL>>,
    /// Where the download is listed. For a private window's list the
    /// quarantine data also leaves out where the file came from.
    list: DownloadList,
    /// The private window of `list` closed while this download was still
    /// running. The transfer goes on (the file was asked for), but it is
    /// shown nowhere and forgotten as soon as it ends.
    unlisted: bool,
    destination: Option<PathBuf>,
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
            // Names promised to downloads that have not created their
            // file yet count as taken.
            let reserved: Vec<PathBuf> = self
                .ivars()
                .records
                .borrow()
                .iter()
                .filter(|record| matches!(record.state, DownloadState::InProgress { .. }))
                .filter_map(|record| record.destination.clone())
                .collect();
            let destination = file_names::unique_destination(
                &ready_downloads_folder(),
                &suggested_filename.to_string(),
                &reserved,
                |path| path.exists(),
            );
            let file_name = destination
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            self.update_record(download, |record| {
                record.file_name = file_name.clone();
                record.destination = Some(destination.clone());
            });
            let url = NSURL::fileURLWithPath(&NSString::from_str(&destination.to_string_lossy()));
            completion_handler.call((Retained::as_ptr(&url).cast_mut(),));
        }

        #[unsafe(method(downloadDidFinish:))]
        fn download_did_finish(&self, download: &WKDownload) {
            self.update_record(download, |record| {
                record.state = DownloadState::Finished;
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
            // marking it twice changes nothing.
            self.update_record(download, |record| record.state = DownloadState::Failed);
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

/// Takes over a download WebKit just started from `page_url`; `list` is
/// the list of the window it started in.
pub fn attach(
    download: &WKDownload,
    page_url: Option<Retained<NSURL>>,
    list: DownloadList,
    mtm: MainThreadMarker,
) {
    let manager = manager(mtm);
    unsafe { download.setDelegate(Some(ProtocolObject::from_ref(&*manager))) };
    let file_name = unsafe { download.originalRequest() }
        .and_then(|request| request.URL())
        .and_then(|url| url.lastPathComponent())
        .map(|name| file_names::sanitize(&name.to_string()))
        .unwrap_or_default();
    manager.ivars().records.borrow_mut().push(DownloadRecord {
        download: download.retain(),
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
pub fn is_previewable_image(path: &std::path::Path) -> bool {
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

/// Stops a running download; the partial file is removed by WebKit.
///
/// The record is marked as ended here. WebKit answers a cancel through
/// the block given to `cancel:` and is not known to call either delegate
/// method for it, so a cancelled download used to stay "in progress" for
/// the rest of the run: it could not be cleared, and the progress timer
/// kept refreshing every window twice a second (ADR 0035, F26).
pub fn cancel(index: usize, mtm: MainThreadMarker) {
    let manager = manager(mtm);
    let download = {
        let mut records = manager.ivars().records.borrow_mut();
        let Some(record) = records.get_mut(index) else {
            return;
        };
        if !matches!(record.state, DownloadState::InProgress { .. }) {
            return;
        }
        record.state = DownloadState::Failed;
        record.download.clone()
    };
    unsafe { download.cancel(None) };
    manager.downloads_changed();
}

/// A private window closed: its list ends with it. Downloads that ended
/// are forgotten (the files stay). One that is still running goes on,
/// because the file was asked for and stopping it would lose it without
/// a word; it is shown nowhere and forgotten when it ends.
pub fn close_list(list: DownloadList, mtm: MainThreadMarker) {
    if !list.is_private() {
        return;
    }
    let manager = manager(mtm);
    {
        let mut records = manager.ivars().records.borrow_mut();
        records.retain(|record| {
            record.list != list || matches!(record.state, DownloadState::InProgress { .. })
        });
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

/// The Downloads folder, created first when it is missing. When it
/// cannot be made the reason is logged and the path returned anyway; the
/// download then fails and is listed as failed, as before.
fn ready_downloads_folder() -> PathBuf {
    let folder = file_names::downloads_folder();
    if let Err(error) = file_names::ensure_folder(&folder) {
        eprintln!("wong: could not create the Downloads folder: {error}");
    }
    folder
}

/// Opens the Downloads folder in Finder (creating it when it is
/// missing, so the command never does nothing).
pub fn show_downloads_folder() {
    let url = NSURL::fileURLWithPath(&NSString::from_str(
        &ready_downloads_folder().to_string_lossy(),
    ));
    NSWorkspace::sharedWorkspace().openURL(&url);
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
/// is still writing a file, with no way left to cancel it.
fn is_forgotten(state: DownloadState, started_at: i64, cutoff: i64) -> bool {
    !matches!(state, DownloadState::InProgress { .. }) && started_at >= cutoff
}

impl DownloadManager {
    fn update_record(&self, download: &WKDownload, change: impl FnOnce(&mut DownloadRecord)) {
        let mut records = self.ivars().records.borrow_mut();
        if let Some(record) = records
            .iter_mut()
            .find(|record| std::ptr::eq(&*record.download, download))
        {
            change(record);
        }
    }

    /// Drops the downloads of closed private windows that have ended
    /// (`close_list`).
    fn forget_ended_unlisted_downloads(&self) {
        self.ivars().records.borrow_mut().retain(|record| {
            !record.unlisted || matches!(record.state, DownloadState::InProgress { .. })
        });
    }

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
    destination: &std::path::Path,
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

    #[test]
    fn pictures_are_recognised_by_extension() {
        assert!(super::is_previewable_image(std::path::Path::new(
            "/d/Photo.JPG"
        )));
        assert!(super::is_previewable_image(std::path::Path::new("a.webp")));
        assert!(!super::is_previewable_image(std::path::Path::new("a.pdf")));
        assert!(!super::is_previewable_image(std::path::Path::new("README")));
    }

    use super::*;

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
