/**
 * wong://start, the new tab page (decision 43: calm): a search field that
 * focuses the address field, bookmarks as a grid of tiles and recently
 * visited sites below, each site once. Neutral letter tiles stand in for
 * site icons, so opening a new tab contacts no website. Private windows
 * open it with `private=1` and get no history.
 */

"use strict";

const content = document.getElementById("content");
const isPrivate = new URLSearchParams(location.search).get("private") === "1";

async function refresh() {
  const data = await loadPageData(isPrivate ? { private: "1" } : {});
  document.documentElement.lang = data.language;
  document.title = data.strings.title;
  content.replaceChildren(searchField(data.strings.search, data.focusAddress));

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
      element("div", { className: "tiles" }, ...data.recent.map((visit) => tile(displayHost(visit.url), visit.url))),
    );
  }
}

/**
 * Looks like a search field; a click focuses the real address field (the
 * window answers the special link and loads nothing).
 * @param {string} placeholder
 * @param {string} focusAddress
 */
function searchField(placeholder, focusAddress) {
  const field = element("a", { className: "search-field", href: focusAddress });
  // A magnifying glass drawn inline (no external images on this page).
  const svgNamespace = "http://www.w3.org/2000/svg";
  const glass = document.createElementNS(svgNamespace, "svg");
  glass.setAttribute("viewBox", "0 0 20 20");
  glass.setAttribute("class", "search-symbol");
  glass.setAttribute("aria-hidden", "true");
  const lens = document.createElementNS(svgNamespace, "circle");
  lens.setAttribute("cx", "8.5");
  lens.setAttribute("cy", "8.5");
  lens.setAttribute("r", "5.5");
  const handle = document.createElementNS(svgNamespace, "line");
  handle.setAttribute("x1", "12.5");
  handle.setAttribute("y1", "12.5");
  handle.setAttribute("x2", "17");
  handle.setAttribute("y2", "17");
  glass.append(lens, handle);
  field.append(glass, element("span", { textContent: placeholder }));
  return field;
}

/**
 * One tile: a neutral letter badge and the page name.
 * @param {string} title
 * @param {string} url
 */
function tile(title, url) {
  const label = title || displayHost(url);
  const badge = letterBadge(label);
  // Calm: the same neutral surface for every site instead of a colour each.
  badge.style.background = "";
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
