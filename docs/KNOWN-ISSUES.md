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
- **Camera/microphone and location "Ask" not tried end to end.** The decision logic
  and storage are unit tested, but the full flow needs a person: WebKit
  first shows macOS's own camera prompt for the app, which the automated
  test could not answer on the owner's behalf. To try it, open the packaged
  app (not `cargo run`, which makes macOS ask on behalf of Terminal), visit
  a page that calls `getUserMedia`, answer macOS's prompt, then wong's.
  For location, first set Settings > Privacy > Location to Ask. Verified
  automatically: location is refused without any prompt by default.
- **Some extension features are missing.** Native messaging (talking to a
  helper app), extensions opening new windows, options pages and Safari's
  `.appex` extensions are not supported yet; such calls fail quietly.
  Found 2026-11-13 while building web extensions; left for later.
