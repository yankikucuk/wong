//! Modal dialogs and sheets that more than one window uses, and
//! [`run_panel`], which every open and save panel of them is answered
//! through.

use std::path::PathBuf;

use objc2_app_kit::{NSModalResponseOK, NSSavePanel};

pub mod code_dialogs;
pub mod container_ui;
pub mod crash_notice;
pub mod download_dialogs;
pub mod folder_dialogs;
pub mod icon_choices;
pub mod library_dialogs;
pub mod password_dialogs;
pub mod proxy_dialog;
pub mod search_engine_dialog;
pub mod search_shortcut_dialog;
pub mod workspace_dialogs;

/// Runs `panel` (an open or a save panel) app-modal and returns the file
/// or folder it was answered with, or `None` when it was cancelled.
pub fn run_panel(panel: &NSSavePanel) -> Option<PathBuf> {
    if panel.runModal() != NSModalResponseOK {
        return None;
    }
    let path = panel.URL()?.path()?;
    Some(PathBuf::from(path.to_string()))
}
