# Known issues

Things found but not fixed yet. Each entry says how it was found.

- **"Show in Finder" loses files that were moved.** The downloads menu
  remembers where a file was saved. If something moves it afterwards (for
  example a folder organiser sorting ~/Downloads), revealing it does
  nothing. Found 2026-11-13 during the accessibility test round; kept as is
  (decided 2026-11-13: the owner's Mac moves downloads by file type).
- **Bookmark drag and drop is untested.** Moving bookmarks by dragging on
  `wong://bookmarks` is covered by the library and route tests, but the
  HTML drag itself has not been exercised; accessibility tooling cannot
  drive it.
