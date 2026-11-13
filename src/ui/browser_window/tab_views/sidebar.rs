//! The sidebar layout's tab list: pinned tiles, workspace heading,
//! bookmarks and the scrolling list of tabs.

use super::*;

/// Where the New Tab row's symbol starts, matching tab titles.
pub(super) const NEW_TAB_INSET: f64 = 8.0;

/// Space between the sidebar edges and its rows.
pub(super) fn sidebar_padding() -> f64 {
    crate::ui::browser_window::sidebar_metrics::side_padding()
}

/// Room for the close, minimise and zoom buttons at the top left, until
/// the window controller measures the real buttons (`align_navigation_row`).
pub(super) const WINDOW_BUTTONS_WIDTH: f64 = 78.0;

/// The window buttons' centre line below the top, until measured.
pub(super) const NAVIGATION_ROW_CENTRE: f64 = 16.0;

/// The sidebar layout's tab list: a scrolling vertical stack with a "New Tab"
/// button underneath.
pub struct TabSidebar {
    pub root: Retained<NSView>,
    /// Pinned tabs as tiles, above the list; hidden when none are pinned.
    pub pinned_grid: Retained<NSStackView>,
    pub stack: Retained<NSStackView>,
    pub new_tab_button: Retained<NSButton>,
    /// "Bookmarks" heading above the top-level bookmarks; hidden when there
    /// are none.
    pub bookmarks_heading: Retained<NSTextField>,
    pub bookmarks_stack: Retained<NSStackView>,
    /// Navigation, address and accessory rows (the single toolbar).
    pub controls: crate::ui::browser_window::sidebar_controls::SidebarControls,
    /// The shown workspace's name, above the tabs (decision 37).
    pub workspace_title: Retained<NSTextField>,
    /// One button per workspace and "+", above New Tab.
    pub workspace_switcher: Retained<NSStackView>,
    /// Holds the media card when a hidden tab plays sound (decision 39).
    pub media_slot: Retained<NSStackView>,
    /// The tab list's scroll view (up-down swipes are handed to it by
    /// `workspace_swipe`).
    pub scroll: Retained<NSScrollView>,
    /// Where the navigation row sits beside the window buttons.
    pub navigation_centre: Retained<objc2_app_kit::NSLayoutConstraint>,
    pub navigation_leading: Retained<objc2_app_kit::NSLayoutConstraint>,
    /// Whether the sidebar is the icon rail (`set_rail`).
    pub rail: std::cell::Cell<bool>,
}

impl TabSidebar {
    /// Shows the sidebar as the icon rail (decision 50) or in full: the
    /// rail keeps only the tab icons (and New Tab's "+"); the address,
    /// navigation, bookmarks, workspace and footer rows wait until the
    /// sidebar is full again. The address is reached with ⌘L, which opens
    /// the floating address bar.
    pub fn set_rail(&self, on: bool) {
        self.rail.set(on);
        for view in [
            &*self.controls.navigation_row as &NSView,
            &self.controls.address_row,
            &self.controls.accessory_row,
            &self.workspace_title,
            &self.workspace_switcher,
            &self.bookmarks_stack,
            &self.media_slot,
        ] {
            view.setHidden(on);
        }
        let title = if on { "" } else { text(Text::MenuNewTab) };
        self.new_tab_button.setTitle(&NSString::from_str(title));
        self.new_tab_button.setToolTip(
            on.then(|| NSString::from_str(text(Text::MenuNewTab)))
                .as_deref(),
        );
    }
}

pub fn make_tab_sidebar(target: &AnyObject, mtm: MainThreadMarker) -> TabSidebar {
    let root = NSView::new(mtm);
    root.setFrameSize(NSSize::new(240.0, 600.0));

    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setSpacing(crate::ui::browser_window::sidebar_metrics::ROW_GAP);
    stack.setTranslatesAutoresizingMaskIntoConstraints(false);

    let bookmarks_heading =
        NSTextField::labelWithString(&NSString::from_str(text(Text::MenuBookmarks)), mtm);
    bookmarks_heading.setFont(Some(&controls::font(
        crate::ui::browser_window::sidebar_metrics::HEADING_SIZE,
        Weight::Semibold,
    )));
    bookmarks_heading.setTextColor(Some(&NSColor::tertiaryLabelColor()));

    let bookmarks_stack = NSStackView::new(mtm);
    bookmarks_stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    bookmarks_stack.setAlignment(NSLayoutAttribute::Leading);
    bookmarks_stack.setSpacing(0.0);
    // Lines the heading and rows up with the tab titles.
    bookmarks_stack.setEdgeInsets(NSEdgeInsets {
        top: 0.0,
        left: sidebar_padding(),
        bottom: 0.0,
        right: 0.0,
    });
    bookmarks_stack.addArrangedSubview(&bookmarks_heading);
    bookmarks_stack.setCustomSpacing_afterView(4.0, &bookmarks_heading);

    let pinned_grid = NSStackView::new(mtm);
    pinned_grid.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    pinned_grid.setSpacing(space::SMALL);
    pinned_grid.setHidden(true);

    let workspace_title = NSTextField::labelWithString(&NSString::new(), mtm);
    workspace_title.setFont(Some(&controls::font(
        crate::ui::browser_window::sidebar_metrics::HEADING_SIZE,
        Weight::Semibold,
    )));
    workspace_title.setTextColor(Some(&NSColor::secondaryLabelColor()));
    workspace_title.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);

    // Workspace name, pinned tiles, tabs, then the bookmarks section.
    let content = NSStackView::new(mtm);
    content.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    content.setAlignment(NSLayoutAttribute::Leading);
    content.setSpacing(space::SMALL);
    content.setTranslatesAutoresizingMaskIntoConstraints(false);
    content.addArrangedSubview(&workspace_title);
    content.setCustomSpacing_afterView(8.0, &workspace_title);
    content.addArrangedSubview(&pinned_grid);
    content.addArrangedSubview(&stack);
    content.addArrangedSubview(&bookmarks_stack);
    content.setCustomSpacing_afterView(12.0, &pinned_grid);
    pinned_grid
        .widthAnchor()
        .constraintEqualToAnchor(&content.widthAnchor())
        .setActive(true);
    content.setCustomSpacing_afterView(18.0, &stack);
    stack
        .widthAnchor()
        .constraintEqualToAnchor(&content.widthAnchor())
        .setActive(true);
    bookmarks_stack
        .widthAnchor()
        .constraintEqualToAnchor(&content.widthAnchor())
        .setActive(true);

    let document = FlippedView::new(mtm);
    document.setTranslatesAutoresizingMaskIntoConstraints(false);
    document.addSubview(&content);

    let scroll = NSScrollView::new(mtm);
    scroll.setDrawsBackground(false);
    scroll.setHasVerticalScroller(true);
    scroll.setAutohidesScrollers(true);
    // Nothing scrolls sideways here; without the rubber band, sideways
    // swipes go on to the sidebar root (workspace switching).
    scroll.setHorizontalScrollElasticity(objc2_app_kit::NSScrollElasticity::None);
    scroll.setTranslatesAutoresizingMaskIntoConstraints(false);
    scroll.setDocumentView(Some(&document));

    let new_tab_button = unsafe {
        NSButton::buttonWithTitle_image_target_action(
            &NSString::from_str(text(Text::MenuNewTab)),
            &controls::symbol_image("plus", symbol_size::SMALL, Weight::Semibold, None),
            Some(target),
            Some(sel!(newTab:)),
            mtm,
        )
    };
    new_tab_button.setBordered(false);
    // Otherwise VoiceOver reads the symbol's built-in English name ("add").
    new_tab_button.setAccessibilityLabel(Some(&NSString::from_str(text(Text::MenuNewTab))));
    new_tab_button.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
    new_tab_button.setImagePosition(objc2_app_kit::NSCellImagePosition::ImageLeading);
    new_tab_button.setTranslatesAutoresizingMaskIntoConstraints(false);
    // New Tab is the last row of the tab list (decision 43), as in Zen and
    // Arc, which keeps the footer to one line.
    // Its symbol lines up with the tabs' titles (a tab row's inner inset).
    let new_tab_row = NSView::new(mtm);
    new_tab_row.addSubview(&new_tab_button);
    activate(
        &[
            new_tab_row.heightAnchor().constraintEqualToConstant(
                crate::ui::browser_window::sidebar_metrics::tab_row_height(),
            ),
            new_tab_button
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&new_tab_row.leadingAnchor(), NEW_TAB_INSET),
            new_tab_button
                .centerYAnchor()
                .constraintEqualToAnchor(&new_tab_row.centerYAnchor()),
        ],
    );
    content.insertArrangedSubview_atIndex(&new_tab_row, 3);
    content.setCustomSpacing_afterView(crate::ui::browser_window::sidebar_metrics::ROW_GAP, &stack);
    content.setCustomSpacing_afterView(18.0, &new_tab_row);

    let controls = crate::ui::browser_window::sidebar_controls::SidebarControls::new(target, mtm);
    let workspace_switcher = NSStackView::new(mtm);
    workspace_switcher.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    workspace_switcher.setSpacing(space::EXTRA_SMALL);
    workspace_switcher.setTranslatesAutoresizingMaskIntoConstraints(false);
    root.addSubview(&workspace_switcher);
    let media_slot = NSStackView::new(mtm);
    media_slot.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    media_slot.setTranslatesAutoresizingMaskIntoConstraints(false);
    root.addSubview(&media_slot);
    root.addSubview(&controls.navigation_row);
    root.addSubview(&controls.address_row);
    root.addSubview(&controls.accessory_row);
    root.addSubview(&scroll);

    // The window has no toolbar in this layout: the navigation row shares
    // the title bar with the window buttons, on their centre line and right
    // of them (decision 43; adjusted to the measured buttons).
    let navigation_centre = controls
        .navigation_row
        .centerYAnchor()
        .constraintEqualToAnchor_constant(&root.topAnchor(), NAVIGATION_ROW_CENTRE);
    let navigation_leading = controls
        .navigation_row
        .leadingAnchor()
        .constraintEqualToAnchor_constant(&root.leadingAnchor(), WINDOW_BUTTONS_WIDTH);
    let clip = scroll.contentView();
    activate(&[
        navigation_centre.clone(),
        navigation_leading.clone(),
        controls
            .navigation_row
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&root.trailingAnchor(), -sidebar_padding()),
        controls
            .address_row
            .topAnchor()
            .constraintEqualToAnchor_constant(&controls.navigation_row.bottomAnchor(), 8.0),
        controls
            .address_row
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&root.leadingAnchor(), sidebar_padding()),
        controls
            .address_row
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&root.trailingAnchor(), -sidebar_padding()),
        // One-line footer (decision 43): downloads and extensions on the
        // left, workspaces in the middle.
        controls
            .accessory_row
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&root.leadingAnchor(), sidebar_padding()),
        controls
            .accessory_row
            .centerYAnchor()
            .constraintEqualToAnchor(&workspace_switcher.centerYAnchor()),
        scroll
            .topAnchor()
            .constraintEqualToAnchor_constant(&controls.address_row.bottomAnchor(), space::SMALL),
        scroll
            .leadingAnchor()
            .constraintEqualToAnchor(&root.leadingAnchor()),
        scroll
            .trailingAnchor()
            .constraintEqualToAnchor(&root.trailingAnchor()),
        scroll
            .bottomAnchor()
            .constraintEqualToAnchor_constant(&media_slot.topAnchor(), -6.0),
        media_slot
            .bottomAnchor()
            .constraintEqualToAnchor_constant(&workspace_switcher.topAnchor(), -6.0),
        media_slot
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&root.leadingAnchor(), sidebar_padding()),
        media_slot
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&root.trailingAnchor(), -sidebar_padding()),
        workspace_switcher
            .bottomAnchor()
            .constraintEqualToAnchor_constant(&root.bottomAnchor(), -12.0),
        workspace_switcher
            .centerXAnchor()
            .constraintEqualToAnchor(&root.centerXAnchor()),
        // The document view is as wide as the visible area and as tall as
        // its tabs.
        document
            .topAnchor()
            .constraintEqualToAnchor(&clip.topAnchor()),
        document
            .leadingAnchor()
            .constraintEqualToAnchor(&clip.leadingAnchor()),
        document
            .widthAnchor()
            .constraintEqualToAnchor(&clip.widthAnchor()),
        content
            .topAnchor()
            .constraintEqualToAnchor(&document.topAnchor()),
        content
            .bottomAnchor()
            .constraintEqualToAnchor(&document.bottomAnchor()),
        content
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&document.leadingAnchor(), sidebar_padding()),
        content
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&document.trailingAnchor(), -10.0),
    ]);

    TabSidebar {
        root,
        pinned_grid,
        stack,
        new_tab_button,
        bookmarks_heading,
        bookmarks_stack,
        controls,
        workspace_title,
        workspace_switcher,
        media_slot,
        scroll,
        navigation_centre,
        navigation_leading,
        rail: std::cell::Cell::new(false),
    }
}

/// Refills the sidebar's workspace parts: the shown workspace's name above
/// the tabs, and at the bottom one button per workspace (the shown one
/// highlighted; right-click to edit or delete) plus "+". Private windows,
/// which have no workspaces, get neither.
pub fn rebuild_workspaces(
    sidebar: &TabSidebar,
    workspaces: &[crate::model::workspaces::Workspace],
    shown: Option<&str>,
    target: &AnyObject,
    mtm: MainThreadMarker,
) {
    let switcher = &sidebar.workspace_switcher;
    for old in switcher.arrangedSubviews().iter() {
        switcher.removeArrangedSubview(&old);
        old.removeFromSuperview();
    }
    let Some(shown) = shown else {
        sidebar.workspace_title.setHidden(true);
        return;
    };
    let shown_workspace = workspaces.iter().find(|workspace| workspace.id == shown);
    let title = shown_workspace
        .map(|workspace| workspace.name.as_str())
        .unwrap_or_default();
    // The workspace's container, if it has one (decision 38).
    let containers = crate::services::settings::containers();
    let container = shown_workspace.and_then(|workspace| containers.get(&workspace.container));
    sidebar
        .workspace_title
        .setAttributedStringValue(&workspace_heading(title, container));
    // One workspace without a container needs no heading.
    sidebar
        .workspace_title
        .setHidden(workspaces.len() < 2 && container.is_none());

    for workspace in workspaces {
        let is_shown = workspace.id == shown;
        let button = unsafe {
            NSButton::buttonWithImage_target_action(
                &controls::symbol_image(
                    &workspace.symbol,
                    symbol_size::SMALL,
                    Weight::Semibold,
                    None,
                ),
                Some(target),
                Some(sel!(switchWorkspaceFromButton:)),
                mtm,
            )
        };
        button.setBordered(is_shown);
        button.setBezelStyle(objc2_app_kit::NSBezelStyle::Glass);
        objc2_app_kit::NSUserInterfaceItemIdentification::setIdentifier(
            &*button,
            Some(&NSString::from_str(&workspace.id)),
        );
        button.setToolTip(Some(&NSString::from_str(&workspace.name)));
        button.setAccessibilityLabel(Some(&NSString::from_str(&workspace.name)));
        // A coloured workspace's icon is its colour (decision 39).
        let tint = match (workspace.color.is_empty(), is_shown) {
            (false, true) => crate::ui::dialogs::container_ui::color(&workspace.color),
            (false, false) => crate::ui::dialogs::container_ui::color(&workspace.color)
                .colorWithAlphaComponent(0.6),
            (true, true) => NSColor::labelColor(),
            (true, false) => NSColor::tertiaryLabelColor(),
        };
        button.setContentTintColor(Some(&tint));
        if is_shown {
            unsafe { button.setMenu(Some(&workspace_menu(target, mtm))) };
        }
        switcher.addArrangedSubview(&button);
    }
    let add = unsafe {
        NSButton::buttonWithImage_target_action(
            &controls::symbol_image("plus", symbol_size::SMALL, Weight::Semibold, None),
            Some(target),
            Some(sel!(newWorkspace:)),
            mtm,
        )
    };
    add.setBordered(false);
    add.setContentTintColor(Some(&NSColor::tertiaryLabelColor()));
    add.setToolTip(Some(&NSString::from_str(text(Text::MenuNewWorkspace))));
    add.setAccessibilityLabel(Some(&NSString::from_str(text(Text::MenuNewWorkspace))));
    switcher.addArrangedSubview(&add);
}

/// "Name" or "Name  ●  Container", the dot in the container's colour.
pub(super) fn workspace_heading(
    name: &str,
    container: Option<&crate::model::containers::Container>,
) -> Retained<objc2_foundation::NSAttributedString> {
    use objc2_foundation::{NSMutableAttributedString, NSRange};
    let prefix = format!("{name}  ");
    let text = match container {
        Some(container) => format!("{prefix}●  {}", container.name),
        None => name.to_string(),
    };
    let heading = NSMutableAttributedString::initWithString(
        NSMutableAttributedString::alloc(),
        &NSString::from_str(&text),
    );
    let whole = NSRange::new(0, text.encode_utf16().count());
    unsafe {
        heading.addAttribute_value_range(
            objc2_app_kit::NSFontAttributeName,
            &controls::font(
                crate::ui::browser_window::sidebar_metrics::HEADING_SIZE,
                Weight::Semibold,
            ),
            whole,
        );
        heading.addAttribute_value_range(
            objc2_app_kit::NSForegroundColorAttributeName,
            &NSColor::secondaryLabelColor(),
            whole,
        );
        if let Some(container) = container {
            heading.addAttribute_value_range(
                objc2_app_kit::NSForegroundColorAttributeName,
                &crate::ui::dialogs::container_ui::color(&container.color),
                NSRange::new(prefix.encode_utf16().count(), 1),
            );
        }
    }
    Retained::into_super(heading)
}

/// Right-click menu of the shown workspace's button: edit, delete.
pub(super) fn workspace_menu(
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<objc2_app_kit::NSMenu> {
    let menu = objc2_app_kit::NSMenu::new(mtm);
    for (title, action) in [
        (Text::MenuEditWorkspace, sel!(editWorkspace:)),
        (Text::MenuDeleteWorkspace, sel!(deleteWorkspace:)),
    ] {
        let item = unsafe {
            objc2_app_kit::NSMenuItem::initWithTitle_action_keyEquivalent(
                objc2_app_kit::NSMenuItem::alloc(mtm),
                &NSString::from_str(text(title)),
                Some(action),
                &NSString::new(),
            )
        };
        unsafe { item.setTarget(Some(target)) };
        menu.addItem(&item);
    }
    menu
}

/// Replaces the sidebar's bookmark rows with one per top-level bookmark or
/// folder. Each row is a button whose tag is the node id; clicks go to the
/// controller's `openSidebarBookmark:`.
pub fn rebuild_bookmarks(
    sidebar: &TabSidebar,
    nodes: &[BookmarkNode],
    target: &AnyObject,
    mtm: MainThreadMarker,
) {
    let stack = &sidebar.bookmarks_stack;
    // The first arranged view is the heading; the rest are rows.
    for old in stack.arrangedSubviews().iter().skip(1) {
        stack.removeArrangedSubview(&old);
        old.removeFromSuperview();
    }
    sidebar.bookmarks_heading.setHidden(nodes.is_empty());
    sidebar
        .bookmarks_heading
        .setStringValue(&NSString::from_str(text(Text::MenuBookmarks)));
    for node in nodes {
        let symbol = match node.kind {
            NodeKind::Folder => "folder",
            NodeKind::Bookmark => "star",
        };
        let button = unsafe {
            NSButton::buttonWithTitle_image_target_action(
                &NSString::from_str(&node.title),
                &controls::symbol_image(symbol, symbol_size::SMALL, Weight::Semibold, None),
                Some(target),
                Some(sel!(openSidebarBookmark:)),
                mtm,
            )
        };
        button.setBordered(false);
        button.setTag(node.id as isize);
        button.setImagePosition(objc2_app_kit::NSCellImagePosition::ImageLeading);
        button.setAlignment(NSTextAlignment::Left);
        button.setFont(Some(&controls::font(
            crate::ui::browser_window::sidebar_metrics::ENTRY_SIZE,
            Weight::Regular,
        )));
        button.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        if let Some(cell) = button.cell() {
            cell.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        }
        if let Some(url) = &node.url {
            button.setToolTip(Some(&NSString::from_str(url)));
        }
        button
            .heightAnchor()
            .constraintEqualToConstant(26.0)
            .setActive(true);
        stack.addArrangedSubview(&button);
        button
            .widthAnchor()
            .constraintEqualToAnchor_constant(&stack.widthAnchor(), -16.0)
            .setActive(true);
    }
}

/// Fills the sidebar's tab list: one row per tab, and a block with a
/// header for each run of tabs in the same folder (`folder_views`). A
/// closed folder shows only its tab that is on screen.
pub(super) fn rebuild_sidebar_list(
    stack: &NSStackView,
    tabs: &[TabSummary],
    first_index: usize,
    target: &AnyObject,
    mtm: MainThreadMarker,
) {
    let mut offset = 0;
    while offset < tabs.len() {
        let tab = &tabs[offset];
        let Some(folder) = tab.folder.clone() else {
            let pill = make_pill(
                tab,
                first_index + offset,
                PillStyle::SidebarList,
                target,
                mtm,
            );
            stack.addArrangedSubview(&pill);
            pill.widthAnchor()
                .constraintEqualToAnchor(&stack.widthAnchor())
                .setActive(true);
            offset += 1;
            continue;
        };
        let run = tabs[offset..]
            .iter()
            .take_while(|other| other.folder.as_ref().is_some_and(|f| f.id == folder.id))
            .count();
        let pills: Vec<Retained<NSView>> = (offset..offset + run)
            .filter(|position| !folder.collapsed || tabs[*position].is_selected)
            .map(|position| {
                make_pill(
                    &tabs[position],
                    first_index + position,
                    PillStyle::SidebarList,
                    target,
                    mtm,
                )
            })
            .collect();
        crate::ui::browser_window::folder_views::add_folder_block(
            stack,
            &folder,
            first_index + offset,
            run,
            pills,
            target,
            mtm,
        );
        offset += run;
    }
}

/// The icon rail's list: every tab as an icon tile, folders flattened
/// (there is no room for their headers).
pub fn rebuild_rail_list(
    stack: &NSStackView,
    tabs: &[TabSummary],
    first_index: usize,
    target: &AnyObject,
    mtm: MainThreadMarker,
) {
    for (offset, tab) in tabs.iter().enumerate() {
        let tile = make_pill(
            tab,
            first_index + offset,
            PillStyle::PinnedTile,
            target,
            mtm,
        );
        stack.addArrangedSubview(&tile);
        tile.widthAnchor()
            .constraintEqualToAnchor(&stack.widthAnchor())
            .setActive(true);
    }
}

/// Replaces the sidebar's pinned-tab grid with one tile per pinned tab,
/// `columns` to a row ([`PINNED_GRID_COLUMNS`], or 1 in the icon rail). `tabs` are the pinned tabs, which are
/// always the first tabs, so their indices start at 0. The grid hides when
/// there are none.
pub fn rebuild_pinned_grid(
    grid: &NSStackView,
    tabs: &[TabSummary],
    columns: usize,
    target: &AnyObject,
    mtm: MainThreadMarker,
) {
    for old in grid.arrangedSubviews().iter() {
        grid.removeArrangedSubview(&old);
        old.removeFromSuperview();
    }
    grid.setHidden(tabs.is_empty());
    let columns = columns.max(1);
    for (row_number, row_tabs) in tabs.chunks(columns).enumerate() {
        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setDistribution(NSStackViewDistribution::FillEqually);
        row.setSpacing(space::SMALL);
        for (column, tab) in row_tabs.iter().enumerate() {
            let index = row_number * columns + column;
            row.addArrangedSubview(&make_pill(tab, index, PillStyle::PinnedTile, target, mtm));
        }
        // Empty places keep the tiles of a short last row the same width.
        for _ in row_tabs.len()..columns {
            row.addArrangedSubview(&NSView::new(mtm));
        }
        grid.addArrangedSubview(&row);
        row.widthAnchor()
            .constraintEqualToAnchor(&grid.widthAnchor())
            .setActive(true);
    }
}
