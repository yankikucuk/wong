# 0012: Workspaces

Date: 2026-11-13
Status: accepted (project decision 37)

Workspaces group tabs by purpose (work, personal, a project), like Zen's.
The owner asked for them first of the three bigger features; the details
below are Friday's defaults, reported to the owner.

- **One list, shared.** Names and icons (one of twelve SF Symbols) are kept
  in the settings and shared by every window (`workspaces.rs`). There is
  always at least one; a fresh install has one named in the interface
  language.
- **Per window, one at a time.** A standard window shows one workspace in
  its tab list; the tabs of its other workspaces wait in the window
  (`browser_window/workspace_tabs.rs`). Keeping the shown tabs in the same
  `TabList` as before means no other part of the window controller had to
  learn about workspaces. Waiting tabs are either open web views (shown
  before, they keep their pages) or saved addresses from the last session,
  opened on the first switch so a launch does not load every workspace.
- **Switching.** Buttons at the bottom of the sidebar (right-click the
  shown one to edit or delete it), Window > Next / Previous Workspace
  (⌃⌘] ⌃⌘[) and New / Edit / Delete Workspace. The name shows above the
  tabs once there are two or more. New windows open in the front window's
  workspace. The tab menu moves a tab to another workspace.
- **Pinned tabs belong to their workspace.** Zen shares its "Essentials"
  across workspaces; per-workspace pins needed no new rules.
- **Deleting** asks first and closes the workspace's tabs in every window;
  windows showing it switch to the previous one.
- **Private windows have no workspaces.**
- **Sessions.** Each window records its workspace and the tabs of the
  others; both fields are left out when empty, so older files load as one
  workspace (`session.rs`, tested).

Not part of this: separate cookies per workspace (Zen's containers). WebKit
can give each workspace its own data store; that is a privacy feature of its
own and left for the owner to decide.

Known limit: web extensions only see the tabs of the shown workspace.
