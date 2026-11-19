# Bundled filter lists

wong blocks content with these lists, grouped into the categories of
Settings > Privacy (project decision 87, ADR 0050). They ship inside the
app, compiled into the binary unmodified, so the browser never downloads
anything on its own. They change in two ways only:

- `scripts/update-filter-lists.sh` refreshes the files here before a
  release;
- the user's own "Update Lists" button in Settings > Privacy fetches newer
  copies from the same addresses into
  `~/Library/Application Support/wong/FilterLists/`, after size, header,
  filter count, conversion and compile checks (ADR 0050). The app bundle
  is never changed.

| File | Category | Source | Maintainer | Licence |
|------|----------|--------|------------|---------|
| `easylist.txt` | Ads (on by default) | https://easylist.to/easylist/easylist.txt | The EasyList authors | GPL-3.0 or CC BY-SA 3.0 |
| `easyprivacy.txt` | Trackers (on by default) | https://easylist.to/easylist/easyprivacy.txt | The EasyList authors | GPL-3.0 or CC BY-SA 3.0 |
| `easylist-cookie.txt` | Cookie notices | https://secure.fanboy.co.nz/fanboy-cookiemonster.txt | The EasyList authors (Fanboy) | CC BY 3.0 (header); GPL-3.0 or CC BY-SA 3.0 (EasyList licence page) |
| `fanboy-social.txt` | Social widgets | https://easylist.to/easylist/fanboy-social.txt | The EasyList authors (Fanboy) | GPL-3.0 or CC BY-SA 3.0 (header: EasyList licence page) |
| `easylist-newsletters.txt` | Annoyances | https://ublockorigin.github.io/uAssets/thirdparties/easylist-newsletters.txt | The EasyList authors (Fanboy) | GPL-3.0 or CC BY-SA 3.0 (header: EasyList licence page) |
| `easylist-notifications.txt` | Annoyances | https://ublockorigin.github.io/uAssets/thirdparties/easylist-notifications.txt | The EasyList authors (Fanboy) | GPL-3.0 or CC BY-SA 3.0 (header: EasyList licence page) |
| `easylist-chat.txt` | Annoyances | https://ublockorigin.github.io/uAssets/thirdparties/easylist-chat.txt | The EasyList authors | GPL-3.0 or CC BY-SA 3.0 |
| `easylist-annoyances.txt` | Annoyances ("other annoyances") | https://ublockorigin.github.io/uAssets/thirdparties/easylist-annoyances.txt | The EasyList authors | GPL-3.0 or CC BY-SA 3.0 |
| `adguard-turkish.txt` | Turkish sites | https://filters.adtidy.org/extension/safari/filters/13.txt (Safari build) | AdGuard | GPL-3.0 |

The same addresses, titles, maintainers and licences are in
`src/services/content_blocking/catalog.rs`, which Settings > Privacy
shows under "Filter lists".

## Licences

- **EasyList project.** EasyList, EasyPrivacy and the lists hosted with
  them are © The EasyList authors (https://easylist.to/) and dual
  licensed under the GNU General Public License version 3 and the Creative
  Commons Attribution-ShareAlike 3.0 Unported licence, according to
  https://easylist.to/pages/licence.html. wong redistributes them
  unmodified under CC BY-SA 3.0.
- **EasyList Cookie** is the one bundled list whose header says CC BY
  3.0 (http://creativecommons.org/licenses/by/3.0/), while the EasyList
  licence page above covers the whole project. Both statements are
  recorded here; redistributing the unmodified list with attribution
  satisfies either. Fanboy's Social list and the EasyList splits hosted by
  uBlock Origin point to the EasyList licence page in their headers (the
  copies Fanboy hosts of the newsletter and notification lists say CC BY
  3.0, but wong bundles the uBlock Origin copies).
- **AdGuard Turkish** is © AdGuard and licensed under the GNU General
  Public License version 3
  (https://github.com/AdguardTeam/AdguardFilters/blob/master/LICENSE). The
  full licence text is in [`LICENSES/GPL-3.0.txt`](LICENSES/GPL-3.0.txt)
  and ships in `wong.app/Contents/Resources/FilterLists/` with this file
  and an unmodified copy of `adguard-turkish.txt`. The list is distributed
  unmodified, so the list itself is its source.

The conversion to WebKit rules happens at run time and is not
distributed.

## The annoyance lists

Decision 87/3C takes the annoyance lists from the EasyList splits that
uBlock Origin hosts at https://ublockorigin.github.io/uAssets/thirdparties/
(file names from uBlock Origin's `assets.json`). Each split was measured
with wong's converter on 2026-11-19 before it was taken:

| Split | Filters | Network rules | Element hiding rules | Skipped | Same filter in Cookie / Social |
|-------|---------|---------------|----------------------|---------|--------------------------------|
| Newsletter notices | 6,088 | 194 | 3,215 | 9.6% | 1 / 0 |
| Notifications | 1,694 | 497 | 556 | 9.5% | 1 / 0 |
| Chat widgets | 289 | 254 | 16 | 0% | 0 / 0 |
| Other annoyances | 4,043 | 759 | 1,747 | 5.5% | 1 / 3 |

None of them overlaps the Cookie notices or Social widgets lists (at most
3 of thousands of filters are the same), so all four are in. The split
whose subject is outside decision 87 is not bundled.

## Never offered

Acceptable Ads, the Adblock Plus anti-circumvention list, AdGuard Base and
AdGuard Tracking Protection, and uBlock Origin's own lists (decision
87/8A; ADR 0050 says why).

## How they are used

`src/services/content_blocking/filter_converter.rs` turns the Adblock Plus
syntax into WebKit content blocker rules, one category at a time. Filters
WebKit cannot express exactly (regular expressions, scriptlets,
`$redirect`, `$csp`, procedural element hiding, AdGuard's extended CSS and
HTML filtering) are skipped; the counts are printed when a category is
compiled.
