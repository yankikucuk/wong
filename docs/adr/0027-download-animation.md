# 0027: Download animation

Date: 2026-11-13
Status: accepted (project decision 42)

Zen's download animation, picked by the owner: a starting download is
shown flying to where downloads are listed.

- **Path.** A download symbol in the accent colour starts at the middle
  of the page and follows a quadratic curve that rises above the straight
  line (`arc_point`, tested) to the sidebar's downloads button, shrinking
  from 44 to 16 points and fading a little, with ease-in-out, over 0.6
  seconds. Without the sidebar button (top layout, or before it exists)
  it lands near the toolbar's right end.
- **Drawn with a timer.** 36 steps of a repeating `NSTimer` move an image
  view. That needs nothing beyond AppKit (a Core Animation keyframe path
  would need Core Graphics paths) and is cheap for a once-per-download
  effect.
- **Reduce Motion.** With the system setting on, nothing flies.
- Verified by catching frames right after a download started: the symbol
  rises from the page centre towards the button at the sidebar's foot.

## Later changes (2026-11-20)

- The flying symbol is drawn in the primary text colour, not the
  accent, since ADR 0034 ("the accent is not used for decoration";
  `browser_window/download_animation.rs`).
