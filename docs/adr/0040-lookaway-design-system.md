# 0040: The LookAway-derived design system

Date: 2026-11-18
Status: R1 built (tokens, controls, the Settings window, the new tab
page's options); R2 (glass panels, popovers, the ⌘L bar) and R3 (wong's own
dialogs, every wong:// page) follow. Supersedes ADR 0034 (Quiet Graphite)
where the two conflict, on the surfaces the redesign has reached.

## Context

The owner asked for a full interface redesign in the spirit of the macOS
app LookAway (project decision 64): its Settings window, its pages and its
pop-up surfaces. The research (`lookaway-design.md` in the redesign's
scratch folder) measured LookAway's press-kit screenshots and proposed a
token table. The owner's answers (decision 65):

1. **1A** Settings becomes a LookAway-style window: a floating sidebar with
   grouped sections, about 860 points wide, a back and forward capsule,
   cards of rows.
2. **2A** Blue-violet tinted dark surfaces, LookAway's blue accent, the
   orchid-to-gold ramp on navigation tiles. Workspace colours stay only in
   the browser window's sidebar and address field.
3. **3A** Every transient surface uses an indigo glass (R2).
4. **4A** wong's own dialog replaces `NSAlert` everywhere (R3).
5. The new tab page shows a clock, the search field and favourites; the
   clock and favourites can each be switched off in Settings.

## Decision

### Where it applies

The browser window itself (sidebar, toolbar, page card) keeps the Quiet
Graphite tokens of `ui/design/colors.rs`: it is not part of the redesign.
The redesign's tokens live in `ui/design/palette.rs` and the sizes beside
the old ones in `ui/design/tokens.rs`. Each round moves its surfaces over
and retires what they used:

| Round | Surfaces | Status |
|---|---|---|
| R1 | Settings window, its controls, new tab page options | built |
| R2 | address palette, panels, popovers, the ⌘L bar | to do |
| R3 | wong's own dialogs, every wong:// page, the welcome tour | built (ADR 0041, 0043) |

R3 replaced the welcome tour's option cards and every system alert
(ADR 0043). Decision 66 (2026-11-18) removed every blue or indigo
surface colour: floating surfaces use the window and card steps above.

### Colour (`palette.rs`)

Elevation comes from fill steps only, never shadows: window < card <
control. Colour is kept off settings rows and saved for navigation (the
ramp) and pictures (choice tiles).

| Token | Dark | Light | Use |
|---|---|---|---|
| `WINDOW` | #1F1F28 | #FFFFFF | the content area |
| `SIDEBAR_TINT` | #1C1D25 at 72 % | #F9F9F9 at 72 % | over the sidebar's material |
| `SIDEBAR_RIM` | #434860 | #E2E2E6 | 1 pt rim of the sidebar and the capsule |
| `CARD` | #26262E | #F7F7F7 | grouped cards |
| `CONTROL` | #36363E | #E4E4E4 | filled buttons, the chevron disc |
| `SELECTION` | #2D2D34 | #E7E5E6 | the selected sidebar row |
| `SELECTION_RIM` | white 7 % | black 5 % | its faint outline |
| `SEPARATOR` | #303038 | #E6E6E8 | 1 pt between rows |
| `NAVIGATION_CAPSULE` | #262732 | #F4F4F6 | back and forward |
| `RECORDER` / `RECORDER_RIM` | #1F1F28 / white 12 % | #FFFFFF / black 12 % | shortcut recorders, the search well, keycaps |
| `ICON_CIRCLE` | #3A3A42 | #8E8E93 | grey circles behind a row's glyph |
| `TEXT_PRIMARY` | white 92 % | #1D1D1F | |
| `TEXT_SECONDARY` | #9A9AA2 | #86868B | subtitles, values, help, group headers |
| `ACCENT` | #387BF5 | #0273F3 | switches on, the chosen tile's ring, primary buttons |
| `SWITCH_ON_KNOB` | #E1EBFE | #FFFFFF | |
| `SWITCH_OFF_TRACK` / `_KNOB` | #3B3B41 / #E2E2E3 | #DCDCDC / #FFFFFF | |
| `DANGER` | #FF453A | #FF3B30 | destructive words |

**Ramp** (`RAMP`, the same in both appearances), tile tops, each tile
about 8 % darker at its bottom: #D771D1 #E860BA #E55DA5 #E56391 #E7697F
#E6726F #E77865 #E87D59 #E7884E #EA9B39 #EAAB37 #D6B54B. `ramp_step`
spreads any number of items over all twelve steps, so the first is orchid
and the last gold.

**Glass** (`palette::glass`, for R2): indigo #020A44 / #0E085F / #18317A,
periwinkle #8E98ED, pink #EE5DAC, a fill of #1C246D at 82 %, row cards
white 6 %, a rim white 16 %, a pill white 25 %, a segmented track #0E1565
with the chosen segment #3C4894.

### Sizes (`tokens.rs`)

- Spacing adds `CARD_INSET` 10 (card edge to text, gap between cards),
  `PANE_MARGIN` 20 and `SECTION_GAP` 28 (above a section header). The 4/8
  grid stays; 10 is LookAway's measured inset, on the half grid.
- Radii add `ICON_TILE` 6, `BUTTON` 7, `THUMBNAIL` 8, `SELECTION` 10,
  `GROUPED_CARD` 12, `FLOATING_SIDEBAR` 18, `POPOVER` 24 (R2).
- Type adds `TITLE` 15 bold (pane titles), `FOOTNOTE` 12 (help text),
  `NUMERAL` 34 (removed 2026-11-20) and `DISPLAY` 44 bold in SF Pro Rounded
  (`controls::rounded_font`). Rows and section headers are 13 pt
  (`BODY`), headers bold, sidebar group headers semibold and secondary.

### Components

| Component | File | Look |
|---|---|---|
| Shape | `shape.rs` | one rounded fill, gradient or rim drawn in `drawRect:`, so it follows the appearance; capsules and partly rounded card pieces |
| Switch | `switch.rs` | track 36 × 16, pill knob 21 × 12, accent when on; a toggle button, not `NSSwitch` (which takes the user's accent) |
| Borderless pop-up | `popup.rs` | the value in primary text, no bezel, a 20 pt disc with ⌃⌄; a real `NSPopUpButton` underneath |
| Filled button | `buttons.rs` | 24 pt high, radius 7, 12 pt padding; Secondary, Primary (accent) and Destructive (red words) |
| Shortcut recorder | `buttons.rs` | a capsule with a 1 pt rim, a well below the card, the keys centred, ⓧ to clear |
| Keycap | `controls::keycap` | 11 pt semibold in a 1 pt outlined radius-5 shape |
| Choice tiles | `choice_tiles.rs` | a thumbnail (a warm wallpaper with a miniature of wong) over a caption; the chosen one ringed 3 pt in the accent, 2 pt away, its caption semibold |
| Icon tiles | `icon_tiles.rs` | a 24 pt ramp gradient tile with a white symbol (navigation); a 30 pt grey circle (settings rows) |
| Grouped card | `grouped.rs` | rows separated by 1 pt lines inset 10 pt; rows plain (38 pt), with an icon (44 pt), with a wrapping subtitle; navigation rows with a value and a chevron; help paragraphs; section headers outside the card |

### The Settings window

- 860 pt wide; its height follows the pane between 600 pt and 820 pt (or
  the screen), and the pane scrolls past that.
- A floating sidebar 208 pt wide, inset 8 pt: the system's sidebar
  material, masked to radius 18, with the palette's tint and rim over it.
  Groups: General; Browsing (Search, Tabs, Websites); Privacy & Security
  (Privacy, Containers); Customisation (Extensions, Shortcuts). Rows 36 pt
  high, 38 apart, each with its ramp tile.
- An empty unified toolbar gives the title bar LookAway's height, so the
  traffic lights sit in the sidebar level with the back and forward
  capsule (70 × 36) and the 15 pt bold title beside it.
- Back and forward walk the panes visited (`panes::PaneHistory`, at most
  50); a sub-page (Tabs > New Tab Page) keeps its parent selected in the
  sidebar. The pane last shown, sub-pages included, opens next time.
- Each pane is section headers and cards. The tab layout and density are
  choice tiles. The Shortcuts list stays a table that builds rows as they
  scroll into view; each row draws its piece of its menu's card.

### The new tab page

`model::new_tab_page` holds what the page shows (clock and favourites on,
recent sites off, the search field always) and reads the Mac's clock from
the locale's hour pattern ("j"). Settings > Tabs > New Tab Page has a
switch for each; the page's own Customise card still sends favourites and
recent only, which leaves the clock as it is. The options are
`start-options.js` and `start-options.css`, served beside the page: the
clock in SF Pro Rounded at 44 pt bold, updated at each new minute, placed
above the search field without moving it; with favourites off, the card
that explains how favourites fill the page is hidden too, so only the
search field (and the clock) remain. R3 redesigns the rest of the page.
R3 later moved the clock and the favourites option into the page's own
script and `wong-pages.css`, and the Customise card gained the clock
switch; `start-options.*` are gone (ADR 0041, "The new tab page").

## Not chosen

- **`NSSwitch`**: its fill is the user's accent colour, not LookAway's
  blue, and cannot be tinted with public API.
- **Bordered pop-ups**: LookAway's choices are borderless with a disc.
- **`NSBox` for every fill**: it cannot draw a gradient, a capsule that
  follows its height, or a card piece rounded on one side.
- **Moving the traffic lights**: possible only by moving the system's
  buttons by hand after every layout; the empty toolbar does it the
  system's way.
- **One component for both looks**: Quiet Graphite's `option_cards`,
  `panel` and `segments` stay for the surfaces R2 and R3 have not reached,
  so nothing is half old, half new in between.

## Later: R2 and decision 66

R2 built the transient surfaces (ADR 0042). Its first version used the
**Glass** tokens above; the owner rejected the blue surfaces (decision
66), so `palette::glass` was removed and the transient surfaces take
this record's window, card, control, selection and separator steps in
LookAway's shapes. The choice tiles' wallpaper foot is kept as
`palette::WALLPAPER_FOOT`.

## Later: neutral dark greys (decision 67c)

After the redesign the owner asked for dark mode to use neutral tones like
the browser window itself, not LookAway's blue-violet lean. Every dark
grey of `palette.rs` was replaced by the grey of the same relative
luminance in the browser chrome's own faint cool lean (`colors::WINDOW`
#1B1C1E and `colors::CARD` #232427: green one above red, blue three
above). Matching luminance keeps the elevation steps (window < card <
control) and every contrast where they were; the light shades and the
accent blue are unchanged.

| Token | Dark before | Dark now |
|---|---|---|
| `WINDOW`, `RECORDER` | #1F1F28 | #1F2022 |
| `SIDEBAR_TINT` (72 %) | #1C1D25 | #1C1D1F |
| `SIDEBAR_RIM` | #434860 | #48494B |
| `CARD` | #26262E | #262729 |
| `CONTROL` | #36363E | #363739 |
| `SELECTION` | #2D2D34 | #2D2E30 |
| `SEPARATOR` | #303038 | #303133 |
| `NAVIGATION_CAPSULE` | #262732 | #27282A |
| `ICON_CIRCLE` | #3A3A42 | #3A3B3D |
| `TEXT_SECONDARY` | #9A9AA2 | #9A9B9D |
| `SWITCH_OFF_TRACK` | #3B3B41 | #3B3C3E |

Kept on purpose, as answered: the choice tiles' wallpaper
(`WALLPAPER_FOOT` and its orchid-to-indigo gradient), the faint glow
behind the new tab page's clock, and a private window's violet accent.
The test `dark_surfaces_are_as_neutral_as_the_browser_window` replaces
the one that asserted the blue-violet lean: no dark grey of the palette
may stray further from pure grey than the chrome's own surfaces do.

## Later: neutral light greys

The owner then asked for light mode to get the same treatment if it had
the same problem, leaving the accent alone. The light browser chrome is
the reference: `colors::WINDOW` #ECEDEE (green one above red, blue two
above), `colors::CARD` and `colors::FLOATING` white, so its surfaces'
channels are at most two apart and never lean warm.

Most of LookAway's light shades already met that: #FFFFFF, #F9F9F9,
#F7F7F7, #E4E4E4, #DCDCDC are pure greys, and `SEPARATOR` #E6E6E8,
`NAVIGATION_CAPSULE` #F4F4F6 and `TEXT_PRIMARY` #1D1D1F lean blue by two,
no more than the chrome. Four did not, and each became the grey of the
same relative luminance in the chrome's lean, so the elevation steps
(white window > #F7F7F7 card > #E4E4E4 control) and every contrast stay
within 0.02:1 of where they were:

| Token | Light before | Spread, lean | Light now |
|---|---|---|---|
| `SIDEBAR_RIM` (and the transient surfaces' rim) | #E2E2E6 | 4, blue | #E1E2E3 |
| `SELECTION` | #E7E5E6 | 2, pink (red highest) | #E5E6E7 |
| `ICON_CIRCLE` | #8E8E93 | 5, blue | #8E8F90 |
| `TEXT_SECONDARY` | #86868B | 5, blue | #868788 |

`TEXT_SECONDARY` on the #F7F7F7 card stays at 3.36:1 (it was 3.38:1):
LookAway's value for short labels, kept as it was; the pages, which set
long runs of it, use a darker grey (ADR 0041). The test
`light_surfaces_are_as_neutral_as_the_browser_window` checks every light
grey of the palette against the chrome's spread and lean, and
`elevation_falls_from_window_to_card_to_control_in_light_mode` the steps.
The accent blue, the danger red, the ramp, `WALLPAPER_FOOT` and the
switches' white knobs are unchanged.

## Later: one file per colour mode (decision 69(2))

The values in the tables above now live in `src/ui/design/theme/dark.rs`
and `theme/light.rs` (ADR 0045), one file per appearance under the same
names; `palette.rs` and `colors.rs` only pair those constants into
tokens, and the pages' CSS colour tokens are generated from them. Every
value stayed exactly as recorded here. To change one, edit the two theme
files, not `palette.rs`; the tables in this record describe what was
decided, the theme files are what is drawn.

## Later changes

- `start-options.js` and `start-options.css` are gone (ADR 0041, "The
  new tab page"): the clock and the sections are drawn by `start.js`,
  styled by section 5 of `wong-pages.css`.
- (2026-11-20) The `NUMERAL` token is gone: nothing used it.
  `DISPLAY` stays because the pages' style sheet draws at that size.
