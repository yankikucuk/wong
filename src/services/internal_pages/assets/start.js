/**
 * wong://start, the new tab page (decisions 45, 50, 55 and 65/5; ADR 0041
 * "The new tab page"). It draws, top to bottom:
 *
 * - The clock: hours and minutes in large rounded numerals, in the 24-hour
 *   or 12-hour format the Mac uses (`clock.hour12`, read by the app from
 *   the system), redrawn at each new minute. Switchable off.
 * - The search field: a card that wakes the address field in place (the
 *   window answers its special link and loads nothing). It shows the
 *   address field's live shortcut as a keycap and the first search
 *   shortcuts (`!w !yt …`) as hints. Always shown, so with the clock and
 *   favourites off it is all the page holds.
 * - Favourites: the top-level bookmarks as one row of tiles. A tile shows
 *   the site's own icon when wong keeps one (the icon cache holds icons
 *   of bookmarks and open tabs; the page reads them from `api/icon` and
 *   contacts no site), else the site's initial. Switchable off.
 * - Recently visited: one chip per site, off until switched on.
 * - Empty: a card saying how favourites fill the page, with Import
 *   Bookmarks…. Not shown when favourites are switched off.
 * - Private windows: a card on what a private window keeps (nothing). The
 *   private colours come from `class="private"` on the root element,
 *   which the app serves in the page's HTML.
 * - Customise (not in private windows): switches for the clock,
 *   favourites and recent sites. They are the same settings as Settings >
 *   Tabs > New Tab Page, saved at once.
 *
 * The page asks for its data again whenever it may have changed
 * elsewhere: when it becomes visible, when its window or the pointer comes
 * back to it, and at each new minute while it is shown. It redraws only
 * when the answer differs, so keyboard focus is not disturbed for
 * nothing; when it does redraw, focus returns to the same control.
 *
 * Every link carries `tabIndex = 0`: WebKit leaves links out of the Tab
 * order unless the user turned on "Press Tab to highlight each item", and
 * the page must be usable from the keyboard without that.
 */

"use strict";

const content = document.getElementById("content");
const isPrivate = document.documentElement.classList.contains("private");
const svgNamespace = "http://www.w3.org/2000/svg";

/** Whether the Customise card is open; kept across redraws. */
let customiseOpen = false;
/** The data the page shows now, as text, to skip redraws that change nothing. */
let shownData = "";
/** The timer that redraws the clock at the next minute. */
let clockTimer = 0;

/**
 * Asks for the page's data and redraws the page when it changed.
 */
async function refresh() {
  const data = await loadPageData(isPrivate ? { private: "1" } : {});
  const text = JSON.stringify(data);
  if (text === shownData) return;
  shownData = text;
  draw(data);
}

/**
 * Builds the page from `data`, keeping keyboard focus on the same control.
 * @param {any} data The page data (`routes.rs`, `Page::Start`).
 */
function draw(data) {
  document.documentElement.lang = data.language;
  document.title = data.strings.title;
  const focused = document.activeElement && document.activeElement.dataset ? document.activeElement.dataset.focus : undefined;

  const sections = data.sections;
  const showFavourites = sections.favourites && data.bookmarks.length > 0;
  const showRecent = sections.recent && data.recent.length > 0;
  const parts = [];

  window.clearTimeout(clockTimer);
  document.body.classList.toggle("has-clock", sections.clock);
  if (sections.clock) {
    parts.push(clock(data.language, data.clock.hour12));
  }
  parts.push(searchField(data));
  if (showFavourites) {
    parts.push(element("nav", { className: "favourites", "aria-label": data.strings.favourites }, ...data.bookmarks.map(favourite)));
  }
  if (isPrivate) {
    parts.push(card("lock", null, data.strings.privateBody, "private-card"));
  }
  if (showRecent) {
    parts.push(
      element("h2", { className: "start-heading", textContent: data.strings.recent }),
      element("div", { className: "recent" }, ...data.recent.map(chip)),
    );
  }
  // Favourites on but none yet: say how the page fills up (unless recent
  // sites fill it). With favourites switched off there is nothing to explain.
  if (!isPrivate && sections.favourites && data.bookmarks.length === 0 && !showRecent) {
    const empty = card("star", data.strings.emptyTitle, data.strings.emptyBody, "empty-card");
    empty.querySelector(".start-card-text").append(element("a", { className: "button primary", href: data.importBookmarks, textContent: data.strings.importBookmarks, "data-focus": "import", tabIndex: 0 }));
    parts.push(empty);
  }
  if (!isPrivate) {
    parts.push(customise(data));
  }
  content.replaceChildren(...parts);

  if (focused) {
    const again = content.querySelector(`[data-focus="${CSS.escape(focused)}"]`);
    if (again) again.focus();
  }
}

/**
 * The clock, drawn now and again at each new minute.
 * @param {string} language The page's language, for the time format.
 * @param {boolean} hour12 Whether the Mac uses a 12-hour clock.
 * @returns {HTMLElement}
 */
function clock(language, hour12) {
  const format = new Intl.DateTimeFormat(language, {
    hour: hour12 ? "numeric" : "2-digit",
    minute: "2-digit",
    hourCycle: hour12 ? "h12" : "h23",
  });
  const time = element("time", { className: "clock" });
  const tick = () => {
    const now = new Date();
    time.textContent = format.format(now);
    time.dateTime = now.toISOString();
    const untilNextMinute = 60000 - (now.getSeconds() * 1000 + now.getMilliseconds());
    clockTimer = window.setTimeout(() => {
      tick();
      // A good moment to notice changes made elsewhere. A page in a tab
      // that is not shown waits: becoming visible asks anyway, and every
      // ask has the app read the library on its main thread.
      if (document.visibilityState === "visible") refresh();
    }, untilNextMinute + 50);
  };
  tick();
  return time;
}

/**
 * The search field: a card that looks like a field; a click focuses the
 * real address field. Its hints are the address field's shortcut (none
 * when the user removed it) and the first search shortcuts.
 * @param {any} data The page data.
 * @returns {HTMLElement}
 */
function searchField(data) {
  const hints = element("span", { className: "search-hints", "aria-hidden": "true" });
  if (data.searchShortcuts.length > 0) {
    hints.append(
      element(
        "span",
        { className: "bangs", title: `${data.strings.searchShortcuts}: ${data.searchShortcuts.join(" ")}` },
        ...data.searchShortcuts.map((trigger) => element("span", { className: "bang", textContent: trigger })),
      ),
    );
  }
  if (data.addressKeys) {
    hints.append(element("kbd", { className: "keycap", textContent: data.addressKeys }));
  }
  return element(
    "a",
    { className: "search-card", href: data.focusAddress, "aria-label": data.strings.search, "data-focus": "search", tabIndex: 0 },
    symbol("search"),
    element("span", { className: "search-placeholder", textContent: data.strings.search }),
    hints,
  );
}

/**
 * A favourite: a tile with the site's icon, and its name under it.
 * @param {{ title: string, url: string, icon: string | null, plate: boolean }} bookmark
 * @returns {HTMLElement}
 */
function favourite(bookmark) {
  // A short bookmark name reads best; a long page title gives way to the
  // site's name, which fits under the tile. The letter comes from the
  // bookmark's name, so "Wikipedia" is a W even on en.wikipedia.org.
  const site = siteName(bookmark.url);
  const label = bookmark.title && bookmark.title.length <= 14 ? bookmark.title : site;
  const tile = element("span", { className: "favourite-tile" }, siteMark(bookmark.icon, bookmark.title || site, bookmark.plate));
  return element(
    "a",
    { className: "favourite", href: bookmark.url, title: bookmark.url, "data-focus": `favourite ${bookmark.url}`, tabIndex: 0 },
    tile,
    element("span", { className: "favourite-title", textContent: label }),
  );
}

/**
 * A recently visited site: its icon or initial, and its host.
 * @param {{ url: string, icon: string | null, plate: boolean }} visit
 * @returns {HTMLElement}
 */
function chip(visit) {
  return element(
    "a",
    { className: "chip", href: visit.url, title: visit.url, "data-focus": `recent ${visit.url}`, tabIndex: 0 },
    siteMark(visit.icon, siteName(visit.url), visit.plate),
    element("span", { textContent: displayHost(visit.url) }),
  );
}

/**
 * A card with an icon tile, an optional title and a sentence (the empty
 * page, the private window's note).
 * @param {"star" | "lock"} glyph
 * @param {string | null} title
 * @param {string} body
 * @param {string} kind An extra class for the card.
 * @returns {HTMLElement}
 */
function card(glyph, title, body, kind) {
  const tile = element("span", { className: "icon-tile", "aria-hidden": "true" }, symbol(glyph));
  const text = element("div", { className: "start-card-text" });
  if (title) text.append(element("h2", { className: "start-card-title", textContent: title }));
  text.append(element("p", { textContent: body }));
  return element("section", { className: `start-card ${kind}` }, tile, text);
}

/**
 * The Customise button and its card: one switch per section, the same
 * settings as Settings > Tabs > New Tab Page. A change is saved at once
 * and the page redrawn.
 * @param {any} data The page data (strings and current sections).
 * @returns {HTMLElement}
 */
function customise(data) {
  const chosen = { ...data.sections };
  const panel = element("div", { className: "customise-card", id: "customise-card", hidden: !customiseOpen, role: "group", "aria-label": data.strings.customise });
  for (const [key, label] of [["clock", data.strings.clock], ["favourites", data.strings.favourites], ["recent", data.strings.recent]]) {
    const box = element("input", { type: "checkbox", className: "switch", role: "switch", checked: chosen[key], id: `section-${key}`, "data-focus": `switch ${key}` });
    box.addEventListener("change", async () => {
      chosen[key] = box.checked;
      await performAction({ op: "sections", clock: chosen.clock ? 1 : 0, favourites: chosen.favourites ? 1 : 0, recent: chosen.recent ? 1 : 0 });
      await refresh();
    });
    panel.append(element("label", { className: "switch-row", htmlFor: `section-${key}` }, element("span", { textContent: label }), box));
  }
  const button = element("button", {
    className: "button customise-button",
    textContent: data.strings.customise,
    "aria-expanded": String(customiseOpen),
    "aria-controls": "customise-card",
    "data-focus": "customise",
  });
  button.addEventListener("click", () => setCustomiseOpen(!customiseOpen));
  const corner = element("div", { className: "customise" }, panel, button);
  // Esc closes the card and gives focus back to its button.
  corner.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && customiseOpen) {
      setCustomiseOpen(false);
      button.focus();
    }
  });
  return corner;
}

/**
 * Opens or closes the Customise card that is on the page now.
 * @param {boolean} open
 */
function setCustomiseOpen(open) {
  customiseOpen = open;
  const panel = document.getElementById("customise-card");
  const button = document.querySelector(".customise-button");
  if (panel) panel.hidden = !open;
  if (button) button.setAttribute("aria-expanded", String(open));
}

/**
 * The site's name for a tile's caption and letter: the host without
 * "www." and without a short first label such as "en." or "m.", so
 * en.wikipedia.org reads "wikipedia.org".
 * @param {string} url
 * @returns {string}
 */
function siteName(url) {
  const parts = displayHost(url).split(".");
  if (parts.length > 2 && parts[0].length <= 3) parts.shift();
  return parts.join(".");
}

/**
 * A small line drawing in the shared `.glyph` style (no external images
 * on this page).
 * @param {"search" | "star" | "lock"} name
 * @returns {SVGElement}
 */
function symbol(name) {
  const shapes = {
    search: [["circle", { cx: 10.5, cy: 10.5, r: 6.5 }], ["line", { x1: 15.3, y1: 15.3, x2: 20, y2: 20 }]],
    star: [["path", { d: "M12 3.6l2.6 5.3 5.8.8-4.2 4.1 1 5.8-5.2-2.7-5.2 2.7 1-5.8-4.2-4.1 5.8-.8z" }]],
    lock: [["rect", { x: 5, y: 10.5, width: 14, height: 10, rx: 2.5 }], ["path", { d: "M8.2 10.5V7.8a3.8 3.8 0 0 1 7.6 0v2.7" }]],
  };
  const drawing = document.createElementNS(svgNamespace, "svg");
  drawing.setAttribute("viewBox", "0 0 24 24");
  drawing.setAttribute("class", `glyph glyph-${name}`);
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

// Changes made elsewhere (Settings, a new bookmark) show when the page is
// looked at again: the tab comes to the front, its window becomes key, or
// the pointer comes back from another window.
document.addEventListener("visibilitychange", () => {
  if (document.visibilityState === "visible") refresh();
});
window.addEventListener("focus", () => refresh());
// A click elsewhere closes the Customise card, as a popover would.
document.addEventListener("pointerdown", (event) => {
  if (customiseOpen && !event.target.closest(".customise")) setCustomiseOpen(false);
});
document.documentElement.addEventListener("pointerenter", () => refresh());

refresh();
