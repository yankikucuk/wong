# 0028: Welcome tour

Date: 2026-11-13
Status: accepted (project decision 42)

Zen's welcome flow, picked by the owner: a short first-launch tour.

- **Once, then on request.** The window opens after the first windows at
  the first launch and sets `WelcomeShown` as soon as it is shown, so
  closing it early does not bring it back. wong > Welcome to wong… shows
  it again from the start.
- **Four pages, nothing required.** What wong is (privacy in one
  sentence); where tabs go, as two cards, the one in use tinted in the
  accent colour, applied at once to every window; Import Bookmarks… (the
  existing HTML import) and Make wong the Default Browser (or why it
  cannot be); and five short tips (workspaces and swiping, Essentials,
  commands from the address field, drag-to-split, the library). Back,
  Next and Get Started; Return moves on; closing ends the tour.
- **Its own window,** like Settings: app-wide, not tied to a browser
  window, with a transparent title bar.
- Zen's tour also picks a theme and imports from other browsers' profiles;
  wong offers themes from the Window menu and imports bookmarks only, to
  keep its rule against reading other apps' data.

## Later changes (2026-11-20)

- The tour has three pages now (`welcome_window.rs`, `PAGES`) with three
  tips (commands from the address field, ⌃Tab, ⌥-click for Glance), and
  every page but the last has Skip beside Back and Next. Its buttons
  are `buttons::filled_button` (ADR 0040).
