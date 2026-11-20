# 0032: The airy interface round

Date: 2026-11-13
Status: accepted (project decision 50)

Eight research reports (concept designs on Dribbble and Behance, the most
praised shipping browsers, user opinions, the interface code of Zen,
Firefox and Chromium, Apple's macOS 27 guidance, browser shortcuts and
shortcut customisation, secondary surfaces) were summarised on a decision
page for the owner, who accepted every recommendation. The common thread:
an interface feels spacious through calm hierarchy (few, grouped controls,
generous rows, one even margin around the page), not through empty bands
of chrome; wong's sizes sat at the dense end of what other browsers use.

The round is built in phases, each recorded below as it lands.

## 1. Sizes

| Token | Before | Now | Reference |
|---|---|---|---|
| Sidebar tab row | 32 | 34 (+ 2 gap) | Zen 32 + 2 + 2, Firefox 32, Chromium 30 |
| Pinned row / tile | 24 / 40 | 32 / 44 | Zen tiles 46 |
| Folder header | 28 | 34 (= tab row) | Firefox and Zen use the tab height |
| Live folder header and entries | 24 | 28 | quieter than tabs, no longer cramped |
| Sidebar side padding | 8 | 12 | Firefox and Chromium 12 |
| Sidebar width | 260 (240–400) | 248 (180–420) | Firefox 240, Zen 163–500 |
| Top tab strip / tab | 36 / 28 | 44 / 32 | Firefox 44 / 32–36, Chromium 41 / 35 |
| Address field | system bezel, about 28 | 34 pt surface, radius 12 | Chromium 34 |
| Icon button | 28 | 32 | Firefox 32 (28 is its compact size) |
| Row radius | 8 | 10 (`radius::ROW`) | Zen 14 superellipse |
| Spacing scale | 2 4 8 12 16 24 32 | adds 6 (`space::TIGHT`) | Firefox, Chromium and Zen use 6 |

The address field no longer uses the system's rounded bezel, whose height
the system fixes: the frameless field sits on an `NSBox` surface
(`address_field::surface`) of `control_size::FIELD` with the shield at its
end. The box draws with dynamic system colours, and its border takes the
accent colour while the field is edited.

## 2. Corners and the sidebar on macOS 27

The page card's corners now come from AppKit: `design::corners::ConcentricView`
asks for corners concentric with its container (`NSViewCornerConfiguration`
with `NSViewCornerRadius.containerConcentric(minimum)`, macOS 27) and applies
the radius AppKit computes in `viewDidChangeEffectiveCornerRadii`. The
classes are looked up by name because the Rust bindings do not have them
yet; without them the card keeps its 8 pt minimum. Checked on screen: the
card's curve runs parallel to the window's at the 8 pt inset.

The sidebar already runs to the window edges on one sidebar material, as
macOS 27's sidebars do. It is not moved onto `NSSplitViewController`'s glass
sidebar: wong's own layout (`window_layout`) also provides the floating
compact sidebar, focus mode and the reveal edge, which the system split
view does not, and Apple's guidance is that a visual effect sidebar and the
system glass sidebar should not be mixed. Revisit if AppKit gains a
floating sidebar behaviour.

## 3. Density setting

Settings > Tabs > Density offers Airy (the default) and Compact, because
Safari and Firefox both had to bring compact layouts back after removing
them. Sizes that change are functions reading `design::density::pick`:

| Size | Airy | Compact |
|---|---|---|
| Sidebar tab row / folder header | 34 | 28 |
| Pinned row / tile | 32 / 44 | 26 / 36 |
| Sidebar side padding | 12 | 8 |
| Top strip / tab | 44 / 32 | 36 / 28 |
| Address field | 34 | 28 |
| Icon button | 32 | 28 |

The setting lives in `services::settings` (`compact_density`); the
application layer applies it to the interface (`app_delegate::apply_density`)
so services stay independent of the interface. Tab rows follow at once;
controls built with a window (the address field, icon buttons) follow in
windows opened afterwards, which the Settings note says.

## 4. Icon rail

Settings > Tabs > "Hiding the sidebar" chooses what ⇧⌘L does in the
sidebar layout: hide the sidebar completely (compact mode, the default) or
narrow it to an icon rail. The rail is 76 pt, not the 60 pt sketched on the
decision page: macOS's three window buttons need that width at the top.
It shows pinned and open tabs as icon tiles in one column (folders
flattened), each with its title as a tooltip, and New Tab's "+". The
address, navigation, bookmark, workspace and footer rows wait until the
sidebar is full again; ⌘L opens the floating address bar meanwhile. The
rail never hides or expands by itself (auto-hiding sidebars were the most
common complaint about Zen and Firefox). Its width is fixed: the sidebar's
resize handle stays hidden on the rail, also when the sidebar docks again
after focus mode or a change in Settings (`WindowLayout::apply`).

## 5. Address bar and suggestions

- `model::suggestion_list` (pure, tested) orders the list: first the row
  that says what Return does ("Search for “…”" or "Go to site"), then
  other open tabs ("Switch to Tab", at most 3), pages from bookmarks and
  history (a page already open appears once, as its tab), then menu
  commands (at most 3); 10 rows at most. `Suggestion` moved there from the
  library so the ordering stays free of storage code; the library
  re-exports it.
- The panel (`address_suggestions`) shows one-line 36 pt rows with a
  symbol per kind and the site, "Switch to Tab", search engine or shortcut
  at the end; small group headings; and a footer with the keys (↑↓ select,
  ↩ open, ⌘↩ in a new tab, esc close). The first row starts selected, so
  Return always does what that row says.
- ⌘↩ opens the selected page or search in a new tab.
- The floating address bar is 600 pt wide and 48 pt tall; the field's own
  surface turns transparent inside it (the palette's glass is the
  surface). The page behind it is dimmed; clicking the dimmed page closes
  the bar like Esc. Its width now covers the new tab page's own search
  field, which no longer shows through (an issue noted in decision 46).

## 6. New tab page

- The search field's centre sits at 38% of the page's height, and the
  floating address bar opens exactly there (`CENTRE_FROM_TOP`, a layout
  guide on the card; the style sheet uses the same 38%).
- One row of up to eight favourites (88 pt wide) and one row of up to five
  recent sites; no feed, logo or widgets.
- Customise (bottom right) shows a switch per section. The choice is saved
  in the settings through the page's own API (`op=sections`), so it
  survives restarts and updates; private windows have no Customise.
- The floating bar's glass is tinted with the window colour (as the find
  bar's is), so the page's own field never shows through it.

## 7. Secondary surfaces

- **Settings** reopens on the pane last shown (Apple's guidelines).
- **Library panel:** reopens on the section last shown; history is grouped
  under day headings (Today, Yesterday, then dates in the interface
  language; `model::history_days`, tested); Esc on an empty search closes
  the panel (with text, Esc clears it first).
- **Error pages:** the failed address in a monospaced line and two things
  to check for failures the user can act on (connection, VPN or proxy,
  trying again, other sites), above Try Again.
- **JSON viewer:** only the top level starts open; a filter field (⌘F)
  keeps matching lines with their blocks open; clicking a key copies its
  path (`nested.list[0].name`); broken JSON keeps its raw text with the
  parser's error above it.
- **Welcome tour:** three cards (welcome and tab layout; bringing
  bookmarks over and the default browser; three shortcuts: ⌘T/⌘L, ⌃Tab,
  ⌥-click), with Skip on every card but the last.

## 8. Default shortcuts

New commands with Safari- and Chrome-compatible defaults (the README's
table lists them all): Close Other Tabs ⌥⌘W; ⌥⌘→ / ⌥⌘← as hidden aliases
of next / previous tab; Move Tab Left / Right ⌃⇧⇞ / ⌃⇧⇟; Search Tabs ⇧⌘A
and Commands ⌘K, which open the address bar with `@` (open tabs only) or
`>` (commands only) typed, prefixes anyone can also type; Mute ⌃M; Use
Selection for Find ⌘E; Reload From Origin ⌥⌘R, the ⌥ alternate of Reload;
Start Page ⇧⌘H; ⌃1…⌃9 for workspaces (hidden); split view on ⌃⇧ as in Arc
(Split With Previous Tab ⌃⇧=, Next / Previous Pane ⌃⇧] / ⌃⇧[, Close Split
View ⌃⇧−). Settings > Tabs > ⌃Tab chooses recently used tabs (the list,
default) or tabs in order.

Picture in picture (Firefox's ⌥⇧⌘]) is left out: WebKit refuses it in
third-party macOS apps (see KNOWN-ISSUES).

## 9. Personal shortcuts

- **Extra shortcuts:** a command may have more than one (`Overrides::extra`);
  each extra becomes a hidden alias menu item after the command's item,
  rebuilt every time the set is applied, so AppKit still does all the key
  handling.
- **Presets:** wong (Safari's habits, the built-in set), Chrome (⇧⌘R
  reloads from origin, ⇧⌘J opens the library) and Arc (⌘S sidebar, ⌘D
  pins). Applying one replaces the user's changes after asking.
- **Settings > Shortcuts:** search by command, menu or keys; filters for
  changed and unassigned commands; Export… / Import… (a small JSON file of
  kind `wong-shortcuts`, unusable keys dropped on import); conflicts are
  shown in the pane instead of a modal alert, and pressing the same keys
  again moves them. Help > Keyboard Shortcuts opens the pane: the list is
  the cheat sheet, always current.
- **Turkish keyboards:** the dotless ı key shows as "ı", no longer as the
  same "I" as the i key. Keys are read without modifiers
  (`charactersByApplyingModifiers`), so ⇧ı is not taken for i.
- **Not done here:** a Vim-style single-key mode needs its own key layer
  that stays off while typing; it belongs with link hints (section 10).

## 10. Keyboard-only use

- **Link hints** (View > Click with the Keyboard, ⌃⌥F): `assets/link_hints.js`
  runs through `callAsyncJavaScript` in its own content world, so the page
  cannot see or call it. It labels visible links and controls with
  home-row letters (pairs past nine), draws the labels in a closed shadow
  root, and clicks what the typed label names; ⇧ on the last letter
  returns the link's address and wong opens it in a background tab. Esc,
  a click or scrolling ends it, and the promise always resolves, so no
  call is left waiting.
- **Areas** (F6 / ⇧F6): address field, sidebar (when shown) and page, as
  in Chrome and Firefox. The sidebar's rows are buttons that take the
  keyboard only with Full Keyboard Access, so the window keeps the
  keyboard and a key watcher handles ↑↓ (select), ⌥↑↓ (move), ⌫ (close),
  ↩ / Esc (back to the page) while an accent outline shows the sidebar
  has it; any click ends it.
- **Left out on purpose:** `?` for the shortcut list, because sites such as
  GitHub and Gmail use it for their own (Help > Keyboard Shortcuts opens
  the list instead); a Vim-style single-key mode, which the owner did not
  choose (option 9 on the decision page).

## Later changes (2026-11-20)

- Sizes changed since: the pinned tile is 40 points (34 in Compact,
  decision 55, `sidebar_metrics.rs`); suggestion rows are 38 points
  (`address_suggestions.rs`); the ⌘L palette's input row is 50 points
  and the palette is a transient surface, not glass (ADR 0034, ADR 0042,
  `address_palette.rs`); `control_size::FIELD` became the function
  `control_size::field()`, which follows the density; the new tab page
  shows six favourites (ADR 0041).
