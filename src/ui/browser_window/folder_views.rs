//! The sidebar's tab folders (project decision 39), drawn by the tab list
//! (`tab_views::rebuild`): a folder is a [`FolderStack`] holding a header
//! row and its tabs, slightly indented.
//!
//! - Clicking the header opens or closes the folder; a closed folder still
//!   shows its tab when that tab is the one on screen, as in Zen.
//! - The header's menu renames the folder, removes it (its tabs stay) or
//!   closes its tabs. A tab's menu adds it to a folder or takes it out.
//! - Dragging works inside a folder (to reorder its tabs) and around it; a
//!   folder counts as all of its tabs when a drop position is worked out,
//!   so the index math in `tab_views` stays one tab list.
//!
//! Actions carry the folder id in the sender's identifier.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSButton, NSLineBreakMode, NSMenu, NSMenuItem, NSStackView, NSTextAlignment,
    NSUserInterfaceItemIdentification, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSString};

use crate::localization::{Text, text};

use super::sidebar_metrics::{INDENT, TITLE_SIZE, folder_header_height};
use crate::ui::design::controls::{self, Weight};
use crate::ui::design::{colors, space, symbol_size};

/// What the tab list needs to know about a tab's folder.
pub struct FolderSummary {
    pub id: String,
    pub name: String,
    pub collapsed: bool,
}

/// Which tabs a folder block in the list stands for.
pub struct FolderStackIvars {
    /// Tab index of the folder's first tab.
    pub first_index: usize,
    /// How many tabs the folder holds (shown or not).
    pub tab_count: usize,
}

define_class!(
    /// One folder in the sidebar's tab list: header and tabs.
    // SAFETY: NSStackView allows subclassing; no Drop impl.
    #[unsafe(super(NSStackView, NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongFolderStack"]
    #[ivars = FolderStackIvars]
    pub struct FolderStack;
);

impl FolderStack {
    /// An empty folder block for `tab_count` tabs from `first_index`.
    pub fn new(first_index: usize, tab_count: usize, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(FolderStackIvars {
            first_index,
            tab_count,
        });
        let stack: Retained<Self> = unsafe { msg_send![super(this), init] };
        stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        stack.setSpacing(space::HAIRLINE);
        stack.setAlignment(objc2_app_kit::NSLayoutAttribute::Trailing);
        stack.setEdgeInsets(NSEdgeInsets {
            top: 0.0,
            left: 0.0,
            bottom: 0.0,
            right: 0.0,
        });
        stack.setTranslatesAutoresizingMaskIntoConstraints(false);
        stack
    }
}

/// The header row: chevron, folder symbol and name. Clicking it opens or
/// closes the folder; right-click shows the folder's menu.
fn folder_header(
    folder: &FolderSummary,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let header = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(&format!(" {}", folder.name)),
            Some(target),
            Some(sel!(toggleFolderFromHeader:)),
            mtm,
        )
    };
    header.setBordered(false);
    header.setAlignment(NSTextAlignment::Left);
    // As large as tab titles, a little heavier: a folder holds tabs.
    header.setFont(Some(&controls::font(TITLE_SIZE, Weight::Semibold)));
    let symbol = if folder.collapsed {
        "folder"
    } else {
        "folder.fill"
    };
    // The name in the primary colour, the folder symbol quiet beside it:
    // symbols in the sidebar are secondary, site icons the only colour
    // (decision 55).
    header.setContentTintColor(Some(&colors::TEXT_PRIMARY.color()));
    header.setImage(Some(&controls::tinted_symbol_image(
        symbol,
        symbol_size::MEDIUM,
        Weight::Regular,
        &colors::TEXT_SECONDARY.color(),
    )));
    header.setImagePosition(objc2_app_kit::NSCellImagePosition::ImageLeading);
    if let Some(cell) = header.cell() {
        cell.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    }
    header.setIdentifier(Some(&NSString::from_str(&folder.id)));
    let state = if folder.collapsed {
        Text::FolderCollapsed
    } else {
        Text::FolderExpanded
    };
    header.setAccessibilityLabel(Some(&NSString::from_str(&format!(
        "{}, {}",
        folder.name,
        text(state)
    ))));
    unsafe { header.setMenu(Some(&folder_menu(&folder.id, target, mtm))) };
    header
        .heightAnchor()
        .constraintEqualToConstant(folder_header_height())
        .setActive(true);
    header.setTranslatesAutoresizingMaskIntoConstraints(false);
    Retained::into_super(Retained::into_super(header))
}

/// The header's menu.
fn folder_menu(id: &str, target: &AnyObject, mtm: MainThreadMarker) -> Retained<NSMenu> {
    let menu = NSMenu::new(mtm);
    for (title, action) in [
        (Text::FolderRename, sel!(renameFolderFromMenu:)),
        (Text::FolderRemove, sel!(removeFolderFromMenu:)),
        (Text::FolderCloseTabs, sel!(closeFolderTabsFromMenu:)),
        (Text::ShareExportFolder, sel!(exportFolderFromMenu:)),
    ] {
        menu.addItem(&menu_item(text(title), action, id, -1, target, mtm));
    }
    menu
}

/// The tab menu's "Add to Folder" submenu: New Folder… and the folders of
/// the shown workspace other than the tab's own.
pub fn add_to_folder_menu(
    choices: &[(String, String)],
    own_folder: Option<&str>,
    index: usize,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSMenu> {
    let menu = NSMenu::new(mtm);
    menu.addItem(&menu_item(
        text(Text::FolderNew),
        sel!(newFolderFromTab:),
        "",
        index as isize,
        target,
        mtm,
    ));
    let others: Vec<&(String, String)> = choices
        .iter()
        .filter(|(id, _)| Some(id.as_str()) != own_folder)
        .collect();
    if !others.is_empty() {
        menu.addItem(&NSMenuItem::separatorItem(mtm));
    }
    for (id, name) in others {
        menu.addItem(&menu_item(
            name,
            sel!(addTabToFolder:),
            id,
            index as isize,
            target,
            mtm,
        ));
    }
    menu
}

/// A menu item for `target` carrying a folder id (its identifier; none
/// when `folder_id` is empty) and a tab index (its tag).
pub fn menu_item(
    title: &str,
    action: objc2::runtime::Sel,
    folder_id: &str,
    tag: isize,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSMenuItem> {
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(title),
            Some(action),
            &NSString::new(),
        )
    };
    unsafe { item.setTarget(Some(target)) };
    item.setTag(tag);
    if !folder_id.is_empty() {
        item.setIdentifier(Some(&NSString::from_str(folder_id)));
    }
    item
}

/// How many tabs a view of the tab list stands for when a drop position
/// is worked out: a folder all of its tabs, a header none, a tab one.
pub fn tab_weight(view: &NSView) -> usize {
    if let Some(folder) = view.downcast_ref::<FolderStack>() {
        folder.ivars().tab_count
    } else if view.downcast_ref::<super::tab_views::TabRow>().is_some() {
        1
    } else {
        0
    }
}

/// The tab index a view of the tab list starts at, if it shows tabs.
pub fn first_tab_index(view: &NSView) -> Option<usize> {
    if let Some(folder) = view.downcast_ref::<FolderStack>() {
        Some(folder.ivars().first_index)
    } else {
        view.downcast_ref::<super::tab_views::TabRow>()
            .map(|row| row.ivars().tab_index)
    }
}

/// Lays a folder block into `list` (the sidebar's tab stack): its header,
/// then `pills` indented. Returns the block.
pub fn add_folder_block(
    list: &NSStackView,
    folder: &FolderSummary,
    first_index: usize,
    tab_count: usize,
    pills: Vec<Retained<NSView>>,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<FolderStack> {
    let block = FolderStack::new(first_index, tab_count, mtm);
    let header = folder_header(folder, target, mtm);
    block.addArrangedSubview(&header);
    header
        .widthAnchor()
        .constraintEqualToAnchor(&block.widthAnchor())
        .setActive(true);
    for pill in pills {
        block.addArrangedSubview(&pill);
        pill.widthAnchor()
            .constraintEqualToAnchor_constant(&block.widthAnchor(), -INDENT)
            .setActive(true);
    }
    list.addArrangedSubview(&block);
    block
        .widthAnchor()
        .constraintEqualToAnchor(&list.widthAnchor())
        .setActive(true);
    block
}
