/**
 * wong://start, the new tab page (decisions 45 and 55: calm, neutral, the
 * sites' own icons the only colour).
 *
 * - A search field that wakes the address field in place (the window
 *   answers its special link and loads nothing).
 * - Favourites: the top-level bookmarks as one row of tiles. A tile shows
 *   the site's own icon when wong keeps one (the icon cache holds icons
 *   of bookmarks and open tabs; the page reads them from `api/icon` and
 *   contacts no site), else the site's initial.
 * - Recently visited: one small chip per site. Off until it is switched
 *   on in Customise.
 * - Empty: a short card saying how the page fills up, with Import
 *   Bookmarks….
 * - Private windows: one line on what a private window keeps (nothing),
 *   and favourites only. The private colours come from the `private`
 *   class the app puts on the body.
 * - Customise (decision 50): switches for each section, saved in the
 *   settings so they survive restarts and updates.
 */

"use strict";

const content = document.getElementById("content");
const isPrivate = new URLSearchParams(location.search).get("private") === "1";
const svgNamespace = "http://www.w3.org/2000/svg";
/** Whether the Customise card is open; kept across redraws. */
let customiseOpen = false;

async function refresh() {
  const data = await loadPageData(isPrivate ? { private: "1" } : {});
  document.documentElement.lang = data.language;
  document.title = data.strings.title;
  content.replaceChildren(searchField(data.strings.search, data.focusAddress));

  const showFavourites = data.sections.favourites && data.bookmarks.length > 0;
  const showRecent = data.sections.recent && data.recent.length > 0;
  if (showFavourites) {
    content.append(element("div", { className: "favourites" }, ...data.bookmarks.map(favourite)));
  }
  if (isPrivate) {
    content.append(element("section", { className: "private-note" }, symbol("lock"), element("p", { textContent: data.strings.privateBody })));
  }
  if (showRecent) {
    content.append(
      element("h2", { textContent: data.strings.recent }),
      element("div", { className: "recent" }, ...data.recent.map(chip)),
    );
  }
  // Without favourites the page would be a lone search field: say how it
  // fills up (unless recent sites were switched on and fill it).
  if (!isPrivate && data.bookmarks.length === 0 && !showRecent) {
    const card = note(data.strings.emptyTitle, data.strings.emptyBody);
    card.append(element("a", { className: "note-action", href: data.importBookmarks, textContent: data.strings.importBookmarks }));
    content.append(card);
  }
  if (!isPrivate) {
    content.append(customise(data));
  }
}

/**
 * The Customise button and its card: one switch per section. A change is
 * saved at once and the page redrawn.
 * @param {any} data The page data (strings and current sections).
 */
function customise(data) {
  const card = element("div", { className: "customise-card", hidden: !customiseOpen });
  const sections = { favourites: data.sections.favourites, recent: data.sections.recent };
  for (const [key, label] of [["favourites", data.strings.favourites], ["recent", data.strings.recent]]) {
    const box = element("input", { type: "checkbox", checked: sections[key], id: `section-${key}` });
    box.addEventListener("change", async () => {
      sections[key] = box.checked;
      await performAction({ op: "sections", favourites: sections.favourites ? 1 : 0, recent: sections.recent ? 1 : 0 });
      await refresh();
    });
    card.append(element("label", { htmlFor: `section-${key}` }, box, label));
  }
  const button = element("button", { className: "customise-button", textContent: data.strings.customise, "aria-expanded": String(customiseOpen) });
  button.addEventListener("click", () => {
    customiseOpen = !customiseOpen;
    card.hidden = !customiseOpen;
    button.setAttribute("aria-expanded", String(customiseOpen));
  });
  return element("div", { className: "customise" }, card, button);
}

/**
 * Looks like a search field; a click focuses the real address field.
 * @param {string} placeholder
 * @param {string} focusAddress
 */
function searchField(placeholder, focusAddress) {
  return element("a", { className: "search-field", href: focusAddress }, symbol("search"), element("span", { textContent: placeholder }));
}

/**
 * A favourite: a tile with the site's icon, and its name under it.
 * @param {{ title: string, url: string, icon: string | null }} bookmark
 */
function favourite(bookmark) {
  // A short bookmark name reads best; a long page title gives way to the
  // site's name, which fits under the tile. The letter comes from the
  // bookmark's name, so "Wikipedia" is a W even on en.wikipedia.org.
  const site = siteName(bookmark.url);
  const label = bookmark.title && bookmark.title.length <= 12 ? bookmark.title : site;
  const tile = element("span", { className: "favourite-tile" }, siteMark(bookmark.icon, bookmark.title || site));
  return element("a", { className: "favourite", href: bookmark.url, title: bookmark.url }, tile, element("span", { className: "favourite-title", textContent: label }));
}

/**
 * What stands for a site: its own icon when wong keeps one, else the
 * first letter of `name`. An icon that fails to load gives way to the
 * letter.
 * @param {string | null} icon Where the cached icon is (`api/icon?host=…`).
 * @param {string} name
 */
function siteMark(icon, name) {
  const letter = element("span", { className: "site-letter", textContent: initial(name) });
  if (!icon) return letter;
  const image = element("img", { className: "site-icon", alt: "", src: icon });
  image.addEventListener("error", () => image.replaceWith(letter));
  return image;
}

/**
 * The host without "www." and without a short language or mobile prefix
 * ("en.", "m."), so en.wikipedia.org reads wikipedia.org.
 * @param {string} url
 */
function siteName(url) {
  const parts = displayHost(url).split(".");
  if (parts.length > 2 && parts[0].length <= 3) parts.shift();
  return parts.join(".");
}

/**
 * A recently visited site: its icon or initial, and its host.
 * @param {{ url: string, icon: string | null }} visit
 */
function chip(visit) {
  return element(
    "a",
    { className: "chip", href: visit.url, title: visit.url },
    siteMark(visit.icon, siteName(visit.url)),
    element("span", { textContent: displayHost(visit.url) }),
  );
}

/**
 * A short card with a symbol, a title and a sentence, for the empty page.
 * @param {string} title
 * @param {string} body
 */
function note(title, body) {
  return element(
    "section",
    { className: "note" },
    symbol("star"),
    element("h3", { textContent: title }),
    element("p", { textContent: body }),
  );
}

/** The first letter or digit of `label`, upper case. */
function initial(label) {
  const match = label.match(/[\p{L}\p{N}]/u);
  return (match ? match[0] : "•").toLocaleUpperCase();
}

/**
 * A small line drawing (no external images on this page).
 * @param {"search" | "star" | "lock"} name
 */
function symbol(name) {
  const shapes = {
    search: [["circle", { cx: 8.5, cy: 8.5, r: 5.5 }], ["line", { x1: 12.5, y1: 12.5, x2: 17, y2: 17 }]],
    star: [["path", { d: "M10 2.8l2.2 4.6 5 .7-3.6 3.5.9 5-4.5-2.4-4.5 2.4.9-5L2.8 8.1l5-.7z" }]],
    lock: [["rect", { x: 4, y: 9, width: 12, height: 8.5, rx: 2 }], ["path", { d: "M6.8 9V6.6a3.2 3.2 0 0 1 6.4 0V9" }]],
  };
  const drawing = document.createElementNS(svgNamespace, "svg");
  drawing.setAttribute("viewBox", "0 0 20 20");
  drawing.setAttribute("class", `symbol symbol-${name}`);
  drawing.setAttribute("aria-hidden", "true");
  for (const [tag, attributes] of shapes[name]) {
    const shape = document.createElementNS(svgNamespace, tag);
    for (const [key, value] of Object.entries(attributes)) {
      shape.setAttribute(key, String(value));
    }
    drawing.append(shape);
  }
  return drawing;
}

// Coming back to a new tab shows bookmarks added meanwhile.
document.addEventListener("visibilitychange", () => {
  if (document.visibilityState === "visible") refresh();
});

refresh();
