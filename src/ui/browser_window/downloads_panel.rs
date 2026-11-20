//! The downloads list (decision 55, ADR 0034 step S6): the downloads
//! button of the sidebar's footer, and of the toolbar when tabs are on
//! top, opens a panel of the shared kind (`design::panel`) instead of a
//! menu.
//!
//! The panel lists this session's most recent downloads, newest first. A
//! finished one shows its file in Finder when clicked (a finished picture
//! leads with a small preview); a running one shows how far it is, with
//! buttons that pause and stop it; a paused one says so, with buttons
//! that resume and stop it; a failed one says so and, when there is one,
//! why (`download_rules::Note`). Under the list: the
//! Downloads folder and clearing the list. The whole list is in the
//! library's Downloads section.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AllocAnyThread, MainThreadOnly, sel};
use objc2_app_kit::{
    NSControlSize, NSImage, NSStackView, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSString};

use super::BrowserWindowController;
use super::floating_panel::PanelKind;
use crate::localization::{Text, text};
use crate::model::download_rules::{self, Note};
use crate::services::downloads::{self, DownloadState, DownloadSummary};
use crate::ui::design::controls::{self, Weight};
use crate::ui::design::panel::{self, Panel, RowContent};
use crate::ui::design::{palette, space, symbol_size, transient, type_size};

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
        let panel = Panel::new(self.mtm());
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

    /// Puts the header, the newest downloads and the folder and clear
    /// actions into `panel`.
    fn fill_downloads_panel(&self, panel: &Panel) {
        let mtm = self.mtm();
        let target: &AnyObject = self;
        let summaries = downloads::summaries(self.download_list(), mtm);
        // The newest running download's progress as a big rounded
        // numeral, the way LookAway shows its countdown.
        let progress = summaries
            .iter()
            .rev()
            .find_map(|download| match download.state {
                DownloadState::InProgress {
                    fraction: Some(fraction),
                } => Some(progress_text(Some(fraction))),
                _ => None,
            })
            .map(|progress| transient::numeral(&progress, type_size::LARGE_TITLE, mtm));
        panel.add(&panel::header(
            None,
            text(Text::ToolbarDownloads),
            None,
            progress.as_deref().map(|numeral| &**numeral as &NSView),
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
    let name = shown_name(download);
    let icon = file_icon(download);
    let status = status_text(download);
    let controls = row_controls(download, target, mtm);
    let content = RowContent {
        icon: Some(&icon),
        title: name,
        detail: status.as_deref(),
        trailing: controls.as_deref(),
    };
    let row = if download.state == DownloadState::Finished {
        let (row, button) = panel::action_row(&content, sel!(revealLibraryDownload:), target, mtm);
        button.setTag(download.index as isize);
        button.setToolTip(Some(&NSString::from_str(text(Text::LibraryFinished))));
        row
    } else {
        panel::row(&content, mtm)
    };
    if let Some(explanation) = note_explanation(download.note) {
        row.setToolTip(Some(&NSString::from_str(explanation)));
    }
    row
}

/// The name a download's row shows: its file's, or the "preparing"
/// note while the file has no name yet. The library's Downloads section
/// says it the same way.
pub(super) fn shown_name(download: &DownloadSummary) -> &str {
    if download.file_name.is_empty() {
        text(Text::DownloadPreparing)
    } else {
        &download.file_name
    }
}

/// What a download's row says at its far end: how far it is, that it is
/// paused, or how it ended when that needs saying. The library's
/// Downloads section says it the same way.
pub(super) fn status_text(download: &DownloadSummary) -> Option<String> {
    match (download.state, download.note) {
        (DownloadState::InProgress { fraction }, _) => Some(progress_text(fraction)),
        (DownloadState::Paused { fraction }, _) => {
            Some(paused_text(text(Text::DownloadPaused), fraction))
        }
        (DownloadState::Failed, Some(Note::CannotResume)) => {
            Some(text(Text::DownloadCannotResume).to_string())
        }
        (DownloadState::Failed, _) => Some(text(Text::DownloadFailed).to_string()),
        (DownloadState::Finished, Some(Note::SavedToStandardFolder)) => {
            Some(text(Text::DownloadInStandardFolder).to_string())
        }
        (DownloadState::Finished, _) => None,
    }
}

/// What the row says in the library's list, which is narrow: the same,
/// but how a download ended in one word. The reason is the row's
/// tooltip ([`note_explanation`]).
pub(super) fn short_status_text(download: &DownloadSummary) -> Option<String> {
    match download.state {
        DownloadState::Failed => Some(text(Text::DownloadFailed).to_string()),
        DownloadState::Finished => None,
        _ => status_text(download),
    }
}

/// The whole sentence behind a note, for the row's tooltip.
pub(super) fn note_explanation(note: Option<Note>) -> Option<&'static str> {
    match note? {
        Note::CannotResume => Some(text(Text::DownloadCannotResume)),
        Note::SavedToStandardFolder => Some(text(Text::DownloadSavedToStandardFolder)),
    }
}

/// "Paused" and how far the download was, when that is known.
fn paused_text(paused: &str, fraction: Option<f64>) -> String {
    match fraction {
        Some(_) => format!("{paused} · {}", progress_text(fraction)),
        None => paused.to_string(),
    }
}

/// The buttons at the end of a download's row, as its stage allows
/// (`download_rules::controls`): pause or resume, then stop. Each
/// button's tag is the download's index. `None` for a download that has
/// ended.
pub(super) fn row_controls(
    download: &DownloadSummary,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Option<Retained<NSView>> {
    let offered = download_rules::controls(download.state.stage());
    let buttons = [
        (
            offered.pause,
            "pause.circle.fill",
            Text::DownloadPause,
            sel!(pauseDownloadFromRow:),
        ),
        (
            offered.resume,
            "play.circle.fill",
            Text::DownloadResume,
            sel!(resumeDownloadFromRow:),
        ),
        (
            offered.stop,
            "xmark.circle.fill",
            Text::DownloadCancel,
            sel!(cancelDownloadFromRow:),
        ),
    ];
    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    stack.setSpacing(space::EXTRA_SMALL);
    // A stack view stretches unless told not to; the buttons stay
    // together at the row's far end.
    stack.setHuggingPriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityRequired,
        objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
    );
    for (_, symbol, label, action) in buttons.iter().filter(|(offered, ..)| *offered) {
        let button = controls::symbol_button(
            symbol,
            symbol_size::MEDIUM,
            text(*label),
            *action,
            target,
            mtm,
        );
        button.setControlSize(NSControlSize::Small);
        button.setContentTintColor(Some(&palette::TEXT_SECONDARY.color()));
        button.setTag(download.index as isize);
        stack.addArrangedSubview(&button);
    }
    (!stack.arrangedSubviews().is_empty()).then(|| Retained::into_super(stack))
}

/// How far a running download is: a percentage, or an ellipsis while its
/// size is unknown. The library's Downloads section says it the same way.
pub(super) fn progress_text(fraction: Option<f64>) -> String {
    match fraction {
        Some(fraction) => format!("{:.0} %", fraction.clamp(0.0, 1.0) * 100.0),
        None => "…".to_string(),
    }
}

/// The picture of a finished download, read from its file, when it is
/// one wong previews. The panel and the library's Downloads section both
/// lead such a row with it.
pub(super) fn download_preview(download: &DownloadSummary) -> Option<Retained<NSImage>> {
    let path = download.path.as_deref().filter(|path| {
        download.state == DownloadState::Finished && downloads::is_previewable_image(path)
    })?;
    NSImage::initWithContentsOfFile(
        NSImage::alloc(),
        &NSString::from_str(&path.to_string_lossy()),
    )
}

/// What leads a download's row: the picture itself for a finished image,
/// else a quiet document symbol.
fn file_icon(download: &DownloadSummary) -> Retained<NSImage> {
    download_preview(download).unwrap_or_else(|| {
        controls::tinted_symbol_image(
            "doc",
            symbol_size::MEDIUM,
            Weight::Regular,
            &palette::TEXT_SECONDARY.color(),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::{paused_text, progress_text};

    #[test]
    fn a_paused_download_says_how_far_it_was() {
        assert_eq!(paused_text("Paused", Some(0.426)), "Paused · 43 %");
        assert_eq!(paused_text("Paused", None), "Paused");
    }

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
