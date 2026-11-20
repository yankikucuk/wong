#!/bin/sh
# Downloads the latest copies of every bundled filter list into
# filter-lists/ (project decision 87, ADR 0050).
#
# The lists ship inside the app. The browser downloads nothing by itself;
# the only other way a list changes is the user's own "Update Lists"
# button in Settings > Privacy. Run this before a release, then
# `cargo test` (the tests check every list still converts within
# WebKit's limits and still carries the title wong expects) and commit
# the result.
#
# Each line below is "<file> <address>". The addresses are the same ones
# the browser's update button uses (`catalog::LISTS` in
# src/services/content_blocking/catalog.rs); keep both
# in step. Lists that are never offered (decision 87, 8A) are not here.
#
# Usage: scripts/update-filter-lists.sh
set -eu

cd "$(dirname "$0")/../filter-lists"

LISTS='
easylist.txt https://easylist.to/easylist/easylist.txt
easyprivacy.txt https://easylist.to/easylist/easyprivacy.txt
easylist-cookie.txt https://secure.fanboy.co.nz/fanboy-cookiemonster.txt
fanboy-social.txt https://easylist.to/easylist/fanboy-social.txt
easylist-newsletters.txt https://ublockorigin.github.io/uAssets/thirdparties/easylist-newsletters.txt
easylist-notifications.txt https://ublockorigin.github.io/uAssets/thirdparties/easylist-notifications.txt
easylist-chat.txt https://ublockorigin.github.io/uAssets/thirdparties/easylist-chat.txt
easylist-annoyances.txt https://ublockorigin.github.io/uAssets/thirdparties/easylist-annoyances.txt
adguard-turkish.txt https://filters.adtidy.org/extension/safari/filters/13.txt
'

# A download that fails half way must not stay next to the lists.
trap 'rm -f ./*.download' EXIT

echo "$LISTS" | while read -r file address; do
    [ -n "$file" ] || continue
    # https only; redirects are not followed, so a list can only come
    # from the host named above.
    curl --fail --silent --show-error --proto '=https' \
        --output "$file.download" "$address"
    mv "$file.download" "$file"
    title=$(grep -m1 '^! Title:' "$file" || echo '! Title: (none)')
    printf '%s: %s\n' "$file" "${title#! Title: }"
done
