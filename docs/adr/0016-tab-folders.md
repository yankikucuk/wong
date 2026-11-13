# 0016: Tab folders

Date: 2026-11-13
Status: accepted (project decision 39)

Named, collapsible groups of tabs in the sidebar, as Zen has them. The owner
picked folders among Zen's features; the details are Friday's defaults,
reported to the owner.

- **Model apart from AppKit.** `tab_folders.rs` holds a window's folders
  (id, name, collapsed) and which tab is in which, keyed by the tab's page
  key, and is unit tested. A tab is in at most one folder. Pinned tabs are
  never in a folder: they have their own grid.
- **A folder's tabs sit together.** The sidebar draws a folder as one
  block, so its tabs must be next to each other in the tab list. Adding a
  tab to a folder moves it behind the folder's last tab; New Folder with N
  Tabs gathers the selected tabs where the first of them is; Remove from
  Folder moves the tab just below the folder. Before every refresh
  `Folders::tidy` puts a tab that ended up between two tabs of the same
  folder (a tab opened from inside a folder) into that folder, which keeps
  the rule without hooking every way a tab can be inserted.
- **Per window, across workspaces.** One model per window covers all of its
  workspaces: folder ids are unique, so switching workspaces needs no
  swapping. A tab moved to another workspace leaves its folder (Zen's
  folders belong to a workspace too). A folder goes away with its last tab;
  folders used by saved tabs of a workspace not opened yet are kept.
- **Drawing.** `folder_views.rs` builds a `FolderStack`: a header (folder
  symbol and name; click to open or close; right-click for Rename, Remove
  Folder and Close Tabs in Folder) and the folder's tabs, indented. A
  closed folder still shows its tab when that tab is on screen, as in Zen.
  Folders appear in the sidebar layout only; the top strip shows the same
  tabs without folders.
- **Dragging.** A folder block counts as all of its tabs when the tab list
  works out where a dragged tab lands, so the existing index math still
  sees one tab list. Tabs can be reordered inside a folder, and a tab
  outside lands before or after a folder, never inside: joining a folder
  goes through the tab's menu. Dragging a whole folder is not supported
  yet.
- **Saved.** Tabs carry their folder's id (`folder`) and the window lists
  its folders (`folders`: id, name, collapsed); both are left out when
  empty, so older session files load unchanged.
