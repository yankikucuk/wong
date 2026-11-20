# 0021: Essentials and pinned tab homes

Date: 2026-11-13
Status: accepted (project decision 42)

Zen's Essentials, picked by the owner from the second Zen survey: pinned
tabs shared by all workspaces. Pinned tab "reset" came with it.

- **Moving, not copying.** A web view can be in one place only, so an
  Essential belongs to whichever workspace is shown. `take_essentials`
  takes them out of the tab list being left; `bring_essentials` puts them
  first among the pinned tabs of the workspace shown next
  (`TabList::insert_pinned_front`, tested), keeping its selection. They
  are saved with the shown workspace's tabs (`essential` on saved tabs).
  Deleting a workspace does not close them: switching away from it took
  them along.
- **Marking.** Add to Essentials pins the tab and moves it to the front of
  the grid; Remove from Essentials leaves it pinned in the current
  workspace. Unpinning an Essential ends it. Moving one to a workspace
  makes it that workspace's alone. Essentials are outlined all round in
  the accent colour (no side stripes).
- **Containers.** A tab keeps its data store, so an Essential opened in a
  container workspace keeps that container's cookies in every workspace.
- **Pinned homes.** Pinning remembers the tab's address (`home` on saved
  tabs). When the tab shows another address, its menu offers Back to
  Pinned Page, which loads the home again. Zen also offers resetting on
  close; wong keeps ⌘W's existing rule for pinned tabs (show another tab).
- Private windows have one workspace and do not offer Essentials.

## Later changes (2026-11-20)

- Since ADR 0029 and ADR 0034 an Essential that is not selected has a
  hairline outline; only the selected tile is outlined in the accent
  colour (`tab_views/pill.rs`).
