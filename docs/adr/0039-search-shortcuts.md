# 0039: Search shortcuts

Date: 2026-11-18
Status: accepted (project decision 60 d; import and bare keywords
settled by decision 63, 2026-11-18)

The owner asked for search shortcuts ("bangs"): typing `!w rust` or
`rust !w` in the address field searches Wikipedia for "rust". They
replace the keyword custom engines had (decision 57, ADR 0036), come with
a set of built-ins, and can be added, edited, deleted, restored to stock,
exported, imported and limited to some containers.

## Typing

- **Where.** The address field and the address palette (⌘L): both read
  one field. The trigger is `!` and a word, matched as a whole word and
  without regard to case, first at the start of the text, then at its
  end (`model/search_shortcuts.rs`, `find_bang`). `!w rust !yt` is a
  Wikipedia search for "rust !yt": the start wins. A `!word` in the middle
  is ordinary text.
- **Unknown bangs pass through.** A `!word` that names no shortcut stays
  in the text and goes to the default engine as typed, so DuckDuckGo's
  own bangs keep working when it is the default.
- **A shortcut alone opens the site's front page**: `!w` opens
  `https://en.wikipedia.org/`. The front page is the scheme and host of
  the shortcut's own address (`search_engine::home_of`), so there is no
  second address to store, check or keep in step, and the site opened is
  the one the user already trusts for searching. A site whose front page
  is elsewhere is the rare case; editing the shortcut's address is the
  answer there.
- **The first row says what Return does** ("Search Wikipedia for
  “rust”", with `!w` where the engine name otherwise is; "Open Wikipedia"
  for a shortcut alone), following the suggestion list rule. When the
  text names a shortcut, menu commands are not listed: `!w` matched
  "Welcome to wong…" by its letters.
- **⌘↩** opens the first row in a new tab, as for any search: the row's
  address is the one the shortcut builds.
- **Encoding.** The words are encoded exactly as the search engines'
  queries are (`search_engine::percent_encode`: everything but RFC 3986
  unreserved characters, as UTF-8), and replace the one `%s`.

## Built-ins

Stable ids (`builtin.wikipedia` …), all https, `%s` in the query or path:

| Trigger | Name | Address |
|---------|------|---------|
| `!w` | Wikipedia | `https://en.wikipedia.org/w/index.php?search=%s` (`tr.` in Turkish) |
| `!yt` | YouTube | `https://www.youtube.com/results?search_query=%s` |
| `!ddg` | DuckDuckGo | `https://duckduckgo.com/?q=%s` |
| `!k` | Kagi | `https://kagi.com/search?q=%s` |
| `!g` | Google | `https://www.google.com/search?q=%s` |
| `!gh` | GitHub | `https://github.com/search?q=%s` |
| `!maps` | OpenStreetMap | `https://www.openstreetmap.org/search?query=%s` |
| `!r` | Reddit | `https://www.reddit.com/search/?q=%s` |
| `!so` | Stack Overflow | `https://stackoverflow.com/search?q=%s` |
| `!mdn` | MDN Web Docs | `https://developer.mozilla.org/search?q=%s` |
| `!wt` | Wiktionary | `https://en.wiktionary.org/w/index.php?search=%s` (`tr.` in Turkish) |

- **Maps go to OpenStreetMap**, not Apple Maps: it needs no account,
  tracks nothing of its own, and works fully in any browser, while Apple's
  web maps hand a search on a Mac to the Maps app.
- **Wikipedia and Wiktionary follow the interface language**: the Turkish
  editions in Turkish, the English ones otherwise. The address is chosen
  when the set is read, so a language change applies at once. Only an
  address that is still one of the stock ones follows; an edited address
  stays as the user wrote it.
- **Built-ins can be edited, switched off and deleted.** A deleted one is
  remembered as deleted (`deleted_built_ins`), so it does not come back at
  the next launch. A built-in that a later version adds appears in sets
  that neither list nor deleted it.

## Rules

- **Checks** (`validated`, unit tested): a name of 1 to 40 characters
  without control characters; a trigger of 1 to 20 letters (any script),
  digits, `-`, `_` or `.`, typed with or without its `!`, stored in lower
  case; the address passes the search engines' rule
  (`search_engine::validated_address`): `https://`, a plain host, no
  spaces, exactly one `%s`, after the host. A chosen scope names at least
  one container.
- **One trigger, one answer.** Two shortcuts that are on and can apply in
  the same place never share a trigger. Typing one in the dialog, or
  switching one on, is refused and the other is named. Where refusing is
  impossible (moved keywords, Restore Defaults, an import), the user's own
  shortcut keeps the trigger and the other is switched off, visibly. Two
  shortcuts may share a trigger when their containers never meet (a
  "Jira" in Work and another in Personal).
- **Stored again on every read.** The set is JSON in the settings
  (`SearchShortcuts` key); each entry passes the checks when read, so a
  hand-edited entry that fails is dropped rather than used.

## Scope

- Every container (the default), or chosen ones, where "No container
  (shared)" is a choice of its own (`shared` in the file).
- The window decides: the container of its current workspace, the shared
  store for a workspace without one (`WindowScope`). A launch argument or
  a link opened from another app uses the window it opens in.
- **Private windows see only the shortcuts for every container.** They
  have no container, and a shortcut limited to some belongs to the
  identity those containers stand for. Treating a private window as "No
  container (shared)" was the other choice; it would make a private
  window behave like the shared workspace, which it is not.
- A container that is deleted drops out of the scope as it is shown; a
  shortcut left with none says "No container left: not in use" in
  Settings and applies nowhere.

## Keywords move once

On the first run with shortcuts (at launch, and before anything writes
the engines), each custom engine's keyword becomes a shortcut of the
user's with the engine's name and address and the keyword as trigger, a
leading `!` dropped; the engines are written again without keywords
(`settings::migrate_search_shortcuts`, `SearchShortcuts::migrated`). It
runs only while the `SearchShortcuts` key is missing, so never twice.

- **The bare form goes** (confirmed by decision 63/1). `w rust` (no `!`)
  worked for a keyword; now `!w rust` does. One rule for every shortcut,
  and a plain first word can no longer hijack a search ("go tutorial"
  with a keyword `go`). Unit tested
  (`a_bare_keyword_is_not_a_shortcut_but_its_migrated_bang_is`): `w rust`
  goes to the default engine as typed, `!w rust` to the moved keyword's
  address.
- A moved keyword equal to a built-in's trigger keeps it; the built-in is
  switched off. A keyword that is not a usable trigger (`a/b`), or an
  engine whose address no longer passes, makes no shortcut.
- Custom engines stay: they are still choices for the default engine in
  Settings > General, which now adds them with a name and an address.

## Settings

A pane of its own, **Search** (Arama), second in the picker. Like
Shortcuts it is not a label/control form and the window is 720 points
wide for it: a row holds a switch, a name with its `!trigger`, the
address and the scope under it, and Edit… and Delete chips, which a
form's control column (about 300 points, ADR 0030) cannot hold. General
keeps the default engine pop-up and the added engines.

- The list scrolls past about eight rows and keeps its place when a row
  changes. A row that is off is dimmed; a scope shows each container's
  mark (its icon in its colour) and name.
- **Add Shortcut…** and **Edit…** open one dialog: name, shortcut,
  address, "Use in" (every container, or only the ones switched on
  below), and a switch for each container with its mark, then "No
  container (shared)". The switches are dimmed while "every container" is
  chosen. A refused entry brings the dialog back with what was typed and
  the reason.
- **Delete** asks first; for a built-in it says that Restore Defaults
  brings it back.
- **Restore Defaults…** is dimmed while every built-in is as it ships.
  After a confirmation, every built-in comes back as it ships (switched
  on, every container), listed first; the user's own shortcuts stay after
  them.
- **Export…** writes the file below. **Import…** reads a file of at most
  1 MB, checks every entry, then asks ("Import search shortcuts?") before
  merging it into the set, saying how many entries are added and how many
  update shortcuts already there, naming the entries left out and why,
  and the shortcuts that end up switched off. See "Import merges" below.

## Import merges (decision 63/3, 2026-11-18)

An import adds to the current set; it never replaces it. The valid
entries are merged in file order (`search_shortcuts::merge_into`):

1. **Same id: updated in place.** An entry whose id a current shortcut
   has (a built-in's `builtin.…`, or a `user.…` id from an earlier export
   of this set) overwrites that shortcut where it stands: name, trigger,
   address, scope and on/off come from the file.
2. **Else same trigger where both apply: replaced.** An entry whose
   trigger a current shortcut uses, in a place both can apply (scopes that
   meet), replaces it: it takes that shortcut's place in the list and
   keeps its own id. If several could be replaced, the one that is on wins,
   then the first in the list. A replaced built-in is recorded as deleted,
   so Restore Defaults brings it back (switched off while the imported
   shortcut holds the trigger).
3. **Else added** at the end. The set holds at most 500; an entry that
   would go past that is left out and reported ("there would be more than
   500 shortcuts").

- **A merge never deletes.** The file's `deleted_built_ins` is not
  applied, and shortcuts the file does not mention stay as they are.
- **Each current shortcut is matched at most once per import.** A second
  file entry with the same trigger is added and then settled by the
  "one trigger, one answer" rule: the one earlier in the list keeps the
  trigger, the other is switched off and named in the confirmation.
- **Why id first, then trigger.** The id is what makes "the same
  shortcut" across an export and a re-import, so editing a file and
  importing it again updates rather than duplicates. The trigger is what
  the user types: two shortcuts answering `!w` in the same place cannot
  both work, so an imported `!w` is taken to mean "this is my `!w` now"
  rather than arriving switched off. Keeping the file's own id on a
  trigger match keeps the next re-import of the same file an id match.
- Containers that never meet keep sharing a trigger: a `!d` limited to
  Home is added beside a `!d` limited to Work, both on.

Settings > Shortcuts (keyboard shortcuts) still replaces on import: a
keyboard shortcut file is a whole layout, while search shortcuts are a
collection people swap a few entries of.

## The file

```json
{
  "kind": "wong-search-shortcuts",
  "version": 1,
  "shortcuts": [
    {
      "id": "builtin.wikipedia",
      "name": "Wikipedia",
      "trigger": "w",
      "url": "https://en.wikipedia.org/w/index.php?search=%s",
      "enabled": true,
      "containers": null
    },
    {
      "id": "user.0d5c…",
      "name": "Jira",
      "trigger": "j",
      "url": "https://jira.example/secure/QuickSearch.jspa?searchString=%s",
      "enabled": true,
      "containers": ["6b7a4c2f-9d3e-4f8b-8c21-3a5d7e9f1b22", "shared"]
    }
  ],
  "deleted_built_ins": ["builtin.youtube"]
}
```

- `kind` must be `wong-search-shortcuts`; a `version` above 1 is refused
  ("made by a newer wong").
- `containers`: `null` (or missing) for every container; else container
  ids and `shared`. On import, ids of containers this Mac does not have
  are dropped; an entry left with none is skipped.
- `id` and `enabled` may be missing. An entry without a usable id, with a
  repeated one or with the id of a built-in this version does not ship
  gets a new `user.` id.
- An entry without a name, trigger or address, or one that fails a check
  (http, no `%s`, `%s` in the host, a trigger with a space, too long), is
  skipped and reported; at most 500 are read.
- Built-ins the file does not list stay as they are in the current set;
  its `deleted_built_ins` is not applied on import (a merge never
  deletes). It is written so an export says the whole state.

## What was checked (2026-11-18)

Debug build, throwaway `HOME`, keyboard and mouse driven through
System Events, the defaults domain backed up before and restored after.

- Migration at launch: two engines with keywords `dr` and `!cr` became
  `!dr` and `!cr` shortcuts; the engines were written again without
  keywords.
- `!w rust` (first row "Search Wikipedia for “rust”"; loaded
  `en.wikipedia.org/wiki/Rust`), `lofi beats !yt`, `!k webkit proxy`
  (kagi.com, then Kagi's own check page), `!w` alone ("Open Wikipedia";
  Main Page), `borrow checker !so` with ⌘↩ (a second tab), `!w kedi` in
  Turkish ("Wikipedia içinde “kedi” ara").
- A shortcut limited to the Work container: in a workspace using Work it
  loaded `developer.apple.com/search/?q=swiftui`; in the shared workspace
  and in one using Personal, DuckDuckGo searched `swiftui !wdev`.
- Edit (refused for `!w` with "already used by “Wikipedia”", then saved
  as `!docs`), Delete of a built-in, switching one off, Restore Defaults,
  Export, Import of a file with five bad entries (all named, the rest
  imported, the clashing built-in switched off) and an export re-imported
  giving the stored set back byte for byte. That was the replacing
  import; the merge (decision 63/3) is checked by unit tests only (the
  update by id, the replacement by trigger and its preference for the
  shortcut that is on, scopes that never meet, nothing deleted, the
  limit, the switched-off report); the confirmation alert was not seen.

## Not checked

VoiceOver on the list and the dialog's switches; Full Keyboard Access
through the dialog; the packaged app.

## Later changes (2026-11-20)

- The Settings window is 860 points wide for every pane since ADR 0040
  (`settings_window::layout::WINDOW_WIDTH`), not 720. The Search pane is
  one section card: each row ends with Edit…, Delete and the switch, and
  Export…, Import… and Restore Defaults… sit in the section header
  (`settings_window/search_pane.rs`).
