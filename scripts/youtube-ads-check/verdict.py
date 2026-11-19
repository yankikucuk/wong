"""Reads the runs of the YouTube ads release check and says whether it passed.

Usage: python3 -I verdict.py <runs.jsonl> <expected label>...

A run with the category on ("full") passes when no ad was seen, YouTube
showed no warning, no ad card was visible and, for a video, the video
played for at least ten seconds. Baseline runs (the category off) are
only reported: they show whether YouTube still served ads to the test at
all, which a pass with the category on needs to mean anything.
Every expected label must have a run: a run that crashed and wrote
nothing fails the check instead of being skipped. Exits 1 when any run
with the category on failed or any expected run is missing.
"""

import json
import sys


def problems_of(run: dict) -> list[str]:
    """What is wrong with one run with the category on; empty when it passed."""
    if "error" in run:
        return [f"error: {run['error']}"]
    problems = []
    if run["ad_seen"]:
        problems.append(f"an ad played ({run['ad_seconds']} s)")
    if run["warning_seen"]:
        problems.append("YouTube showed a warning")
    if run["ad_cards_visible_max"] > 0:
        problems.append(f"{run['ad_cards_visible_max']} ad cards visible")
    is_video = "/watch" in run["url"]
    if is_video and not run["playback_ok"]:
        problems.append(f"the video did not play ({run['content_seconds_played']} s)")
    if run["consent_seen"]:
        problems.append("stopped at the consent page; the result says nothing")
    return problems


def read_runs(path: str) -> list[dict]:
    """The runs in `path`; a line that is not JSON counts as a failed run."""
    runs = []
    with open(path, encoding="utf-8") as lines:
        for line in lines:
            if not line.strip():
                continue
            try:
                runs.append(json.loads(line))
            except json.JSONDecodeError:
                runs.append({"label": "?", "error": f"unreadable line: {line.strip()[:80]}"})
    return runs


def main(path: str, expected: list[str]) -> int:
    runs = read_runs(path)
    failed = 0
    found = {run.get("label") for run in runs}
    for label in expected:
        if label not in found:
            failed += 1
            print(f"FAIL {label}: no result (the run crashed or never ran)")
    for run in runs:
        label = run.get("label", "?")
        if run.get("mode") == "baseline":
            seen = "an ad played" if run.get("ad_seen") else "no ad played"
            print(f"INFO {label}: without the category {seen}")
            continue
        problems = problems_of(run)
        if problems:
            failed += 1
            print(f"FAIL {label}: " + "; ".join(problems))
        else:
            print(f"PASS {label}: no ad, played {run['content_seconds_played']} s")
    print("Release check passed." if failed == 0 else f"Release check FAILED ({failed} runs).")
    return 1 if failed else 0


if __name__ == "__main__":
    if len(sys.argv) < 3:
        sys.exit("usage: verdict.py <runs.jsonl> <expected label>...")
    sys.exit(main(sys.argv[1], sys.argv[2:]))
