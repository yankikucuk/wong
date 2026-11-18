//! The library (project decision 42; a mode of the sidebar since decision
//! 55, ADR 0034 step S6): downloads, history and bookmarks at hand
//! without opening a page or a window.
//!
//! The library is not a panel over the sidebar any more. While it is
//! open the sidebar keeps its header row (the window buttons, back,
//! forward, reload) and its footer, and between them the library stands
//! where the address field and the tabs were. Being a transient surface,
//! it stands on a transient surface (decisions 65/3A and 66, ADR 0042):
//! a capsule segmented control of three segments at its top, then the
//! chosen section's list, its rows like tab rows.
//! Nothing of the tab list is on screen meanwhile.
//!
//! - **Downloads:** newest first, with progress; a finished picture
//!   leads with a small preview. Clicking a finished one shows it in
//!   Finder.
//! - **History:** recent pages under day headings, or those matching the
//!   search field.
//! - **Bookmarks:** the bookmark tree, folders as labels.
//!
//! Rows lead with the site's icon when the window has loaded it or it is
//! kept on disk for a bookmark or a saved tab (`tab_icons`), else with a
//! globe. Showing a row only reads: a site that is merely in the history
//! never gets its icon stored by being listed here.
//!
//! Pages open in a new tab. Back to the tabs: the footer's library
//! button (which opened it), View > Show Library (⌥⌘L) again, or Esc.
//! The library is offered in the sidebar layout only.

use std::cell::Cell;
use std::ptr;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{AllocAnyThread, DefinedClass, MainThreadOnly, sel};
use objc2_app_kit::{
    NSColor, NSControl, NSImage, NSScrollView, NSSearchField, NSStackView, NSTextView,
    NSUserInterfaceItemIdentification, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSString};

use super::sidebar_metrics::{self, ROW_GAP, SECTION_GAP};
use super::tab_views::{self, FlippedView};
use super::{BrowserWindowController, TabLayout};
use crate::localization::{Text, text};
use crate::model::library_list::{self, HistoryLine, Section};
use crate::services::downloads::{self, DownloadState, DownloadSummary};
use crate::services::library::{self, BookmarkNode, NodeKind};
use crate::services::settings;
use crate::ui::design::transient::{self, CapsuleSegments, TransientSurface};
use crate::ui::design::{control_size, fields, palette, space};

/// Most history entries listed.
const HISTORY_LIMIT: usize = 60;

/// The open library.
pub struct LibraryPanel {
    root: Retained<NSView>,
    section: Cell<Section>,
    picker: CapsuleSegments,
    search: Retained<NSSearchField>,
    /// The surface the search field stands on: what is shown and hidden
    /// with the section.
    search_surface: Retained<NSView>,
    list: Retained<NSStackView>,
}

impl BrowserWindowController {
    /// View > Show Library and the footer's library button: puts the
    /// sidebar into library mode, or back to the tabs.
    pub(super) fn toggle_library(&self) {
        let Some(sidebar) = self.ivars().sidebar.get() else {
            return;
        };
        // Taken out in a statement of its own: the borrow must end before
        // the refreshes below ask whether the library is open. Held
        // through the block, it ended the app the first time the library
        // was closed.
        let open = self.ivars().library_panel.borrow_mut().take();
        if let Some(open) = open {
            sidebar.hide_library(&open.root);
            self.refresh_sidebar_address_slot();
            self.refresh_sidebar_controls();
            return;
        }
        // The icon rail has no room for a list.
        if self.ivars().layout.get() != TabLayout::Sidebar || sidebar.rail.get() {
            return;
        }
        // The palette's accent, as in Settings (decision 65/2A).
        let library = build_library(self, &palette::ACCENT.color(), self.mtm());
        // Esc on an empty search leaves the library (`handle_library_field_command`).
        unsafe {
            library
                .search
                .setDelegate(Some(ProtocolObject::from_ref(self)))
        };
        sidebar.show_library(&library.root);
        *self.ivars().library_panel.borrow_mut() = Some(library);
        super::floating_panel::install_escape_monitor();
        self.refresh_library();
        self.refresh_sidebar_controls();
    }

    pub(super) fn is_library_open(&self) -> bool {
        self.ivars().library_panel.borrow().is_some()
    }

    /// Whether Esc should take the sidebar back to the tabs: the library
    /// is open and no text is being edited (Esc in the search field
    /// clears the search first, and Esc in the address field ends that).
    pub(super) fn escape_closes_library(&self) -> bool {
        if !self.is_library_open() {
            return false;
        }
        let editing_text = self
            .ivars()
            .window
            .get()
            .and_then(|window| window.firstResponder())
            .is_some_and(|responder| responder.downcast_ref::<NSTextView>().is_some());
        !editing_text
    }

    /// A segment of the picker was clicked; `position` is its place.
    pub(super) fn library_section_changed(&self, position: usize) {
        if let Some(open) = self.ivars().library_panel.borrow().as_ref() {
            let section = Section::at(position);
            open.section.set(section);
            open.picker.choose(section.position());
            open.search_surface.setHidden(!section.is_searchable());
            settings::set_last_library_section(section.position());
        }
        self.refresh_library();
    }

    /// Esc in the library's search field: clears the search, or leaves
    /// the library when there is nothing to clear. `None` when `control`
    /// is not that field.
    pub(super) fn handle_library_field_command(
        &self,
        control: &NSControl,
        command: Sel,
    ) -> Option<bool> {
        let is_search = self
            .ivars()
            .library_panel
            .borrow()
            .as_ref()
            .is_some_and(|open| ptr::eq(&**open.search as &NSControl, control));
        if !is_search {
            return None;
        }
        if command != sel!(cancelOperation:) {
            return Some(false);
        }
        if control.stringValue().length() > 0 {
            return Some(false);
        }
        self.toggle_library();
        Some(true)
    }

    /// Whether the library is open on its Downloads section.
    pub(super) fn library_shows_downloads(&self) -> bool {
        self.ivars()
            .library_panel
            .borrow()
            .as_ref()
            .is_some_and(|open| open.section.get() == Section::Downloads)
    }

    /// Redraws the list of the chosen section (also when downloads change).
    pub(super) fn refresh_library(&self) {
        let library = self.ivars().library_panel.borrow();
        let Some(open) = library.as_ref() else {
            return;
        };
        let mtm = self.mtm();
        for old in open.list.arrangedSubviews().iter() {
            open.list.removeArrangedSubview(&old);
            old.removeFromSuperview();
        }
        let rows = match open.section.get() {
            Section::Downloads => download_rows(self.download_list(), self, mtm),
            Section::History => self.history_rows(&open.search.stringValue().to_string()),
            Section::Bookmarks => self.bookmark_rows(),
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

    /// The history section: recent visits, or those matching `query`,
    /// under day headings (Today, Yesterday, then dates; decision 50).
    fn history_rows(&self, query: &str) -> Vec<Retained<NSView>> {
        let mtm = self.mtm();
        let entries = library::with_library(|library| {
            if query.trim().is_empty() {
                library.recent_visits(HISTORY_LIMIT)
            } else {
                library.search_visits(query.trim(), HISTORY_LIMIT)
            }
        })
        .unwrap_or_default();
        if entries.is_empty() {
            return vec![tab_views::list_note(text(Text::LibraryNoHistory), mtm)];
        }
        let visit_times: Vec<i64> = entries.iter().map(|entry| entry.visited_at).collect();
        let offset = objc2_foundation::NSTimeZone::localTimeZone().secondsFromGMT() as i64;
        library_list::history_lines(&visit_times, library::now(), offset)
            .into_iter()
            .map(|line| match line {
                HistoryLine::Day {
                    days_ago,
                    visited_at,
                } => tab_views::list_heading(&day_title(days_ago, visited_at), 0.0, mtm),
                HistoryLine::Visit(position) => {
                    let entry = &entries[position];
                    self.page_row(
                        library_list::row_title(&entry.title, &entry.url),
                        &entry.url,
                        0.0,
                    )
                }
            })
            .collect()
    }

    /// The bookmarks section: the bookmark tree, a folder as a label and
    /// what is in it moved in under it.
    fn bookmark_rows(&self) -> Vec<Retained<NSView>> {
        let tree = library::with_library(library::Library::bookmark_tree).unwrap_or_default();
        let mut rows = Vec::new();
        self.add_bookmark_rows(&tree, 0, &mut rows);
        if rows.is_empty() {
            rows.push(tab_views::list_note(
                text(Text::LibraryNoBookmarks),
                self.mtm(),
            ));
        }
        rows
    }

    fn add_bookmark_rows(
        &self,
        nodes: &[BookmarkNode],
        depth: usize,
        rows: &mut Vec<Retained<NSView>>,
    ) {
        let indent = depth as f64 * sidebar_metrics::INDENT;
        for node in nodes {
            match (&node.kind, &node.url) {
                (NodeKind::Folder, _) => {
                    rows.push(tab_views::list_heading(&node.title, indent, self.mtm()));
                    self.add_bookmark_rows(&node.children, depth + 1, rows);
                }
                (_, Some(address)) => rows.push(self.page_row(&node.title, address, indent)),
                _ => {}
            }
        }
    }

    /// A row that opens `address` in a new tab; the address rides in the
    /// button's identifier. The row leads with the site's icon when the
    /// window has one for it (looking it up never stores one).
    fn page_row(&self, title: &str, address: &str, indent: f64) -> Retained<NSView> {
        let icon = tab_views::list_site_icon(self.icon_for_address(address).as_ref());
        let (row, button) = tab_views::list_row(
            title,
            &icon,
            None,
            indent,
            sel!(openLibraryPage:),
            self,
            self.mtm(),
        );
        button.setIdentifier(Some(&NSString::from_str(address)));
        button.setToolTip(Some(&NSString::from_str(address)));
        row
    }
}

/// The library's views: the picker in the address field's place, the
/// search field of the history section, and the scrolling list.
fn build_library(target: &AnyObject, accent: &NSColor, mtm: MainThreadMarker) -> LibraryPanel {
    // Reopens on the section last shown (decision 50).
    let section = Section::at(settings::last_library_section());
    let titles = Section::ALL.map(|section| text(section_title(section)));
    let picker = CapsuleSegments::new(
        &titles,
        section.position(),
        sel!(librarySectionChanged:),
        target,
        mtm,
    );

    // The round's search field (`design::fields`) in a capsule well, as
    // high as the picker above it, outlined in the window's accent while
    // it is typed in.
    let search = fields::search_field(accent, mtm);
    search.setPlaceholderString(Some(&NSString::from_str(text(Text::LibrarySearchHistory))));
    unsafe {
        search.setTarget(Some(target));
        search.setAction(Some(sel!(librarySearchChanged:)));
    }
    let search_surface = fields::surface(&search, control_size::field(), mtm);
    transient::restyle_field(&search_surface, control_size::field());
    search_surface.setHidden(!section.is_searchable());

    let list = NSStackView::new(mtm);
    list.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    list.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
    list.setSpacing(ROW_GAP);
    list.setTranslatesAutoresizingMaskIntoConstraints(false);
    let document = FlippedView::new(mtm);
    document.setTranslatesAutoresizingMaskIntoConstraints(false);
    document.addSubview(&list);
    let scroll = NSScrollView::new(mtm);
    scroll.setDrawsBackground(false);
    scroll.setHasVerticalScroller(true);
    scroll.setAutohidesScrollers(true);
    scroll.setHorizontalScrollElasticity(objc2_app_kit::NSScrollElasticity::None);
    scroll.setDocumentView(Some(&document));

    // The picker and the search field stay; only the list scrolls. A
    // hidden search field gives its room to the list.
    let column = NSStackView::new(mtm);
    column.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    column.setAlignment(objc2_app_kit::NSLayoutAttribute::CenterX);
    column.setSpacing(SECTION_GAP);
    column.setEdgeInsets(objc2_foundation::NSEdgeInsets {
        top: transient::ROW_MARGIN,
        left: 0.0,
        bottom: transient::ROW_MARGIN,
        right: 0.0,
    });
    column.setTranslatesAutoresizingMaskIntoConstraints(false);
    let padding = transient::ROW_MARGIN;
    let clip = scroll.contentView();
    let parts: [(&NSView, f64); 3] = [
        (picker.view(), 2.0 * padding),
        (&search_surface, 2.0 * padding),
        (&scroll, 0.0),
    ];
    let mut constraints = Vec::new();
    for (part, inset) in parts {
        column.addArrangedSubview(part);
        constraints.push(
            part.widthAnchor()
                .constraintEqualToAnchor_constant(&column.widthAnchor(), -inset),
        );
    }
    // The surface stands a little in from the sidebar's edges, so it reads
    // as a card over the sidebar rather than a new sidebar.
    let card = TransientSurface::new(transient::SURFACE_RADIUS, false, mtm);
    card.addSubview(&column);
    constraints.extend(super::page_card::fill(&column, &card));
    let root = NSView::new(mtm);
    root.addSubview(&card);
    let side = sidebar_metrics::side_padding().min(space::TIGHT);
    constraints.extend([
        card.topAnchor().constraintEqualToAnchor(&root.topAnchor()),
        card.bottomAnchor()
            .constraintEqualToAnchor(&root.bottomAnchor()),
        card.leadingAnchor()
            .constraintEqualToAnchor_constant(&root.leadingAnchor(), side),
        card.trailingAnchor()
            .constraintEqualToAnchor_constant(&root.trailingAnchor(), -side),
    ]);
    constraints.extend([
        document
            .topAnchor()
            .constraintEqualToAnchor(&clip.topAnchor()),
        document
            .leadingAnchor()
            .constraintEqualToAnchor(&clip.leadingAnchor()),
        document
            .widthAnchor()
            .constraintEqualToAnchor(&clip.widthAnchor()),
        list.topAnchor()
            .constraintEqualToAnchor(&document.topAnchor()),
        list.bottomAnchor()
            .constraintEqualToAnchor(&document.bottomAnchor()),
        // The rows start where the tab rows do.
        list.leadingAnchor()
            .constraintEqualToAnchor_constant(&document.leadingAnchor(), padding),
        list.trailingAnchor()
            .constraintEqualToAnchor_constant(&document.trailingAnchor(), -padding),
    ]);
    for constraint in constraints {
        constraint.setActive(true);
    }
    LibraryPanel {
        root,
        section: Cell::new(section),
        picker,
        search,
        search_surface,
        list,
    }
}

fn section_title(section: Section) -> Text {
    match section {
        Section::Downloads => Text::LibraryDownloads,
        Section::History => Text::LibraryHistory,
        Section::Bookmarks => Text::LibraryBookmarks,
    }
}

/// The downloads section: this session's downloads, newest first, and
/// the Downloads folder as a quiet last row.
fn download_rows(
    list: downloads::DownloadList,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Vec<Retained<NSView>> {
    let summaries = downloads::summaries(list, mtm);
    let mut rows: Vec<Retained<NSView>> = if summaries.is_empty() {
        vec![tab_views::list_note(text(Text::LibraryNoDownloads), mtm)]
    } else {
        summaries
            .iter()
            .rev()
            .map(|download| download_row(download, target, mtm))
            .collect()
    };
    let (folder, _) = tab_views::list_row(
        text(Text::DownloadsShowFolder),
        &tab_views::list_symbol("folder"),
        None,
        0.0,
        sel!(showDownloadsFolder:),
        target,
        mtm,
    );
    rows.push(folder);
    rows
}

/// One download: its name, how it stands at the far end with the
/// buttons its stage allows (pause, resume, stop), and its file in
/// Finder on a click once it is finished.
fn download_row(
    download: &DownloadSummary,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let finished = download.state == DownloadState::Finished;
    let status = super::downloads_panel::short_status_text(download);
    let name = if download.file_name.is_empty() {
        text(Text::DownloadPreparing)
    } else {
        &download.file_name
    };
    let preview = download
        .path
        .as_deref()
        .filter(|path| finished && downloads::is_previewable_image(path))
        .and_then(|path| {
            NSImage::initWithContentsOfFile(
                NSImage::alloc(),
                &NSString::from_str(&path.to_string_lossy()),
            )
        });
    let image = match &preview {
        Some(picture) => tab_views::list_picture(picture),
        None => tab_views::list_symbol("doc"),
    };
    let controls = super::downloads_panel::row_controls(download, target, mtm);
    let (row, button) = tab_views::list_row_with_controls(
        name,
        &image,
        status.as_deref(),
        controls.as_deref(),
        0.0,
        sel!(revealLibraryDownload:),
        target,
        mtm,
    );
    button.setTag(download.index as isize);
    button.setEnabled(finished);
    if finished {
        button.setToolTip(Some(&NSString::from_str(text(Text::LibraryFinished))));
    }
    if let Some(explanation) = super::downloads_panel::note_explanation(download.note) {
        row.setToolTip(Some(&NSString::from_str(explanation)));
    }
    row
}

/// What a day's heading in the history list says.
fn day_title(days_ago: i64, visited_at: i64) -> String {
    match days_ago {
        0 => text(Text::HistoryPageToday).to_string(),
        1 => text(Text::HistoryPageYesterday).to_string(),
        _ => {
            let formatter = objc2_foundation::NSDateFormatter::new();
            formatter.setLocale(Some(
                &objc2_foundation::NSLocale::localeWithLocaleIdentifier(&NSString::from_str(
                    crate::localization::active_language().code(),
                )),
            ));
            formatter.setLocalizedDateFormatFromTemplate(&NSString::from_str("EEEEdMMMM"));
            let date = objc2_foundation::NSDate::dateWithTimeIntervalSince1970(visited_at as f64);
            formatter.stringFromDate(&date).to_string()
        }
    }
}
