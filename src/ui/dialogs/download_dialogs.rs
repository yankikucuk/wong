//! The dialogs of downloads (project decision 57, ADR 0036 "Downloads"):
//! the save panel that names a file when "Ask where to save each file"
//! is on, the folder picker of Settings, and the question before
//! quitting with unfinished downloads.

use std::path::{Path, PathBuf};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSApplication, NSModalResponse, NSModalResponseOK,
    NSOpenPanel, NSSavePanel,
};
use objc2_foundation::{MainThreadMarker, NSString, NSURL, NSUserDefaults};

use crate::localization::{Text, text};
use crate::services::downloads::SaveQuestion;

/// Where AppKit keeps the folder a save panel was last confirmed in.
const LAST_PANEL_FOLDER_KEY: &str = "NSNavLastRootDirectory";

/// Shows the save panel for one download, as a sheet on the window in
/// front when there is one, and tells `done` the chosen file (`None`
/// when cancelled). The panel opens in the question's folder with the
/// sanitised name filled in.
///
/// AppKit remembers the folder a save panel was confirmed in. For a
/// private window that would be a record of where a private download
/// went, so what was remembered before is put back when the panel
/// closes.
pub fn ask_where_to_save(
    question: SaveQuestion,
    done: Box<dyn FnOnce(Option<PathBuf>)>,
    mtm: MainThreadMarker,
) {
    let panel = NSSavePanel::savePanel(mtm);
    panel.setDirectoryURL(Some(&file_url(&question.folder)));
    panel.setNameFieldStringValue(&NSString::from_str(&question.suggested_name));
    panel.setCanCreateDirectories(true);
    let remembered_folder = question.private.then(last_panel_folder);
    let answered_panel = panel.clone();
    let done = std::cell::Cell::new(Some(done));
    let answered = RcBlock::new(move |response: NSModalResponse| {
        if let Some(remembered_folder) = &remembered_folder {
            restore_last_panel_folder(remembered_folder.as_deref());
        }
        let chosen = (response == NSModalResponseOK)
            .then(|| answered_panel.URL())
            .flatten()
            .and_then(|url| url.path())
            .map(|path| PathBuf::from(path.to_string()));
        if let Some(done) = done.take() {
            done(chosen);
        }
    });
    match NSApplication::sharedApplication(mtm).mainWindow() {
        Some(window) => panel.beginSheetModalForWindow_completionHandler(&window, &answered),
        None => panel.beginWithCompletionHandler(&answered),
    }
}

/// Settings > General > "Choose…": a folder for downloads, starting at
/// `current`. `None` when cancelled.
pub fn choose_download_folder(current: &Path, mtm: MainThreadMarker) -> Option<PathBuf> {
    let panel = NSOpenPanel::openPanel(mtm);
    panel.setCanChooseFiles(false);
    panel.setCanChooseDirectories(true);
    panel.setCanCreateDirectories(true);
    panel.setAllowsMultipleSelection(false);
    panel.setDirectoryURL(Some(&file_url(current)));
    panel.setPrompt(Some(&NSString::from_str(text(Text::PanelChoose))));
    if panel.runModal() != NSModalResponseOK {
        return None;
    }
    let path = panel.URL()?.path()?;
    Some(PathBuf::from(path.to_string()))
}

/// Asks, once, whether to quit although `unfinished` downloads are
/// running or paused; they cannot go on in the next run. True means
/// quit and stop them.
pub fn confirm_quit_with_downloads(unfinished: usize, mtm: MainThreadMarker) -> bool {
    let alert = NSAlert::new(mtm);
    let question = if unfinished == 1 {
        text(Text::QuitDownloadsOne).to_string()
    } else {
        text(Text::QuitDownloadsMany).replace("{count}", &unfinished.to_string())
    };
    alert.setMessageText(&NSString::from_str(&question));
    alert.setInformativeText(&NSString::from_str(text(Text::QuitDownloadsDetail)));
    alert.addButtonWithTitle(&NSString::from_str(text(Text::QuitDownloadsQuit)));
    alert.addButtonWithTitle(&NSString::from_str(text(Text::DialogCancel)));
    alert.runModal() == NSAlertFirstButtonReturn
}

fn file_url(path: &Path) -> Retained<NSURL> {
    NSURL::fileURLWithPath_isDirectory(&NSString::from_str(&path.to_string_lossy()), true)
}

/// The folder AppKit remembers for save panels, if any.
fn last_panel_folder() -> Option<Retained<NSString>> {
    NSUserDefaults::standardUserDefaults().stringForKey(&NSString::from_str(LAST_PANEL_FOLDER_KEY))
}

/// Puts back what AppKit remembered before a private window's panel.
fn restore_last_panel_folder(folder: Option<&NSString>) {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str(LAST_PANEL_FOLDER_KEY);
    match folder {
        Some(folder) => unsafe { defaults.setObject_forKey(Some(folder), &key) },
        None => defaults.removeObjectForKey(&key),
    }
}
