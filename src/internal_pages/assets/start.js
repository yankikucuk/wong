/**
 * wong://start, the new tab page: bookmarks as a grid of tiles and recently
 * visited pages below. Letter badges stand in for site icons, so opening a
 * new tab contacts no website. Private windows open it with `private=1`
 * and get no history.
 */

"use strict";

const content = document.getElementById("content");
const isPrivate = new URLSearchParams(location.search).get("private") === "1";

async function refresh() {
  const data = await loadPageData(isPrivate ? { private: "1" } : {});
  document.documentElement.lang = data.language;
  document.title = data.strings.title;
  content.replaceChildren();

  if (data.bookmarks.length === 0 && data.recent.length === 0) {
    content.append(element("div", { className: "empty", textContent: data.strings.empty }));
    return;
  }
  if (data.bookmarks.length > 0) {
    content.append(
      element("h2", { textContent: data.strings.bookmarks }),
      element("div", { className: "tiles" }, ...data.bookmarks.map((bookmark) => tile(bookmark.title, bookmark.url))),
    );
  }
  if (data.recent.length > 0) {
    content.append(
      element("h2", { textContent: data.strings.recent }),
      element("div", { className: "tiles" }, ...data.recent.map((visit) => tile(visit.title, visit.url))),
    );
  }
}

/**
 * One tile: a large letter badge and the page name.
 * @param {string} title
 * @param {string} url
 */
function tile(title, url) {
  const label = title || displayHost(url);
  const badge = letterBadge(label);
  badge.classList.add("tile-badge");
  return element(
    "a",
    { className: "tile", href: url, title: url },
    badge,
    element("span", { className: "tile-title", textContent: label }),
  );
}

// Coming back to a new tab shows bookmarks added meanwhile.
document.addEventListener("visibilitychange", () => {
  if (document.visibilityState === "visible") refresh();
});

refresh();
