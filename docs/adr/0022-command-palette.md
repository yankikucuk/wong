# 0022: Commands from the address field

Date: 2026-11-13
Status: accepted (project decision 42)

Zen's address bar actions, picked by the owner: menu commands can be run
by typing their name in the address field.

- **The menu is the command list.** Every keyboard-reachable command in
  wong is a menu item, and `menu_shortcuts` already lists them for the
  shortcut editor (title inside its menu, menu name, shortcut). The palette
  reuses that list, so a new menu item is a new command with no extra
  work, titles follow the interface language, and user-changed shortcuts
  show as they are.
- **Matching** (`command_palette.rs`, pure, tested): at least two
  characters; every typed word must start a word of the title; case and
  Turkish letters (ç ğ ı i ö ş ü) are folded, so "yeni klasor" finds "Yeni
  Klasör…"; input that looks like an address (a dot, slash or colon and no
  space) lists no commands. Titles that start with the input rank first.
  At most three commands are shown, above the page suggestions.
- **Only what would run.** Commands are validated like an open menu
  (`NSMenu::update`), so disabled ones (Close Split View with no split
  view) are not offered.
- **Running.** Choosing a command closes the suggestions and the floating
  address bar, puts the page's address back in the field and focuses the
  page, then performs the menu item (`performActionForItemAtIndex`), so it
  acts on the window exactly as the menu would. Nothing is selected by
  default: Enter on typed text still searches or opens it.
