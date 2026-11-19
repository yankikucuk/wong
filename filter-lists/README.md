# Bundled filter lists

wong blocks trackers and ads with these lists. They ship inside the app so
the browser never downloads anything on its own; they are refreshed by
running `scripts/update-filter-lists.sh` and releasing a new version.

| File | Source | Purpose |
|------|--------|---------|
| `easylist.txt` | https://easylist.to/easylist/easylist.txt | Ads |
| `easyprivacy.txt` | https://easylist.to/easylist/easyprivacy.txt | Trackers |

## Licence

EasyList and EasyPrivacy are © The EasyList authors
(https://easylist.to/) and dual licensed under the GNU General Public
License version 3 and the Creative Commons Attribution-ShareAlike 3.0
Unported licence (https://easylist.to/pages/licence.html). wong
redistributes them unmodified under CC BY-SA 3.0; the conversion to WebKit
rules happens at run time.

## How they are used

`src/services/content_blocking/filter_converter.rs` turns the Adblock Plus syntax into
WebKit content blocker rules. Filters WebKit cannot express exactly (regular
expressions, scriptlets, `$redirect`, `$csp`, procedural element hiding) are
skipped; the count is printed at the first launch after an update.
