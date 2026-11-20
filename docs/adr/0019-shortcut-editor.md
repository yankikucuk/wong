# 0019: Shortcut editor

Date: 2026-11-13
Status: accepted (project decision 39)

Changing keyboard shortcuts, as Zen's settings allow. The owner picked it
among Zen's features; the details are Friday's defaults, reported to the
owner.

- **Shortcuts are menu key equivalents.** Every keyboard command in wong is
  a menu item, so changing a shortcut means changing the item's key
  equivalent; AppKit does the rest. A command is known by its action (and
  tag, for commands that share one, such as Tab 1…8), not by its title,
  so changes survive switching the interface language.
- **Only changes are stored.** `shortcuts.rs` (pure, tested) keeps a map
  from command to a new shortcut or "none" in the settings. Setting a
  command back to its built-in shortcut removes the entry.
  `menu_shortcuts.rs` runs after `main_menu` builds the menu bar (also
  after a language change): it remembers each command's built-in shortcut
  and puts the user's on the item.
- **Not editable:** separators, submenus, hidden alternates (the "=" twin
  of Zoom In), the generated History and Bookmarks entries and AppKit's
  window list.
- **Rules.** A shortcut needs ⌘ or ⌃, or must be an F-key: a bare letter
  would take typing away from pages and fields. Esc stays free. Keys are
  recorded without Shift applied (⇧[ is "[" with Shift), as menus expect.
- **Recording.** Settings > Shortcuts lists the commands grouped by menu.
  Clicking a shortcut makes it wait for keys; an app-wide key monitor
  takes the next key press before the menu bar sees it, so ⌘W can be
  recorded without closing the window. Delete removes the shortcut, Esc
  cancels, a shortcut that is not allowed beeps. A shortcut another
  command has is moved only after the user confirms; that command is then
  left without one.
- **Shown keys follow the keyboard.** macOS adapts built-in key
  equivalents to the keyboard layout (⌘, reads ⌘Ö and ⌘+ reads ⌘: on a
  Turkish keyboard); the list shows what the menu shows. Items the user
  did not change are therefore never written back: the first version
  rewrote every item with the adapted key, which risked adapting it twice
  (fixed while building the command palette, ADR 0022). Recorded shortcuts
  are exact keys of the user's keyboard, so adaptation is turned off for
  those items, and turned back on when they are reset.

## Later changes (2026-11-20)

- The example "Tab 1…8" is out of date: ⌘1 to ⌘9 are hidden menu items
  now (`app/main_menu.rs`), and hidden items are not editable
  (`menu_shortcuts.rs`, `is_editable`). Commands that share an action
  are still told apart by their tag.
