//! The library panel (project decision 42), like Zen's Library: downloads,
//! history and bookmarks in a glass panel that slides over the sidebar, so
//! they are at hand without opening a page or a window.
//!
//! - **Downloads:** newest first, with progress; finished pictures show a
//!   small preview (Zen's media preview). Clicking a finished one shows it
//!   in Finder.
//! - **History:** recent pages, or those matching the search field.
//! - **Bookmarks:** the bookmark tree, folders as headings.
//!
//! Pages open in a new tab. View > Show Library (⌥⌘L) and the panel's ×
//! open and close it; it is offered in the sidebar layout only.

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AllocAnyThread, DefinedClass, MainThreadOnly, sel};
use objc2_app_kit::{
    NSButton, NSColor, NSFont, NSImage, NSLineBreakMode, NSScrollView, NSSearchField,
    NSSegmentSwitchTracking, NSSegmentedControl, NSStackView, NSTextAlignment, NSTextField,
    NSUserInterfaceItemIdentification, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSSize, NSString};

use super::sidebar_metrics;
use super::{BrowserWindowController, TabLayout};
use crate::localization::{Text, text};
use crate::services::downloads::{self, DownloadState};
use crate::services::library::{self, BookmarkNode, NodeKind};
use crate::ui::design::controls::{self, Weight};
use crate::ui::design::{radius, space, symbol_size, type_size};

/// The panel covers the sidebar; its content starts below the window
/// buttons' row, like the sidebar's own controls.
const LIBRARY_TOP_INSET: f64 = 44.0;

/// Most history entries listed.
const HISTORY_LIMIT: usize = 60;
const PREVIEW_SIZE: f64 = 28.0;

/// The panel's sections, in the picker's order.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Downloads,
    History,
    Bookmarks,
}

impl Section {
    const ALL: [Section; 3] = [Section::Downloads, Section::History, Section::Bookmarks];

    fn title(self) -> Text {
        match self {
            Section::Downloads => Text::LibraryDownloads,
            Section::History => Text::LibraryHistory,
            Section::Bookmarks => Text::LibraryBookmarks,
        }
    }
}

/// The open panel.
pub struct LibraryPanel {
    root: Retained<NSView>,
    section: Cell<Section>,
    search: Retained<NSSearchField>,
    list: Retained<NSStackView>,
}

impl BrowserWindowController {
    /// View > Show Library: opens the panel over the sidebar, or closes it.
    pub(super) fn toggle_library(&self) {
        if self
            .ivars()
            .library_panel
            .borrow_mut()
            .take()
            .is_some_and(|open| {
                open.root.removeFromSuperview();
                true
            })
        {
            return;
        }
        if self.ivars().layout.get() != TabLayout::Sidebar {
            return;
        }
        let Some(sidebar) = self.ivars().sidebar.get() else {
            return;
        };
        let panel = build_panel(self, self.mtm());
        sidebar.root.addSubview(&panel.root);
        for constraint in super::page_card::fill(&panel.root, &sidebar.root) {
            constraint.setActive(true);
        }
        *self.ivars().library_panel.borrow_mut() = Some(panel);
        self.refresh_library();
    }

    pub(super) fn is_library_open(&self) -> bool {
        self.ivars().library_panel.borrow().is_some()
    }

    pub(super) fn library_section_changed(&self, index: isize) {
        if let Some(open) = self.ivars().library_panel.borrow().as_ref() {
            let section = usize::try_from(index)
                .ok()
                .and_then(|index| Section::ALL.get(index).copied())
                .unwrap_or(Section::Downloads);
            open.section.set(section);
            open.search.setHidden(section != Section::History);
        }
        self.refresh_library();
    }

    /// Redraws the list of the chosen section (also when downloads change).
    /// Whether the library panel is open on its Downloads section.
    pub(super) fn library_shows_downloads(&self) -> bool {
        self.ivars()
            .library_panel
            .borrow()
            .as_ref()
            .is_some_and(|open| open.section.get() == Section::Downloads)
    }

    pub(super) fn refresh_library(&self) {
        let panel = self.ivars().library_panel.borrow();
        let Some(open) = panel.as_ref() else {
            return;
        };
        let mtm = self.mtm();
        for old in open.list.arrangedSubviews().iter() {
            open.list.removeArrangedSubview(&old);
            old.removeFromSuperview();
        }
        let rows = match open.section.get() {
            Section::Downloads => download_rows(self.is_private(), self, mtm),
            Section::History => history_rows(&open.search.stringValue().to_string(), self, mtm),
            Section::Bookmarks => bookmark_rows(self, mtm),
        };
        for row in rows {
            open.list.addArrangedSubview(&row);
            row.widthAnchor()
                .constraintEqualToAnchor(&open.list.widthAnchor())
                .setActive(true);
        }
    }

    /// A history or bookmark row: opens its page in a new tab.
    pub(super) fn open_library_page(&self, address: &str) {
        self.open_new_tab(Some(address));
        self.show_selected_tab();
        self.schedule_refresh();
    }
}

fn build_panel(target: &AnyObject, mtm: MainThreadMarker) -> LibraryPanel {
    let labels: Vec<Retained<NSString>> = Section::ALL
        .iter()
        .map(|section| NSString::from_str(text(section.title())))
        .collect();
    // SAFETY: the target is the window controller, which outlives the
    // panel; the action exists on it.
    let picker = unsafe {
        NSSegmentedControl::segmentedControlWithLabels_trackingMode_target_action(
            &objc2_foundation::NSArray::from_retained_slice(&labels),
            NSSegmentSwitchTracking::SelectOne,
            Some(target),
            Some(sel!(librarySectionChanged:)),
            mtm,
        )
    };
    picker.setSelectedSegment(0);
    picker.setControlSize(objc2_app_kit::NSControlSize::Small);
    let close = unsafe {
        NSButton::buttonWithImage_target_action(
            &NSImage::imageWithSystemSymbolName_accessibilityDescription(
                &NSString::from_str("xmark"),
                Some(&NSString::from_str(text(Text::LibraryClose))),
            )
            .expect("SF Symbols ship with macOS"),
            Some(target),
            Some(sel!(toggleLibrary:)),
            mtm,
        )
    };
    close.setBordered(false);
    let header = NSStackView::new(mtm);
    header.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    header.addArrangedSubview(&picker);
    header.addArrangedSubview(&close);

    let search = NSSearchField::new(mtm);
    search.setPlaceholderString(Some(&NSString::from_str(text(Text::LibrarySearchHistory))));
    unsafe {
        search.setTarget(Some(target));
        search.setAction(Some(sel!(librarySearchChanged:)));
    }
    search.setHidden(true);

    let list = NSStackView::new(mtm);
    list.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    list.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
    list.setSpacing(space::HAIRLINE);
    list.setTranslatesAutoresizingMaskIntoConstraints(false);
    let document = super::tab_views::FlippedView::new(mtm);
    document.addSubview(&list);
    let scroll = NSScrollView::new(mtm);
    scroll.setDrawsBackground(false);
    scroll.setHasVerticalScroller(true);
    scroll.setAutohidesScrollers(true);
    scroll.setDocumentView(Some(&document));
    document.setTranslatesAutoresizingMaskIntoConstraints(false);
    for constraint in [
        list.topAnchor()
            .constraintEqualToAnchor(&document.topAnchor()),
        list.leadingAnchor()
            .constraintEqualToAnchor(&document.leadingAnchor()),
        list.trailingAnchor()
            .constraintEqualToAnchor(&document.trailingAnchor()),
        list.bottomAnchor()
            .constraintEqualToAnchor(&document.bottomAnchor()),
        document
            .widthAnchor()
            .constraintEqualToAnchor(&scroll.contentView().widthAnchor()),
        document
            .topAnchor()
            .constraintEqualToAnchor(&scroll.contentView().topAnchor()),
    ] {
        constraint.setActive(true);
    }

    let content = NSStackView::new(mtm);
    content.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    content.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
    content.setSpacing(space::MEDIUM);
    content.setEdgeInsets(NSEdgeInsets {
        top: LIBRARY_TOP_INSET,
        left: sidebar_metrics::side_padding(),
        bottom: sidebar_metrics::side_padding(),
        right: sidebar_metrics::side_padding(),
    });
    content.addArrangedSubview(&header);
    content.addArrangedSubview(&search);
    content.addArrangedSubview(&scroll);
    for view in [&*search as &NSView, &*scroll] {
        view.widthAnchor()
            .constraintEqualToAnchor_constant(&content.widthAnchor(), -20.0)
            .setActive(true);
    }

    let glass = controls::glass_surface(radius::PANEL, mtm);
    glass.setContentView(Some(&content));
    glass.setTranslatesAutoresizingMaskIntoConstraints(false);
    LibraryPanel {
        root: Retained::into_super(glass),
        section: Cell::new(Section::Downloads),
        search,
        list,
    }
}

fn download_rows(
    private: bool,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Vec<Retained<NSView>> {
    let downloads = downloads::summaries(private, mtm);
    if downloads.is_empty() {
        return vec![empty_line(Text::LibraryNoDownloads, mtm)];
    }
    let mut rows: Vec<Retained<NSView>> = downloads
        .iter()
        .rev()
        .map(|download| {
            let index = download.index;
            let status = match download.state {
                DownloadState::InProgress {
                    fraction: Some(fraction),
                } => format!("{:.0} %", fraction * 100.0),
                DownloadState::InProgress { fraction: None } => {
                    text(Text::LibraryDownloading).to_string()
                }
                DownloadState::Finished => text(Text::LibraryFinished).to_string(),
                DownloadState::Failed => text(Text::LibraryFailed).to_string(),
            };
            let preview = download
                .path
                .as_deref()
                .filter(|path| {
                    download.state == DownloadState::Finished
                        && downloads::is_previewable_image(path)
                })
                .and_then(|path| {
                    NSImage::initWithContentsOfFile(
                        NSImage::alloc(),
                        &NSString::from_str(&path.to_string_lossy()),
                    )
                });
            let row = row(
                &download.file_name,
                &status,
                preview.unwrap_or_else(|| {
                    controls::symbol_image("doc", symbol_size::MEDIUM, Weight::Regular, None)
                }),
                sel!(revealLibraryDownload:),
                target,
                mtm,
            );
            if let Some(button) = row.downcast_ref::<NSButton>() {
                button.setTag(index as isize);
                button.setEnabled(download.state == DownloadState::Finished);
            }
            row
        })
        .collect();
    let folder = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(text(Text::LibraryShowFolder)),
            Some(target),
            Some(sel!(showDownloadsFolder:)),
            mtm,
        )
    };
    rows.push(Retained::into_super(Retained::into_super(folder)));
    rows
}

fn history_rows(query: &str, target: &AnyObject, mtm: MainThreadMarker) -> Vec<Retained<NSView>> {
    let entries = library::with_library(|library| {
        if query.trim().is_empty() {
            library.recent_visits(HISTORY_LIMIT)
        } else {
            library.search_visits(query.trim(), HISTORY_LIMIT)
        }
    })
    .unwrap_or_default();
    if entries.is_empty() {
        return vec![empty_line(Text::LibraryNoHistory, mtm)];
    }
    entries
        .iter()
        .map(|entry| {
            let host = objc2_foundation::NSURL::URLWithString(&NSString::from_str(&entry.url))
                .and_then(|url| url.host())
                .map(|host| host.to_string())
                .unwrap_or_default();
            let title = if entry.title.trim().is_empty() {
                &entry.url
            } else {
                &entry.title
            };
            page_row(title, &host, &entry.url, "clock", target, mtm)
        })
        .collect()
}

fn bookmark_rows(target: &AnyObject, mtm: MainThreadMarker) -> Vec<Retained<NSView>> {
    let tree = library::with_library(library::Library::bookmark_tree).unwrap_or_default();
    let mut rows = Vec::new();
    add_bookmarks(&tree, 0, &mut rows, target, mtm);
    if rows.is_empty() {
        rows.push(empty_line(Text::LibraryNoBookmarks, mtm));
    }
    rows
}

fn add_bookmarks(
    nodes: &[BookmarkNode],
    depth: usize,
    rows: &mut Vec<Retained<NSView>>,
    target: &AnyObject,
    mtm: MainThreadMarker,
) {
    let indent = "    ".repeat(depth);
    for node in nodes {
        match (&node.kind, &node.url) {
            (NodeKind::Folder, _) => {
                let heading = NSTextField::labelWithString(
                    &NSString::from_str(&format!("{indent}{}", node.title)),
                    mtm,
                );
                heading.setFont(Some(&NSFont::boldSystemFontOfSize(11.0)));
                heading.setTextColor(Some(&NSColor::secondaryLabelColor()));
                rows.push(Retained::into_super(Retained::into_super(heading)));
                add_bookmarks(&node.children, depth + 1, rows, target, mtm);
            }
            (_, Some(url)) => {
                let title = format!("{indent}{}", node.title);
                rows.push(page_row(&title, "", url, "star", target, mtm));
            }
            _ => {}
        }
    }
}

/// A row that opens `address`; the address rides in the identifier.
fn page_row(
    title: &str,
    detail: &str,
    address: &str,
    symbol_name: &str,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let row = row(
        title,
        detail,
        controls::symbol_image(symbol_name, symbol_size::MEDIUM, Weight::Regular, None),
        sel!(openLibraryPage:),
        target,
        mtm,
    );
    if let Some(button) = row.downcast_ref::<NSButton>() {
        button.setIdentifier(Some(&NSString::from_str(address)));
        button.setToolTip(Some(&NSString::from_str(address)));
    }
    row
}

/// One borderless row: picture, title and a grey detail line.
fn row(
    title: &str,
    detail: &str,
    image: Retained<NSImage>,
    action: objc2::runtime::Sel,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let shown = if detail.is_empty() {
        format!(" {title}")
    } else {
        format!(" {title}\n {detail}")
    };
    let button = unsafe {
        NSButton::buttonWithTitle_image_target_action(
            &NSString::from_str(&shown),
            &image,
            Some(target),
            Some(action),
            mtm,
        )
    };
    image.setSize(NSSize::new(PREVIEW_SIZE, PREVIEW_SIZE));
    button.setBordered(false);
    button.setAlignment(NSTextAlignment::Left);
    button.setImagePosition(objc2_app_kit::NSCellImagePosition::ImageLeading);
    button.setFont(Some(&controls::font(type_size::CALLOUT, Weight::Regular)));
    if let Some(cell) = button.cell() {
        cell.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    }
    objc2_app_kit::NSAccessibility::setAccessibilityLabel(
        &*button,
        Some(&NSString::from_str(title)),
    );
    Retained::into_super(Retained::into_super(button))
}

fn empty_line(message: Text, mtm: MainThreadMarker) -> Retained<NSView> {
    let label = controls::secondary_label(text(message), type_size::BODY, mtm);
    Retained::into_super(Retained::into_super(label))
}
