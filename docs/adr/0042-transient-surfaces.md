# 0042: Transient surfaces (first built as glass panels)

Date: 2026-11-18
Status: accepted (project decisions 64, 65 and 66, step R2)

Decision 64 rebuilds wong's look in the spirit of the macOS app LookAway.
Decision 65 (3A) gave every transient surface of a browser window
LookAway's menu bar panel look, and (5) kept the ⌘L floating address bar
as a feature whose look follows the new design.

R2 first built that look as an **indigo glass** (a deep indigo gradient
over a blurring material, light-on-dark in both appearances, periwinkle
accents). The owner saw it on screen and rejected the blue surfaces
(**decision 66**), while calling the Settings window "very good". So the
transient surfaces keep LookAway's shapes and take the Settings
window's own colours (`palette`, ADR 0040). The file keeps its first
name; the component was renamed from `glass` to `transient`.

## The component: `ui/design/transient.rs`

| Piece | What it draws |
|---|---|
| `TransientSurface::new(radius, casts_shadow, mtm)` | a rounded fill in `palette::WINDOW` (#1F1F28 dark, white light) with the Settings sidebar's 1 pt rim (`SIDEBAR_RIM`) and a soft shadow (radius 28, drop 10, 24 %); `casts_shadow` off for a surface that is a borderless window's whole content |
| `card` | an inner card one step up, `palette::CARD` (#26262E / #F7F7F7), 14 pt round |
| `list_row` + `set_row_highlighted` | a row of a list; the highlighted one is the Settings sidebar's selection (`SELECTION` with `SELECTION_RIM`), never the accent |
| `capsule_button(title, keys, …)` | a capsule in `palette::CONTROL` (#36363E / #E4E4E4), 26 pt high, the word in 13 pt medium, an optional keycap after it ("Done esc") |
| `CapsuleSegments` | LookAway's "Now \| Stats": a card-step capsule track with a separator rim; the chosen segment a control-step capsule with its word in the primary colour, the others secondary |
| `keycap`, `key_hints` | `controls::keycap` (the Settings window's); a footer of keycaps with what each does |
| `label(…, Tone)`, `numeral` | text in the palette's primary or secondary colour; big numbers bold in SF Pro Rounded |
| `restyle_field` | a `design::fields` surface as a capsule well in the card step |

Radii: surface 24 (`radius::POPOVER`), card 14, row 12, rows 8 pt from
the surface's edge, content 16 pt from it (LookAway's measured values).
A check at compile time keeps the radii stepping down; tests keep the
surface, cards, controls, selection and separators free of a blue lean
and the card and control steps rising from the surface in dark mode.

Every colour is a palette token, so each piece follows light and dark
appearance with its window. The **accent** (`palette::ACCENT`, LookAway's
blue) appears only where Settings uses it: switches that are on, slider
fills and the focus outline of a field. Workspace colours stay in the
sidebar and the address field (decision 65/2A); the address field keeps
its workspace caret while it floats in the palette.

No material is laid under the fill: the surfaces are the same solid
steps as the Settings window's cards, which is what the owner liked.

## Where it is used

| Surface | File | Notes |
|---|---|---|
| ⌘L address palette | `address_palette.rs` | a transient surface with a quiet magnifier and an esc keycap; behaviour unchanged (⌘L, typing, the first row saying what Return does, search shortcuts, ⌘↩ new tab, Esc, switch to tab, commands) |
| Suggestions | `address_suggestions.rs` | in the palette and in the borderless panel under a field edited in place; group names in the secondary colour, the Settings selection on the chosen row, keycaps for row keys, footer ↑↓ select, ↩ open, ⌘↩ new tab, esc close |
| Site, Boost, theme, downloads, certificate panels | `design/panel.rs` and the panel files | one component for all: 16 pt padding, groups as inner cards with separators, capsule chips, the palette accent on switches and sliders; the downloads panel shows the newest running download's progress as a big rounded numeral |
| Find bar | `find_bar.rs` | a capsule surface: the field in a capsule well, the arrows, "Done esc" |
| Tab switcher (⌃Tab) and Search Tabs | `tab_switcher.rs`, the palette | list rows with the Settings selection |
| Tab preview | `tab_preview.rs` | the page's picture 12 pt round, inset so it is concentric with the surface |
| Glance | `glance.rs` | its column of buttons is a capsule surface; the card that holds the page keeps `design::surface` |
| Library | `library_panel.rs` | a surface standing in the sidebar between its header and footer, with `CapsuleSegments` and a capsule search well; its rows stay the sidebar's rows |

The sidebar, the tab rows, the toolbar and the page card are not part
of this round. wong's dialogs and alerts are R3's (ADR 0040), and
`panel::quiet_switch`, which they share, is unchanged.

### Retired

- `design::segments` (the Quiet Graphite segmented picker): its only
  user, the library, uses `CapsuleSegments`.
- `controls::key_label`: the palette and the suggestions use keycaps.
- `fields::set_accent`: the find bar's field no longer follows the
  workspace colour.
- `palette::glass`: the glass tokens. The choice tiles' wallpaper keeps
  its foot colour as `palette::WALLPAPER_FOOT` (a picture, not a
  surface).
- `design::surface` remains for the Glance card only.

## Extension popups

WebKit hands wong a ready `NSPopover` for an extension's popup
(`WKWebExtensionAction.popupPopover`). `NSPopover` has no public API to
set its fill or corner radius, and wong does not draw the extension's
page, so the popup keeps the system popover, which follows the window's
appearance. The glass version forced its frame dark; that was reverted
with decision 66. Painting the popover's private frame view was not
done (ADR 0010).

## Not chosen

- **The indigo glass.** Built and shown (R2's first commits), rejected
  by the owner (decision 66): no blue fills, gradients or tints on
  transient surfaces.
- **A vibrancy material under the fill.** Allowed by decision 66 if
  tinted to read as the same colour; at the tint needed to hide the
  material's own hue it adds nothing visible, so the fill is solid.
- **Restyling `FloatingSurface` in place.** The Glance card holds a
  page and stays part of the window's own look.
- **A filled primary capsule in the accent.** No transient surface has
  one primary action today; it can be added when a surface needs it.

## Later: neutral dark greys (decision 67c)

The colours named above are the palette's dark steps of the time. They
are now neutral greys of the same luminance (`WINDOW` #1F2022, `CARD`
#262729, `CONTROL` #363739, the rim #48494B); see ADR 0040, "Later:
neutral dark greys". Shapes and sizes are unchanged.
