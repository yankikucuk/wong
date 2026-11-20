#!/bin/sh
# Rebuilds wong's logo files from assets/wong-logo-source.png (ADR 0052):
#
#   assets/wong-glyph.svg        the "w" traced to one vector path
#   assets/wong-glyph.png        the same, 1024 x 1024, transparent
#   assets/wong.icon/Assets/w.png  the glyph layer of the Icon Composer icon
#   assets/app-icon.png          the icon's light rendition, for `cargo run`
#                                and the README
#
# The icon itself, assets/wong.icon, is an Icon Composer document: its
# icon.json gives the background and the glyph a colour per appearance
# (light, dark, tinted/mono). Open it in Icon Composer to change it, then
# run this script again for app-icon.png.
#
# Needs: potrace (brew install potrace), Swift, and Xcode's Icon Composer.
# Usage: scripts/make-logo.sh   (from the repository root)

set -eu

ICTOOL="/Applications/Xcode.app/Contents/Applications/Icon Composer.app/Contents/Executables/ictool"
# Tracing options: drop specks under 50 pixels, round corners a little
# more than the default, and keep curve fitting tight.
POTRACE_OPTIONS="-t 50 -a 1.2 -O 0.4"

command -v potrace > /dev/null || { echo "make-logo: potrace is missing (brew install potrace)" >&2; exit 1; }
[ -x "$ICTOOL" ] || { echo "make-logo: Icon Composer's ictool is missing" >&2; exit 1; }

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

swift scripts/logo/threshold-logo.swift assets/wong-logo-source.png "$WORK/glyph.pbm"
# shellcheck disable=SC2086 # the options are meant to split into words
potrace "$WORK/glyph.pbm" -b pdf -o "$WORK/glyph.pdf" $POTRACE_OPTIONS
# shellcheck disable=SC2086
potrace "$WORK/glyph.pbm" -s -o "$WORK/glyph.svg" $POTRACE_OPTIONS

# The traced SVG is as large as the enlarged bitmap; give it a 1024-point
# size (the icon canvas) and the logo's ink colour, and drop the tracer's
# comment block.
sed -e 's/width="[0-9.]*pt" height="[0-9.]*pt"/width="1024" height="1024"/' \
    -e 's/fill="#000000"/fill="#1e1d1e"/' \
    -e '/<metadata>/,/<\/metadata>/d' \
    "$WORK/glyph.svg" > assets/wong-glyph.svg

swift scripts/logo/render-glyph.swift "$WORK/glyph.pdf" assets/wong-glyph.png 1024
cp assets/wong-glyph.png assets/wong.icon/Assets/w.png

"$ICTOOL" assets/wong.icon --export-image --output-file assets/app-icon.png \
    --platform macOS --rendition Default --width 1024 --height 1024 --scale 1 > /dev/null

echo "make-logo: wrote assets/wong-glyph.svg, wong-glyph.png, wong.icon/Assets/w.png, app-icon.png"
