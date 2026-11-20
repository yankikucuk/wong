/**
 * wong://history: visits grouped by day, with search and per-visit delete.
 *
 * The list is read in parts: the newest visits first, and the next part
 * when the reader nears the end, so the whole history can be reached and
 * no request builds thousands of rows. A deleted visit's row is taken out
 * in place; the list is not built again for it.
 */

"use strict";

/** Delay between the last keystroke and the search request. */
const SEARCH_DELAY_MILLISECONDS = 150;

/** How close to the end of the page, in pixels, the next part is asked for. */
const LOAD_MORE_DISTANCE = 800;

/** Coming back to the tab reloads the list only this close to its top. */
const REFRESH_SCROLL_LIMIT = 200;

const titleElement = document.getElementById("title");
const searchField = document.getElementById("search");
const content = document.getElementById("content");

let searchTimer = 0;

/**
 * What is on the page now. `generation` counts the fresh starts, so an
 * answer that belongs to an earlier search is dropped when it arrives.
 */
const shown = {
  generation: 0,
  strings: {},
  language: "en",
  /** The day heading the last row is under, and that day's list. */
  day: "",
  list: null,
  /** The last visit shown: where the next part continues. */
  lastEntry: null,
  hasMore: false,
  loadingMore: false,
};

/**
 * Starts the list anew for the current search text.
 */
async function refresh() {
  const generation = ++shown.generation;
  const data = await loadPageData({ q: searchField.value });
  if (generation !== shown.generation) return;
  document.documentElement.lang = data.language;
  document.title = data.strings.title;
  titleElement.textContent = data.strings.title;
  searchField.placeholder = data.strings.search;
  shown.strings = data.strings;
  shown.language = data.language;
  shown.day = "";
  shown.list = null;
  shown.lastEntry = null;
  shown.loadingMore = false;
  content.replaceChildren();
  appendEntries(data);
  showEmptyNoteIfEmpty();
  loadMoreIfNearEnd();
}

/**
 * Asks for the visits after the last one shown, when there are more and
 * the reader is near the end of the page.
 */
async function loadMoreIfNearEnd() {
  const distanceToEnd = document.documentElement.scrollHeight - (window.scrollY + window.innerHeight);
  if (!shown.hasMore || shown.loadingMore || !shown.lastEntry || distanceToEnd > LOAD_MORE_DISTANCE) {
    return;
  }
  const generation = shown.generation;
  shown.loadingMore = true;
  let data;
  try {
    data = await loadPageData({
      q: searchField.value,
      before: `${shown.lastEntry.visitedAt}.${shown.lastEntry.id}`,
    });
  } finally {
    if (generation === shown.generation) shown.loadingMore = false;
  }
  if (generation !== shown.generation) return;
  appendEntries(data);
  // A tall window may have room for another part.
  loadMoreIfNearEnd();
}

/**
 * Adds a part of the list under the rows already shown.
 * @param {{hasMore: boolean,
 *   entries: {id: number, url: string, title: string, visitedAt: number}[]}} data
 */
function appendEntries(data) {
  const dayFormat = new Intl.DateTimeFormat(shown.language, { weekday: "long", day: "numeric", month: "long" });
  const timeFormat = new Intl.DateTimeFormat(shown.language, { hour: "2-digit", minute: "2-digit" });
  for (const entry of data.entries) {
    const visited = new Date(entry.visitedAt * 1000);
    const day = dayLabel(visited, dayFormat, shown.strings);
    if (day !== shown.day || !shown.list) {
      shown.day = day;
      shown.list = element("div", { className: "card" });
      content.append(element("h2", { className: "section-header", textContent: day }), shown.list);
    }
    shown.list.append(historyRow(entry, timeFormat.format(visited), shown.strings));
    shown.lastEntry = entry;
  }
  shown.hasMore = data.hasMore === true && data.entries.length > 0;
}

/** Says that there is nothing to list, when that is so. */
function showEmptyNoteIfEmpty() {
  if (content.childElementCount > 0) return;
  const message = searchField.value ? shown.strings.noResults : shown.strings.empty;
  content.append(element("div", { className: "empty-state", textContent: message }));
}

/**
 * "Today", "Yesterday" or a formatted date.
 * @param {Date} date
 * @param {Intl.DateTimeFormat} dayFormat
 * @param {Record<string, string>} strings
 * @returns {string}
 */
function dayLabel(date, dayFormat, strings) {
  const startOfToday = new Date();
  startOfToday.setHours(0, 0, 0, 0);
  // Rounded, not cut off: across a clock change two local midnights are
  // 23 or 25 hours apart, and 23 hours cut off made yesterday "today".
  const daysAgo = Math.round((startOfToday - startOfDay(date)) / 86_400_000);
  if (daysAgo === 0) return strings.today;
  if (daysAgo === 1) return strings.yesterday;
  return dayFormat.format(date);
}

/**
 * Local midnight at the start of `date`'s day.
 * @param {Date} date
 * @returns {Date}
 */
function startOfDay(date) {
  const copy = new Date(date);
  copy.setHours(0, 0, 0, 0);
  return copy;
}

/**
 * Takes a deleted visit's row out of the page, with its day heading when
 * it was the day's last row.
 * @param {HTMLElement} row
 */
function removeRow(row) {
  const list = row.parentElement;
  row.remove();
  if (list && list.childElementCount === 0) {
    const heading = list.previousElementSibling;
    if (heading && heading.tagName === "H2") heading.remove();
    list.remove();
    if (shown.list === list) {
      shown.list = null;
      shown.day = "";
    }
  }
  showEmptyNoteIfEmpty();
  loadMoreIfNearEnd();
}

/**
 * One visit: a neutral letter badge, title, host, time and a delete
 * button. History rows never show a site icon: wong keeps icons for
 * bookmarks and open tabs only, and a visit is not a reason to keep or
 * to look one up.
 * @param {{id: number, url: string, title: string}} entry The visit.
 * @param {string} time The visit's time, already formatted.
 * @param {Record<string, string>} strings The page's strings.
 * @returns {HTMLElement}
 */
function historyRow(entry, time, strings) {
  const host = displayHost(entry.url);
  const row = element(
    "a",
    { className: "row", href: entry.url, title: entry.url },
    letterBadge(entry.title || host),
    element(
      "div",
      { className: "row-text" },
      element("div", { className: "row-title", textContent: entry.title || host }),
      element("div", { className: "row-detail", textContent: host }),
    ),
    element("span", { className: "row-meta", textContent: time }),
  );
  const remove = element("button", {
    className: "row-action destructive",
    textContent: "✕",
    title: strings.delete,
    "aria-label": strings.delete,
    onclick: async (event) => {
      event.preventDefault();
      if (await performAction({ op: "delete", id: entry.id })) {
        removeRow(row);
      }
    },
  });
  row.append(remove);
  return row;
}

searchField.addEventListener("input", () => {
  clearTimeout(searchTimer);
  searchTimer = setTimeout(refresh, SEARCH_DELAY_MILLISECONDS);
});

window.addEventListener("scroll", loadMoreIfNearEnd, { passive: true });

// Coming back to the tab shows visits made meanwhile. Further down the
// list it is left as it is: starting anew would take away the place the
// reader is at.
document.addEventListener("visibilitychange", () => {
  if (document.visibilityState === "visible" && window.scrollY < REFRESH_SCROLL_LIMIT) refresh();
});

refresh();
searchField.focus();
