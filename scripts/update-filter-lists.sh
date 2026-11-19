#!/bin/sh
# Downloads the latest EasyList and EasyPrivacy into filter-lists/.
#
# The browser itself never fetches lists (privacy baseline); run this before
# a release, then `cargo test` (the converter test checks the new lists stay
# within WebKit's limits) and commit the result.
set -eu

cd "$(dirname "$0")/../filter-lists"
# A download that fails half way must not stay next to the lists.
trap 'rm -f easylist.txt.download easyprivacy.txt.download' EXIT
for list in easylist easyprivacy; do
    curl --fail --silent --show-error --location \
        --output "$list.txt.download" "https://easylist.to/easylist/$list.txt"
    mv "$list.txt.download" "$list.txt"
    printf '%s: %s\n' "$list" "$(grep -m1 '^! Version:' "$list.txt")"
done
