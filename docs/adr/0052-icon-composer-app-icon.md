# 0052: The app icon as an Icon Composer document

Date: 2026-11-20
Status: built (project decision 92).
Replaces the icon pipeline of [ADR 0007](0007-app-bundle-and-settings.md)
(`scripts/make-app-icon.swift`, `AppIcon.icns` made with `iconutil`).

## Context

The icon was one bitmap: a black "w" on an off-white square, clipped to
Apple's icon shape. macOS 26 and later draw app icons in several
appearances (light, dark, and tinted or clear, which reduce an icon to
one colour), and they can only do that when the icon says what each
appearance looks like. A flat bitmap stays light on a dark Dock.

## Decision

- `assets/wong.icon` is an Icon Composer document. Its background is a
  solid colour per appearance and its one layer is the "w" glyph, also
  coloured per appearance in `icon.json`:
  - light (default): off-white background `srgb 0.980`, glyph the
    logo's ink colour `srgb 0.118, 0.114, 0.118`;
  - dark: the two colours swapped;
  - tinted: the glyph white, the background left to the system, which
    tints it with the user's colour. Clear renditions come from the same
    description.
  The layer has no glass effect and a light neutral shadow, so the icon
  stays as flat as the logo.
- The glyph is traced to a vector rather than cut out of the bitmap:
  `scripts/make-logo.sh` thresholds `assets/wong-logo-source.png` (4x
  enlarged, smooth interpolation, mid-grey cut-off), traces it with
  potrace into one path, and writes `assets/wong-glyph.svg` and a
  transparent 1024-pixel `assets/wong-glyph.png`, which is also the
  icon's layer image. Because the layer is recoloured by `icon.json`, one
  glyph image serves every appearance.
- `scripts/bundle.sh` compiles the document with `xcrun actool`
  (`--app-icon wong`) into `Contents/Resources/Assets.car` and
  `wong.icns`; Info.plist names it with `CFBundleIconName` and
  `CFBundleIconFile` (`wong`).
- `assets/app-icon.png` is now the light rendition exported with
  Icon Composer's `ictool`; `cargo run` and the README still use it.

## Consequences

- The Dock, Finder and Launchpad show the dark or tinted icon when the
  system look asks for it, without code in wong.
- Building the bundle needs Xcode (actool); refreshing the glyph also
  needs potrace. Neither is needed for `cargo build` or the tests.
- The bare binary (`cargo run`) keeps the light icon only.
- Colours and effects are edited in Icon Composer; the script only
  rebuilds the glyph and the exported PNG.
