# 0038: Icons for workspaces and containers

Date: 2026-11-18
Status: accepted (project decision 60 b)

The owner asked for more workspace icons (about sixty), for the icon
pop-up to become a clickable grid, and for containers ("profiles") to get
an icon from the same grid, drawn in the container's colour.

## The list

- **One list for both** (`model/icons.rs`, `SYMBOLS`): sixty SF Symbols,
  grouped in this order: people and home, work, study, creative, media,
  travel, shopping and money, nature, technology, the rest. Groups hold
  five to seven icons; the grid does not start a row per group, the order
  keeps related icons together.
- **Old names stay valid.** The twelve icons of the first list (ADR 0012)
  are all in it, `house` is still first and still the default; a test
  holds the twelve.
- **Unknown names fall back** when a list is read: a workspace gets
  `house`, a container gets no icon and shows its dot. An unknown name is
  never handed to AppKit.
- **Every name exists.** A unit test in `ui/design/icon_grid.rs` asks
  AppKit for each symbol (`imageWithSystemSymbolName`); the grid also
  leaves out any symbol a system cannot draw rather than show a blank
  cell.
- **Names in both languages** (`localization/icon_names.rs`): SF Symbols
  only carry English descriptions, and a symbol name such as
  `figure.and.child.holdinghands` is not something to read out. The names
  are a table keyed by symbol instead of sixty `Text` variants; a test
  checks the table follows `SYMBOLS` one to one.

## The grid

`ui/design/icon_grid.rs` (`IconGrid`), used through
`ui/dialogs/icon_choices.rs`:

- Ten icons to a row, 28 point cells (the height of a dialog field) with
  4 point gaps, symbols at the toolbar size (14).
- **Selected look** follows ADR 0034: the chosen icon stands on the
  selected-row fill with a hairline, its symbol in the primary text
  colour; the others are in the secondary colour. No system accent. While
  the grid has the keyboard, the outline is the accent at the focus
  width, as a field's is while edited.
- **Keyboard:** the grid is one stop in the key view loop, like a radio
  group. Tab reaches it, the arrow keys move the choice (left and right
  run on through the rows, up and down stay in the column and stop at the
  edges), Tab leaves; Return and Escape still reach the dialog's buttons.
  The icon buttons never take the keyboard themselves.
- **Mouse:** each icon is a borderless button; a click chooses it and
  gives the grid the keyboard.
- **Accessibility:** the grid is a radio group named "Icon"; each icon is
  a radio button with its localized name as label and tooltip, and its
  selected state.
- The grid handles its own clicks: a dialog built from a system alert has
  no object of its own to send them to. The dialog reads the choice back
  with `selected_symbol()` when it is confirmed.

## The dialogs

- **New / Edit Workspace:** Name, Container, Color, then Icon (the grid
  last, below the one-line fields). Every control is as wide as the grid
  (316 points), so the field and the pop-ups end where the grid ends.
- **Add / Edit Container** (Settings > Containers, **Edit…** is new):
  Name, Color, Icon. Editing keeps the container's store, proxy and
  workspaces. A new container starts with `person`.
- **Form** (`library_dialogs::form_with_widths`): the label column is as
  wide as its widest label when that is more than the minimum, so a
  longer translation is never cut and labels stay right-aligned in one
  column; a control taller than a field (the grid) has its label beside
  its first row. The other dialogs use the same form and are unchanged
  unless a label did not fit.
- **Escape in Turkish:** AppKit gives Escape only to a button titled
  exactly "Cancel"; in Turkish ("Vazgeç") Escape did nothing. The
  workspace and container dialogs now set Escape on their cancel button
  (`dialog::add_cancel_button`). Other dialogs still have the old
  behaviour (KNOWN-ISSUES).
- **Field outline in dialogs:** a dialog field kept its accent outline
  after Tab moved the keyboard to the grid, because the check that takes
  the outline away was queued in the default run loop mode only, which
  does not run while a modal dialog runs. It is queued in the common
  modes now (`design/fields.rs`).

## Containers

- `Container::symbol` (serde default, not written while empty), so
  settings from before load unchanged.
- The four defaults: Personal `person`, Work `briefcase`, Banking
  `building.columns`, Shopping `cart`. A stored default container without
  an icon gets its default icon when read; other containers without one
  keep the dot until edited.
- **The mark** (`container_ui::mark`): the icon in the container colour
  (palette colour, symbol size 11, medium weight), or the dot when there
  is no icon, centred on a 14 point square so names after it line up.
  Used in the workspace dialog's container pop-up, Settings > Containers,
  and the sidebar heading ("Main ◆ Work"), where it replaces the coloured
  "●" character as a text attachment centred on the capitals.
- **Settings rows:** mark, name (cut with an ellipsis, full name as
  tooltip), and the chips **Edit…**, **Proxy…**, **Delete** at the end of
  a fixed-width row, so names start on one line and chips end on one
  line. A proxy's summary moved to a line of its own under the name: in
  Turkish the wider chips cut it beside the name.

## Not chosen

- **Workspace icons elsewhere.** The workspace icon is not drawn outside
  its dialog today: since ADR 0034 the switcher shows marks, the heading
  shows the name, and the "Move to Workspace" menu shows names. Showing
  it (heading, switcher tooltips, menus) is a separate decision.
- **Live tint in the container dialog.** The grid's icons stay neutral;
  tinting them as the colour pop-up changes would tie the design
  component to container colours for little gain.
- **"No icon" for containers.** Every container added or edited gets an
  icon; the dot remains only for containers saved before icons.

## Later changes

- `dialog::add_cancel_button` is gone. Since ADR 0043 every dialog is
  wong's own dialog window, whose cancelling button carries Escape as
  its own key equivalent in every language, so no dialog keeps the old
  behaviour.
- The note that a dialog built from a system alert has no object of its
  own no longer applies: since ADR 0043 every dialog is wong's own window
  (`design::dialog_window`).
