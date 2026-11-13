# 0029: Calmer interface

Date: 2026-11-13
Status: accepted (project decision 43)

After a design survey (Apple's Human Interface Guidelines and Liquid Glass
sessions, Safari 26's compact layout, Arc, Zen, Brave's Focus Mode) the
owner chose nine changes to make wong plainer and more modern. Each is
recorded here as it lands.

Common threads from the survey: content first, with as little chrome as
possible over the page (Arc); related toolbar controls grouped on one
piece of glass, glass used sparingly and never on non-interactive items,
corners concentric with the window (Apple); hidden chrome must come back
only when asked, not when the pointer brushes an edge (the most common
complaint about Zen's compact mode).

## 1. Address field shows the site

`address_field.rs`: an `NSTextField` subclass keeps the page's full
address and shows only its host without "www." (`display_form` in
`address_input.rs`, tested), centred, while the field is not being edited.
Focusing it (click or ⌘L) shows the full address, left-aligned and
selected; leaving it shows the site again. Two traps found while testing:
a new window already has the field focused, so ⌘L swaps the editor's text
when it still holds the short form; and `selectText:` ends editing and
starts it again at once, so shortening waits for the next run loop pass
and only happens if nothing is editing then.
