//! The downloads list (decision 55, ADR 0034 step S6): the downloads
//! button of the sidebar's footer, and of the toolbar when tabs are on
//! top, opens a panel of the shared kind (`design::panel`) instead of a
//! menu.
//!
//! The panel lists this session's most recent downloads, newest first. A
//! finished one shows its file in Finder when clicked (a finished picture
//! leads with a small preview); a running one shows how far it is and a
//! button that stops it; a failed one says so. Under the list: the
//! Downloads folder and clearing the list. The whole list is in the
//! library's Downloads section.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AllocAnyThread, MainThreadOnly, sel};
use objc2_app_kit::{NSControlSize, NSImage, NSView};
use objc2_foundation::{MainThreadMarker, NSString};

use super::BrowserWindowController;
use super::floating_panel::PanelKind;
use crate::localization::{Text, text};
use crate::services::downloads::{self, DownloadState, DownloadSummary};
use crate::ui::design::controls::{self, Weight};
use crate::ui::design::panel::{self, Panel, RowContent};
use crate::ui::design::{colors, symbol_size};

/// Most downloads the panel lists; older ones are in the library.
const MAXIMUM_ROWS: usize = 8;

impl BrowserWindowController {
    /// The downloads button: opens the panel, or closes it when it is
    /// open.
    pub(super) fn show_downloads_panel(&self) {
        if self.open_panel_kind() == Some(PanelKind::Downloads) {
            self.dismiss_panel();
            return;
        }
        let panel = Panel::new(self.surfaces().floating, self.mtm());
        self.fill_downloads_panel(&panel);
        self.present_panel(PanelKind::Downloads, panel);
    }

    /// Fills the open downloads panel again; called whenever downloads
    /// change and while files download.
    pub(super) fn refresh_downloads_panel(&self) {
        self.refill_panel(PanelKind::Downloads, |panel| {
            self.fill_downloads_panel(panel);
        });
    }

    fn fill_downloads_panel(&self, panel: &Panel) {
        let mtm = self.mtm();
        let target: &AnyObject = self;
        let summaries = downloads::summaries(self.download_list(), mtm);
        panel.add(&panel::header(
            None,
            text(Text::ToolbarDownloads),
            None,
            None,
            mtm,
        ));
        if !summaries.is_empty() {
            let rows: Vec<Retained<NSView>> = summaries
                .iter()
                .rev()
                .take(MAXIMUM_ROWS)
                .map(|download| download_row(download, target, mtm))
                .collect();
            panel.add(&panel::group(&rows, mtm));
        }
        let mut actions = vec![(Text::DownloadsShowFolder, sel!(showDownloadsFolder:))];
        if !summaries.is_empty() {
            actions.push((Text::DownloadsClear, sel!(clearDownloads:)));
        }
        let actions: Vec<Retained<NSView>> = actions
            .into_iter()
            .map(|(title, action)| {
                panel::action_row(
                    &RowContent {
                        title: text(title),
                        ..RowContent::default()
                    },
                    action,
                    target,
                    mtm,
                )
                .0
            })
            .collect();
        panel.add(&panel::group(&actions, mtm));
        if summaries.is_empty() {
            panel.add(&panel::hint(text(Text::LibraryNoDownloads), mtm));
        }
    }
}

/// One download as a row of the list.
fn download_row(
    download: &DownloadSummary,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let name = if download.file_name.is_empty() {
        text(Text::DownloadPreparing)
    } else {
        &download.file_name
    };
    let icon = file_icon(download);
    match download.state {
        DownloadState::Finished => {
            let (row, button) = panel::action_row(
                &RowContent {
                    icon: Some(&icon),
                    title: name,
                    ..RowContent::default()
                },
                sel!(revealLibraryDownload:),
                target,
                mtm,
            );
            button.setTag(download.index as isize);
            button.setToolTip(Some(&NSString::from_str(text(Text::LibraryFinished))));
            row
        }
        DownloadState::Failed => panel::row(
            &RowContent {
                icon: Some(&icon),
                title: name,
                detail: Some(text(Text::DownloadFailed)),
                ..RowContent::default()
            },
            mtm,
        ),
        DownloadState::InProgress { fraction } => {
            let progress = progress_text(fraction);
            let stop = controls::symbol_button(
                "xmark.circle.fill",
                symbol_size::MEDIUM,
                text(Text::DownloadCancel),
                sel!(cancelDownloadFromRow:),
                target,
                mtm,
            );
            stop.setControlSize(NSControlSize::Small);
            stop.setContentTintColor(Some(&colors::TEXT_SECONDARY.color()));
            stop.setTag(download.index as isize);
            panel::row(
                &RowContent {
                    icon: Some(&icon),
                    title: name,
                    detail: Some(&progress),
                    trailing: Some(&stop),
                },
                mtm,
            )
        }
    }
}

/// How far a running download is: a percentage, or an ellipsis while its
/// size is unknown. The library's Downloads section says it the same way.
pub(super) fn progress_text(fraction: Option<f64>) -> String {
    match fraction {
        Some(fraction) => format!("{:.0} %", fraction.clamp(0.0, 1.0) * 100.0),
        None => "…".to_string(),
    }
}

/// What leads a download's row: the picture itself for a finished image,
/// else a quiet document symbol.
fn file_icon(download: &DownloadSummary) -> Retained<NSImage> {
    download
        .path
        .as_deref()
        .filter(|path| {
            download.state == DownloadState::Finished && downloads::is_previewable_image(path)
        })
        .and_then(|path| {
            NSImage::initWithContentsOfFile(
                NSImage::alloc(),
                &NSString::from_str(&path.to_string_lossy()),
            )
        })
        .unwrap_or_else(|| {
            controls::tinted_symbol_image(
                "doc",
                symbol_size::MEDIUM,
                Weight::Regular,
                &colors::TEXT_SECONDARY.color(),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::progress_text;

    #[test]
    fn progress_reads_as_a_whole_percentage() {
        assert_eq!(progress_text(Some(0.0)), "0 %");
        assert_eq!(progress_text(Some(0.426)), "43 %");
        assert_eq!(progress_text(Some(1.0)), "100 %");
        // A server that sends more than it announced stays at the top.
        assert_eq!(progress_text(Some(1.4)), "100 %");
        assert_eq!(progress_text(None), "…");
    }
}
