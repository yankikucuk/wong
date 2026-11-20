# 0026: Sharing setups as files

Date: 2026-11-13
Status: accepted (project decision 42)

Zen Share, picked by the owner: a workspace, a folder, a split view or a
Boost can travel to another wong. Zen's share schema has the same four
kinds; wong writes its own small format.

- **Files, not a service.** Zen shares through its own service; wong keeps
  to its rule of no network requests of its own beyond what the user
  adds (decision 39), so sharing is a file the user saves and sends any
  way they like (`.wong`, JSON, `share_format.rs`, pure and tested).
- **Only what was chosen.** Addresses, the user's tab names, pinned marks,
  folder names, workspace name, icon, colour and theme, or a site's Boost
  and hidden elements. Never cookies, history, session state or
  Essentials (which belong to every workspace).
- **Checked on import.** Version (newer files are refused), only
  http/https addresses, at most 100 tabs (four for a split view), names on
  one line and capped, theme colours validated, Boost adjustments clamped
  and hidden-element selectors run through the same safety check as Zap.
  Files over 1 MB are not read.
- **Asked before applying.** File > Import… names what the file holds
  ("Import the workspace “Work” with 12 tabs?") and opens nothing until
  the user agrees. A workspace becomes a new workspace whose tabs wait as
  saved tabs (with new folder ids for their folder names) and is shown at
  once; a folder or split view opens its tabs in the shown workspace; a
  Boost replaces the site's Boost and hidden elements. Private windows
  import neither workspaces nor Boosts (they would be stored) and export
  nothing.
- Verified: an exported workspace imported back as a new workspace with
  its three tabs; a split view file with a `file://` entry imported as a
  two-tab split view.

## Later changes (2026-11-20)

- A Boost's own CSS is never shared (decision 46 audit): exports leave
  it out and imports drop it, because on someone else's site it could
  read form values or draw a fake overlay. Colours, sliders and hidden
  elements still travel (`model::share_format::shareable_style`).
