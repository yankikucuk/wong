# 0043: wong's own dialogs

Date: 2026-11-18
Status: built (redesign round R3a, project decisions 64 and 65/4A).
Supersedes the "dialogs are the system's alerts" part of ADR 0034 and the
Escape workaround of commit 1dde6d8.

## Context

Decision 65/4A: wong's own dialog window (a card surface, filled buttons,
keycap hints) replaces `NSAlert` everywhere. LookAway's custom-break
dialog was the model: a centred card, an icon tile, a bold title, a
secondary question and two buttons that each name their key inside them
("Start break ↩", "Cancel Esc").

`NSAlert` had three problems for wong:

1. Its window, title and buttons are drawn by AppKit in the system's look
   and accent, next to Settings and pages already in the LookAway-derived
   tokens (ADR 0040).
2. AppKit gives Escape only to a button titled exactly "Cancel". In
   Turkish ("Vazgeç") Escape did nothing until every alert called
   `add_cancel_button` or `add_dismiss_button` to set the key by hand.
3. Its default button takes the user's accent colour, which ADR 0040
   keeps out of wong's own surfaces.

There were 32 alert call sites: workspaces, containers, the proxy,
search engines, search shortcuts, folders and live folders, the library,
downloads, extensions, site data, permission prompts, page dialogs
(`alert`, `confirm`, `prompt`, logins, the insecure-page note), the
restart offer, import and export confirmations.

## Decision

### The component (`ui/design/dialog_window.rs`)

`Dialog` is a builder shaped like the alerts it replaces, so a call site
changes line for line:

```rust
let answer = Dialog::new(title)
    .icon(DialogIcon::Danger("trash.fill"))
    .message(note)
    .accessory(&form)        // optional
    .focus(&name_field)      // optional; else the first editable field
    .destructive(delete)     // or .confirm(title): the default, Return
    .cancel()                // or .dismiss(title): Escape
    .run_modal(mtm);         // or .begin_sheet(window, |answer| …, mtm)
if answer.is_confirmed() { … }
```

- Buttons are added in `NSAlert` order (the first is the default) and
  laid out the Mac way: the default ends the row on the right. A dialog
  without buttons gets "OK", as an alert does.
- `run_modal` runs app-modal and centred, as `runModal` did;
  `begin_sheet` is a sheet on the given window, as
  `beginSheetModalForWindow:completionHandler:` was. Every call site kept
  its mode: page dialogs, permission prompts, the login, the insecure
  page note and Add Bookmark are sheets; the rest are app-modal.
- The answer is `Answer::Confirmed` or `Answer::Cancelled`, what
  `== NSAlertFirstButtonReturn` meant. An aborted modal session or a sheet
  ended by its window never reads as a confirmation (button responses
  start at 2000, clear of AppKit's own).

### Look

- A borderless window whose content is one card: `palette::CARD`, a
  one-point `SIDEBAR_RIM` rim, radius 18 (LookAway's dialog card), the
  system's window shadow following the card's shape. Padding 24.
- An optional 40-point icon tile: the ramp's coral-to-pink gradient for
  what the dialog is about, amber for a warning, red for a removal, or a
  picture of its own (an extension's icon). Page dialogs always show a
  globe, never wong's mark, so a page cannot pass its words off as wong's.
- Title 15 pt bold in the primary colour, message 13 pt in the secondary
  colour, both centred and wrapped; the card is at least 260 points wide
  and as wide as its accessory or its buttons need.
- Buttons 32 points high (taller than Settings' 24, so the keycap fits),
  radius 8, equal widths across the card: the default in the accent with
  white semibold words, a removal in the danger red, the other on the
  control fill. Each shows its key as a keycap at its far end: "↩" on
  the default, "esc" on the cancel button; on a coloured button the
  keycap is white.
- What goes into a dialog (`ui/design/dialog.rs`) moves to the redesign
  too: fields are wells in the recorder colour with a one-point rim and
  the accent outline while edited; choices are the redesign's capsule
  switch; the icon grid's chosen icon stands on the control fill.

### Keys

- The window overrides `sendEvent:` and reads Return, the keypad's Enter
  and Escape by key code before any control sees them. Key codes name
  physical keys, so both work on every layout and in every language; the
  `add_cancel_button` workaround is gone. ⌘. cancels too, matched by the
  character it types, since "." sits on another key on a Turkish Q
  layout.
- With a single button (an "OK" that only acknowledges), both keys press
  it.
- While an input method composes text (marked text in the focused
  field), Return and Escape belong to the input method.
- The key mapping (`dialog_key`, `button_for_key`, `keycap_for`,
  `answer_for_response`) is pure and unit tested.

### Focus and VoiceOver

- The key view loop is recalculated, so Tab moves through the fields,
  the icon grid and, with Full Keyboard Access, the pop-ups and buttons.
- The first responder is the view the call site names, or the first
  editable field of the accessory.
- The window is a dialog to VoiceOver (window role, dialog subrole,
  modal, labelled with the title). Each button is spoken by its title;
  the keycaps and icon tiles are decoration and skipped.

### The welcome tour

The welcome window (ADR 0028) moves to the same tokens: the window ground
`palette::WINDOW`, a 52-point ramp tile leading each page (orchid, coral,
gold across the three), the tab layout as the choice tiles of Settings >
Tabs, the bookmarks and default-browser commands as rows of a grouped
card with filled buttons, and the tips as a card of rows with grey
circles. Next is the primary filled button (Return), Skip a secondary one
(Escape, by its own key equivalent). The Quiet Graphite option cards and
`controls::push_button`, which only the tour still used, are removed;
`option_cards` keeps only the miniature the choice tiles draw.

## Not chosen

- **Restyling `NSAlert`.** Its buttons and window are AppKit's; public
  API cannot recolour them or put a keycap inside a button.
- **Key equivalents on the buttons.** That is what AppKit's own Escape
  handling relies on and what failed in Turkish; reading the keys in the
  window is one rule for every dialog.
- **The primary button on the left,** as in LookAway's picture. macOS
  puts the default button at the right end, and wong follows the
  platform there.
- **The indigo glass** (decision 65/3A) for dialogs. Glass is for
  transient surfaces that float over content and dismiss themselves; a
  dialog asks and waits, and the decision names a card surface.
- **Borderless pop-ups in forms.** The forms' pop-ups stay the system's
  bordered ones: in a label-and-control form a value aligned to the
  right edge reads worse, and the system pop-up already follows light
  and dark.
