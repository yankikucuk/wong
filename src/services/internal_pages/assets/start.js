/**
 * wong://start, the new tab page (decisions 43 and 45: calm, and pleasant
 * whether it is empty or full).
 *
 * - A search field that wakes the address field in place (the window
 *   answers its special link and loads nothing).
 * - Favourites: the top-level bookmarks as large tiles, each in a quiet
 *   tone of its own drawn from its name (no site is contacted, so letters
 *   stand in for icons).
 * - Recently visited: one small chip per site, secondary to favourites.
 * - Empty: a short card saying how the page fills up, with Import
 *   Bookmarks….
 * - Private windows: a note on what a private window keeps (nothing), and
 *   favourites only.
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
  document.body.classList.toggle("private", isPrivate);
  content.replaceChildren(searchField(data.strings.search, data.focusAddress));

  if (isPrivate) {
    content.append(note("lock", data.strings.privateTitle, data.strings.privateBody));
  }
  const showFavourites = data.sections.favourites;
  const showRecent = data.sections.recent;
  if (showFavourites && data.bookmarks.length > 0) {
    content.append(
      element("h2", { textContent: data.strings.favourites }),
      element("div", { className: "favourites" }, ...data.bookmarks.map((bookmark) => favourite(bookmark.title, bookmark.url))),
    );
  }
  if (showRecent && data.recent.length > 0) {
    content.append(
      element("h2", { textContent: data.strings.recent }),
      element("div", { className: "recent" }, ...data.recent.map((visit) => chip(visit.url))),
    );
  }
  if (!isPrivate && data.bookmarks.length === 0 && data.recent.length === 0) {
    const card = note("star", data.strings.emptyTitle, data.strings.emptyBody);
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
 * A favourite: a large tile in the site's own quiet tone, and its name.
 * @param {string} title
 * @param {string} url
 */
function favourite(title, url) {
  // A short bookmark name reads best; a long page title gives way to the
  // site's name, which fits under the tile. The letter comes from the
  // bookmark's name, so "Wikipedia" is a W even on en.wikipedia.org.
  const site = siteName(url);
  const label = title && title.length <= 12 ? title : site;
  const tile = element("span", { className: "favourite-tile", textContent: initial(title || site) });
  tile.style.setProperty("--hue", String(hue(site)));
  return element("a", { className: "favourite", href: url, title: url }, tile, element("span", { className: "favourite-title", textContent: label }));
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
 * A recently visited site: a small dot in its tone and its host.
 * @param {string} url
 */
function chip(url) {
  const host = displayHost(url);
  const dot = element("span", { className: "chip-dot", textContent: initial(siteName(url)) });
  dot.style.setProperty("--hue", String(hue(siteName(url))));
  return element("a", { className: "chip", href: url, title: url }, dot, element("span", { textContent: host }));
}

/**
 * A short card with a symbol, a title and a sentence.
 * @param {"star" | "lock"} kind
 * @param {string} title
 * @param {string} body
 */
function note(kind, title, body) {
  return element(
    "section",
    { className: `note note-${kind}` },
    symbol(kind),
    element("h3", { textContent: title }),
    element("p", { textContent: body }),
  );
}

/** The first letter or digit of `label`, upper case. */
function initial(label) {
  const match = label.match(/[\p{L}\p{N}]/u);
  return (match ? match[0] : "•").toLocaleUpperCase();
}

/** A stable hue (0–359) for a site, so its tone is the same everywhere. */
function hue(text) {
  let value = 0;
  for (const character of text) {
    value = (value * 31 + character.codePointAt(0)) % 360;
  }
  return value;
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
