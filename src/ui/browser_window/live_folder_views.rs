//! Live folders in the sidebar (project decision 39; model in
//! `live_folders`, fetching in `live_folder_fetch`).
//!
//! A workspace's live folders sit at the top of its tab list, above the
//! tabs. Each is a block like a tab folder: a header (click to open or
//! close; right-click for Refresh, Rename and Remove) and its entries.
//! Entries are links, not tabs: clicking one opens it in a new tab. The
//! blocks count for nothing in the tab list's drag math (they hold no
//! tabs), so dragging tabs is not affected.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, sel};
use objc2_app_kit::{
    NSAccessibility, NSButton, NSLineBreakMode, NSMenu, NSStackView, NSTextAlignment,
    NSUserInterfaceItemIdentification, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSString};

use super::folder_views::menu_item;
use super::sidebar_metrics::{
    ENTRY_SIZE, HEADING_SIZE, INDENT, LIVE_ENTRY_HEIGHT, LIVE_HEADER_HEIGHT, SECTION_GAP,
};
use super::{BrowserWindowController, BrowsingMode, OPEN_WINDOWS};
use crate::localization::{Text, text};
use crate::model::live_folders::{LiveFolder, Source};
use crate::services::live_folder_fetch::{self, FetchState};
use crate::services::settings;
use crate::ui::design::controls::{self, Weight};
use crate::ui::design::{colors, space, symbol_size, type_size};

impl BrowserWindowController {
    /// Redraws the shown workspace's live folders at the top of the
    /// sidebar's tab list `stack` (after the tabs were laid out) and starts
    /// fetches that are due.
    pub(super) fn refresh_live_folders(&self, stack: &NSStackView) {
        if self.ivars().mode == BrowsingMode::Private {
            return;
        }
        let workspace = self.workspace_id();
        let all = settings::live_folders();
        let folders: Vec<LiveFolder> = all.in_workspace(&workspace).cloned().collect();
        live_folder_fetch::refresh_due(&folders);
        for (position, folder) in folders.iter().enumerate() {
            let block = live_folder_block(folder, self, self.mtm());
            stack.insertArrangedSubview_atIndex(&block, position as isize);
            block
                .widthAnchor()
                .constraintEqualToAnchor(&stack.widthAnchor())
                .setActive(true);
        }
        // A hairline sets the live folders apart from the tabs below.
        if !folders.is_empty() {
            let line = objc2_app_kit::NSBox::new(self.mtm());
            line.setBoxType(objc2_app_kit::NSBoxType::Separator);
            line.setTranslatesAutoresizingMaskIntoConstraints(false);
            stack.insertArrangedSubview_atIndex(&line, folders.len() as isize);
            line.widthAnchor()
                .constraintEqualToAnchor_constant(&stack.widthAnchor(), -INDENT)
                .setActive(true);
            stack.setCustomSpacing_afterView(SECTION_GAP, &line);
            let last_folder = stack.arrangedSubviews().objectAtIndex(folders.len() - 1);
            stack.setCustomSpacing_afterView(SECTION_GAP, &last_folder);
        }
    }

    /// Window > New Live Folder…: adds one to the shown workspace.
    pub(super) fn new_live_folder(&self) {
        if self.ivars().mode == BrowsingMode::Private {
            return;
        }
        let Some((name, source)) =
            crate::ui::dialogs::folder_dialogs::ask_new_live_folder(self.mtm())
        else {
            return;
        };
        let mut folders = settings::live_folders();
        folders.add(LiveFolder {
            id: crate::ui::dialogs::container_ui::new_container_id(),
            name,
            workspace: self.workspace_id(),
            source,
            // New live folders start closed: a quiet section until opened.
            collapsed: true,
        });
        settings::set_live_folders(&folders);
        Self::live_folders_changed();
    }

    /// A live folder's header: opens or closes it.
    pub(super) fn toggle_live_folder(&self, id: &str) {
        let mut folders = settings::live_folders();
        folders.toggle_collapsed(id);
        settings::set_live_folders(&folders);
        Self::live_folders_changed();
    }

    /// A live folder's menu > Refresh: fetches its entries again now.
    pub(super) fn refresh_live_folder(&self, id: &str) {
        if let Some(folder) = settings::live_folders().get(id) {
            live_folder_fetch::fetch(folder);
            Self::live_folders_changed();
        }
    }

    /// A live folder's menu > Rename…: asks for the new name.
    pub(super) fn rename_live_folder(&self, id: &str) {
        let mut folders = settings::live_folders();
        let Some(current) = folders.get(id).map(|folder| folder.name.clone()) else {
            return;
        };
        if let Some(name) =
            crate::ui::dialogs::folder_dialogs::ask_folder_name(&current, self.mtm())
        {
            folders.rename(id, &name);
            settings::set_live_folders(&folders);
            Self::live_folders_changed();
        }
    }

    /// A live folder's menu > Remove ([`remove_live_folder`]).
    pub(super) fn remove_live_folder(&self, id: &str) {
        remove_live_folder(id);
    }

    /// An entry was clicked: it opens in a new tab.
    pub(super) fn open_live_folder_entry(&self, id: &str, index: usize) {
        let Some(FetchState::Ready(items)) = live_folder_fetch::state(id) else {
            return;
        };
        if let Some(item) = items.get(index) {
            self.open_new_tab(Some(&item.address));
            self.show_selected_tab();
            self.schedule_refresh();
        }
    }

    /// Live folders or their entries changed: every window redraws.
    pub fn live_folders_changed() {
        let windows = OPEN_WINDOWS.with_borrow(|windows| windows.clone());
        for controller in windows {
            controller.schedule_refresh();
        }
    }
}

/// Removes live folder `id` and its entries (also from Settings).
pub fn remove_live_folder(id: &str) {
    let mut folders = settings::live_folders();
    folders.remove(id);
    settings::set_live_folders(&folders);
    live_folder_fetch::forget(id);
    BrowserWindowController::live_folders_changed();
}

/// A live folder's block: header, then entries or a short status line.
fn live_folder_block(
    folder: &LiveFolder,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let block = NSStackView::new(mtm);
    block.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    block.setSpacing(space::HAIRLINE);
    block.setAlignment(objc2_app_kit::NSLayoutAttribute::Trailing);
    block.setTranslatesAutoresizingMaskIntoConstraints(false);
    let header = header(folder, target, mtm);
    block.addArrangedSubview(&header);
    header
        .widthAnchor()
        .constraintEqualToAnchor(&block.widthAnchor())
        .setActive(true);
    if folder.collapsed {
        return Retained::into_super(block);
    }
    let rows: Vec<Retained<NSView>> = match live_folder_fetch::state(&folder.id) {
        Some(FetchState::Ready(items)) if !items.is_empty() => items
            .iter()
            .enumerate()
            .map(|(index, item)| entry(&folder.id, index, &item.title, &folder.source, target, mtm))
            .collect(),
        Some(FetchState::Ready(_)) => vec![status(Text::LiveFolderEmpty, mtm)],
        Some(FetchState::Failed) => vec![status(Text::LiveFolderFailed, mtm)],
        Some(FetchState::Loading) | None => vec![status(Text::LiveFolderLoading, mtm)],
    };
    for row in rows {
        block.addArrangedSubview(&row);
        row.widthAnchor()
            .constraintEqualToAnchor_constant(&block.widthAnchor(), -INDENT)
            .setActive(true);
    }
    Retained::into_super(block)
}

/// The SF Symbol for a source.
fn symbol_for(source: &Source) -> &'static str {
    match source {
        Source::Feed { .. } => "dot.radiowaves.up.forward",
        Source::GitHubIssues { .. } => "smallcircle.filled.circle",
        Source::GitHubPullRequests { .. } => "arrow.triangle.pull",
    }
}

/// A live folder's header: its source's symbol and name; a click opens
/// or closes it, its menu refreshes, renames or removes it. The button's
/// identifier is the folder id.
fn header(folder: &LiveFolder, target: &AnyObject, mtm: MainThreadMarker) -> Retained<NSView> {
    let button = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(&format!(" {}", folder.name)),
            Some(target),
            Some(sel!(toggleLiveFolder:)),
            mtm,
        )
    };
    button.setBordered(false);
    button.setAlignment(NSTextAlignment::Left);
    // Small and in the secondary colour, like the sidebar's section
    // labels: live folders are a side section, not tabs.
    button.setFont(Some(&controls::font(HEADING_SIZE, Weight::Semibold)));
    button.setContentTintColor(Some(&colors::TEXT_SECONDARY.color()));
    button.setImage(Some(&controls::symbol_image(
        symbol_for(&folder.source),
        symbol_size::SMALL,
        Weight::Regular,
        None,
    )));
    button.setImagePosition(objc2_app_kit::NSCellImagePosition::ImageLeading);
    if let Some(cell) = button.cell() {
        cell.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    }
    button.setIdentifier(Some(&NSString::from_str(&folder.id)));
    let state = if folder.collapsed {
        Text::FolderCollapsed
    } else {
        Text::FolderExpanded
    };
    button.setAccessibilityLabel(Some(&NSString::from_str(&format!(
        "{}, {}, {}",
        folder.name,
        text(Text::LiveFolderLabel),
        text(state)
    ))));
    button.setToolTip(Some(&NSString::from_str(&folder.source.request_address())));
    let menu = NSMenu::new(mtm);
    for (title, action) in [
        (Text::LiveFolderRefresh, sel!(refreshLiveFolder:)),
        (Text::FolderRename, sel!(renameLiveFolder:)),
        (Text::LiveFolderRemove, sel!(removeLiveFolder:)),
    ] {
        menu.addItem(&menu_item(text(title), action, &folder.id, -1, target, mtm));
    }
    unsafe { button.setMenu(Some(&menu)) };
    button
        .heightAnchor()
        .constraintEqualToConstant(LIVE_HEADER_HEIGHT)
        .setActive(true);
    button.setTranslatesAutoresizingMaskIntoConstraints(false);
    Retained::into_super(Retained::into_super(button))
}

/// One entry: a link-like row; the tag is its index, the identifier the
/// folder id.
fn entry(
    folder_id: &str,
    index: usize,
    title: &str,
    source: &Source,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let button = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(&format!(" {title}")),
            Some(target),
            Some(sel!(openLiveFolderEntry:)),
            mtm,
        )
    };
    button.setBordered(false);
    button.setAlignment(NSTextAlignment::Left);
    button.setFont(Some(&controls::font(ENTRY_SIZE, Weight::Regular)));
    let symbol = match source {
        Source::Feed { .. } => "doc.text",
        _ => symbol_for(source),
    };
    button.setImage(Some(&controls::symbol_image(
        symbol,
        symbol_size::SMALL,
        Weight::Regular,
        None,
    )));
    button.setImagePosition(objc2_app_kit::NSCellImagePosition::ImageLeading);
    if let Some(cell) = button.cell() {
        cell.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    }
    button.setToolTip(Some(&NSString::from_str(title)));
    // VoiceOver reads the entry's title, not the symbol's description.
    button.setAccessibilityLabel(Some(&NSString::from_str(title)));
    button.setTag(index as isize);
    button.setIdentifier(Some(&NSString::from_str(folder_id)));
    button.setContentTintColor(Some(&colors::TEXT_SECONDARY.color()));
    button
        .heightAnchor()
        .constraintEqualToConstant(LIVE_ENTRY_HEIGHT)
        .setActive(true);
    button.setTranslatesAutoresizingMaskIntoConstraints(false);
    Retained::into_super(Retained::into_super(button))
}

/// A quiet line in place of entries: loading, failed or empty.
fn status(message: Text, mtm: MainThreadMarker) -> Retained<NSView> {
    let label = controls::secondary_label(text(message), type_size::CAPTION, mtm);
    label.setTranslatesAutoresizingMaskIntoConstraints(false);
    Retained::into_super(Retained::into_super(label))
}
