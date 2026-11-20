#!/bin/sh
# The release check of the "YouTube ads" category (ADR 0051). Run it by
# hand before every release; it is never part of `cargo test`.
#
#   scripts/youtube-ads-check/run.sh            offline check + three-video check
#   scripts/youtube-ads-check/run.sh offline    offline check only (no network)
#   scripts/youtube-ads-check/run.sh baseline   also run each video without
#                                               the category, to see that the
#                                               videos still get ads at all
#
# The video runs load real youtube.com pages: each one is a fresh,
# non-persistent, signed-out web view, muted. Results go to a new folder
# under $TMPDIR (printed at the end), never into the repository.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
repository=$(cd "$here/../.." && pwd)
script="$repository/src/services/content_blocking/youtube_ads/youtube-ads.js"
what=${1:-videos}
# A mistyped mode must not fall through to the network check.
case "$what" in
    videos | offline | baseline) ;;
    *)
        echo "usage: $0 [offline | baseline]" >&2
        exit 64
        ;;
esac

echo "== Offline check of the page script"
node "$here/offline-check.mjs" "$script"
[ "$what" = offline ] && exit 0

results=$(mktemp -d "${TMPDIR:-/tmp}/youtube-ads-check.XXXXXX")
mkdir -p "$results/shots"
# A name of its own: WebKit and the system name a process's folders in
# ~/Library after its executable, so nothing it might leave there can be
# mistaken for wong's or anyone else's.
probe="$results/wong-ytprobe"
# The probe's home folder for everything the system resolves through it
# (caches, preferences); the results folder, not ~/Library.
CFFIXED_USER_HOME="$results/home"
export CFFIXED_USER_HOME
mkdir -p "$CFFIXED_USER_HOME"

# Removes anything the probe still left under the real ~/Library (WebKit
# may resolve some folders without the home above) and says so. Called by
# the EXIT trap below.
# shellcheck disable=SC2329
clean_library() {
    for leftover in "$HOME/Library/Caches/wong-ytprobe" "$HOME/Library/WebKit/wong-ytprobe" \
        "$HOME/Library/HTTPStorages/wong-ytprobe" "$HOME/Library/HTTPStorages/wong-ytprobe.binarycookies" \
        "$HOME/Library/Preferences/wong-ytprobe.plist" "$HOME/Library/Saved Application State/wong-ytprobe.savedState"; do
        if [ -e "$leftover" ]; then
            echo "removed $leftover"
            rm -rf "$leftover"
        fi
    done
}
trap clean_library EXIT
echo "== Building ytprobe"
swiftc -O -swift-version 5 -o "$probe" "$here/ytprobe.swift"

# The research videos (ADR 0051, "Release checklist"): two music videos,
# which get a pre-roll for nearly every signed-out viewer, and a 25-minute
# video, which also has mid-roll breaks. Then a search page for ad cards.
music_one='https://www.youtube.com/watch?v=dQw4w9WgXcQ'
music_two='https://www.youtube.com/watch?v=kJQP7kiw5Fk'
long_video='https://www.youtube.com/watch?v=0e3GPea1Tyg'
search='https://www.youtube.com/results?search_query=laptop'

# Every run the verdict expects; a label missing from runs.jsonl fails it.
expected=""
# The runs whose ytprobe failed (crashed, or could not set up).
failed_runs=""

# run <label> <mode> <address> <seconds> [--feed]
# The probe writes into a file of its own first, so the status checked
# is its own (a pipe into tee would report tee's).
run() {
    label=$1 mode=$2 address=$3 seconds=$4
    shift 4
    expected="$expected $label"
    printf '%s\t%s\t%s\t%ss\t%s\n' "$(date -u +%FT%TZ)" "$label" "$mode" "$seconds" "$address" \
        >> "$results/network-log.tsv"
    if ! "$probe" --repository "$repository" --mode "$mode" --url "$address" --label "$label" \
        --seconds "$seconds" --shots "$results/shots" "$@" > "$results/$label.json"; then
        failed_runs="$failed_runs $label"
    fi
    cat "$results/$label.json"
    cat "$results/$label.json" >> "$results/runs.jsonl"
}

echo "== Three-video check (category on: rules and script)"
if [ "$what" = baseline ]; then
    run music-one-baseline baseline "$music_one" 60
fi
run music-one full "$music_one" 60
run music-two full "$music_two" 60
if [ "$what" = baseline ]; then
    run long-baseline baseline "$long_video" 90
fi
run long full "$long_video" 90
run search full "$search" 30 --feed

echo "== Verdict"
echo "Results, screenshots and the network log: $results"
verdict=0
# The labels are single words; they are split on purpose.
# shellcheck disable=SC2086
python3 -I "$here/verdict.py" "$results/runs.jsonl" $expected || verdict=1
if [ -n "$failed_runs" ]; then
    echo "FAIL ytprobe did not finish:$failed_runs"
    verdict=1
fi
exit "$verdict"
