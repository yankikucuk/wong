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
| Find bar | `find_bar.rs` | a capsule surface: magnifier, field and live counter in a capsule well, "Aa", arrow capsules with keycaps, "Done esc" (see "Find bar" below) |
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
## Find bar (decision 67(d), 2026-11-18)

The owner found the first transient find bar weak: a field, two bare
chevrons and "Not found", with no sense of how many matches there are.
It was redesigned on the same surface.

```text
╭────────────────────────────────────────────────────────────────────╮
│ ╭ 🔍 domain        ⓧ  3 / 12 ╮  (Aa)  (⌃ ⇧↩)(⌄ ↩)  (Done esc)        │
╰────────────────────────────────────────────────────────────────────╯
```

- **Shape.** One capsule (`TransientSurface`, radius half its 44 pt
  height) at the top right of the page card, 12 pt from its top and
  trailing edges, where Safari keeps its bar and where it covers the
  least of a page's text. Inside, 7 pt from the edge, a 280 × 30 pt
  capsule **well** in the card step holds a quiet magnifier, the field
  and the counter; the well is the field's `NSBox`, so the design
  system's fields outline it in the accent while it is edited.
- **Counter.** Rounded numerals (SF Pro Rounded, 12 pt semibold) in the
  secondary colour: "3 / 12". Nothing matching reads "No matches" /
  "Eşleşme yok" in `palette::DANGER`, and the arrows dim to
  `colors::UNAVAILABLE_OPACITY` and stop answering clicks. VoiceOver
  reads "Match 3 of 12" / "12 eşleşmeden 3.".
- **Option.** "Aa" turns case-sensitive matching on
  (`WKFindConfiguration.caseSensitive`); while on, its capsule is
  filled in `palette::ACCENT` with `ON_ACCENT` text, the one place the
  bar uses the accent besides the focus outline (decision 66: the
  accent marks what is chosen). It lasts for the window's life and is
  not a setting.
- **Arrows.** Two control-step capsules, each a chevron and the key that
  does the same in the field (⇧↩ previous, ↩ next); a clear button over
  the whole capsule takes the click and carries the label and tooltip
  ("Find Previous", "Find Next"). ⌘G and ⇧⌘G stay in the Edit menu.
- **Done esc.** Unchanged `transient::capsule_button`.
- **Motion.** Opening fades the bar in while it slides down 8 pt
  (0.2 s); closing fades it out while it rises (0.14 s), and only then
  hides it, so a ⌘F during the fade keeps it. With Reduce Motion it
  only fades (0.12 s): a dissolve, Apple's replacement for movement.

Every colour is a `palette` token; no new token was needed.

### How the count works

WebKit's public API (`findString:withConfiguration:completionHandler:`)
highlights, selects and scrolls to one match and answers only
`matchFound`. The count's private counterpart is not public, so after
each successful search the bar runs `assets/find_matches.js` with
`callAsyncJavaScript` in a content world of its own (`wong-find`): it
reads the page's visible text once (text nodes whose element is drawn,
`checkVisibility`, with a break between blocks), keeps a folded copy
until a `MutationObserver` sees the page change, counts the folded
query in it and finds which match starts where WebKit's selection
starts. `model::find_matches::MatchCount` combines both answers:
WebKit alone decides whether anything matched; the script adds how many
and which. A stale answer (typing faster than the page replies) is
dropped by a generation number.

Folding follows what WebKit was seen to do on macOS 27: without the case
option it ignores case and accents ("cafe" finds "Café", "CAFE" and
"café"); with it, both count. Curly quotes match straight ones and runs
of white space are one space.

### Not chosen

- **Whole-word matching.** `WKFindConfiguration` has only `backwards`,
  `caseSensitive` and `wraps`; whole words would need wong to do its own
  highlighting and scrolling. Left out rather than half-working.
- **wong's own highlighting of every match** (the CSS Custom Highlight
  API from the script). It would show all matches at once, but would
  replace WebKit's own find indicator and its handling of frames, form
  fields and scrolling.
- **A counter outside the well** (Chrome's layout). It would make the
  bar longer and read as a separate control; inside the well it reads as part of the search.

## Later changes (2026-11-20)

- The colour values this record names (the surface, inner card, rim,
  keycap and capsule shades) are written in
  `src/ui/design/theme/dark.rs` and `light.rs` since
  [ADR 0045](0045-one-file-per-colour-mode.md); `design::palette` pairs
  them by name. Every value stayed as it was.
