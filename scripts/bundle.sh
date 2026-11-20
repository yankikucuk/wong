#!/bin/sh
# Builds dist/wong.app and dist/wong-<version>.dmg.
#
# Signing (project decision 22):
#   - WONG_SIGNING_IDENTITY  codesign identity to use. When unset, the first
#                            "Developer ID Application" identity in the
#                            keychain is used; without one, the script falls
#                            back to "Apple Development" and says the result
#                            runs on this Mac only.
#   - WONG_NOTARY_PROFILE    notarytool keychain profile (created once with
#                            `xcrun notarytool store-credentials`). When set and
#                            the identity is Developer ID, the DMG is
#                            notarized and the ticket stapled, so other Macs
#                            open it without warnings.
#
# Building:
#   - CARGO_TARGET_DIR       honoured as cargo honours it: the release binary
#                            is taken from there instead of target/. A
#                            relative path is relative to the repository
#                            root, where cargo runs.
#
# Usage: scripts/bundle.sh
set -eu

cd "$(dirname "$0")/.."
ROOT=$(pwd)
DIST="$ROOT/dist"
APP="$DIST/wong.app"
# Where cargo writes its output; the script runs cargo from $ROOT, so a
# relative CARGO_TARGET_DIR resolves the same way for both.
TARGET_DIR=${CARGO_TARGET_DIR:-target}

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
BUILD=$(git rev-list --count HEAD)

step() { printf '\n==> %s\n' "$1"; }

step "Building release binary ($VERSION, build $BUILD)"
cargo build --release

step "Assembling $APP"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$TARGET_DIR/release/wong" "$APP/Contents/MacOS/wong"
sed -e "s/@VERSION@/$VERSION/" -e "s/@BUILD@/$BUILD/" packaging/Info.plist > "$APP/Contents/Info.plist"
plutil -lint "$APP/Contents/Info.plist" > /dev/null
cp -R packaging/en.lproj packaging/tr.lproj "$APP/Contents/Resources/"
# The filter lists are compiled into the binary; their sources, licences
# and the full licence texts (GPL-3.0 for AdGuard Turkish) ship beside it
# (ADR 0050). The GPL-3.0 list is also copied as a file, unmodified, so
# its source sits next to its licence (security review L8).
mkdir "$APP/Contents/Resources/FilterLists"
cp filter-lists/README.md filter-lists/adguard-turkish.txt "$APP/Contents/Resources/FilterLists/"
cp -R filter-lists/LICENSES "$APP/Contents/Resources/FilterLists/"

step "Compiling the app icon from assets/wong.icon"
# An Icon Composer document (ADR 0052). actool writes Assets.car, which
# holds the light, dark and tinted (mono) renditions macOS switches between,
# and wong.icns for anything that only reads CFBundleIconFile.
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
xcrun actool assets/wong.icon --compile "$APP/Contents/Resources" \
    --platform macosx --minimum-deployment-target 27.0 --app-icon wong \
    --output-partial-info-plist "$WORK/icon-info.plist" > /dev/null

step "Choosing a signing identity"
IDENTITY=${WONG_SIGNING_IDENTITY:-}
if [ -z "$IDENTITY" ]; then
    IDENTITY=$(security find-identity -v -p codesigning | sed -n 's/.*"\(Developer ID Application: [^"]*\)".*/\1/p' | head -n 1)
fi
DISTRIBUTABLE=yes
if [ -z "$IDENTITY" ]; then
    IDENTITY=$(security find-identity -v -p codesigning | sed -n 's/.*"\(Apple Development: [^"]*\)".*/\1/p' | head -n 1)
    DISTRIBUTABLE=no
fi
if [ -z "$IDENTITY" ]; then
    echo "No signing identity found. Install a Developer ID Application certificate." >&2
    exit 1
fi
case "$IDENTITY" in
    "Developer ID Application:"*) ;;
    *) DISTRIBUTABLE=no ;;
esac
echo "Signing with: $IDENTITY"
# A secure timestamp is what notarization needs, so Developer ID builds ask
# Apple's timestamp server for one. Apple Development builds run on this Mac
# only and are never notarized; asking would make the build fail whenever
# that server cannot be reached (seen 2026-11-18 behind a filtering network).
if [ "$DISTRIBUTABLE" = yes ]; then
    TIMESTAMP=--timestamp
else
    TIMESTAMP=--timestamp=none
fi

step "Signing the app (hardened runtime)"
codesign --force --options runtime "$TIMESTAMP" \
    --entitlements packaging/wong.entitlements --sign "$IDENTITY" "$APP"
codesign --verify --strict --verbose=2 "$APP"

step "Creating the disk image"
DMG="$DIST/wong-$VERSION.dmg"
STAGING="$WORK/dmg"
mkdir "$STAGING"
cp -R "$APP" "$STAGING/"
ln -s /Applications "$STAGING/Applications"
rm -f "$DMG"
# ULFO (LZFSE compressed) opens on every supported macOS and is smaller
# than UDZO.
diskutil image create from --format ULFO --volumeName wong "$STAGING" "$DMG" > /dev/null
codesign --force "$TIMESTAMP" --sign "$IDENTITY" "$DMG"

if [ "$DISTRIBUTABLE" = yes ] && [ -n "${WONG_NOTARY_PROFILE:-}" ]; then
    step "Notarizing (this waits for Apple)"
    xcrun notarytool submit "$DMG" --keychain-profile "$WONG_NOTARY_PROFILE" --wait
    xcrun stapler staple "$DMG"
    xcrun stapler staple "$APP"
    step "Gatekeeper assessment"
    spctl --assess --type open --context context:primary-signature --verbose=2 "$DMG"
    spctl --assess --type execute --verbose=2 "$APP"
fi

step "Done"
echo "App: $APP"
echo "Disk image: $DMG"
if [ "$DISTRIBUTABLE" = no ]; then
    echo "NOTE: signed with a development identity; runs on this Mac only."
    echo "      Other Macs need a Developer ID Application signature and notarization."
elif [ -z "${WONG_NOTARY_PROFILE:-}" ]; then
    echo "NOTE: Developer ID signed but not notarized; set WONG_NOTARY_PROFILE to notarize."
fi
