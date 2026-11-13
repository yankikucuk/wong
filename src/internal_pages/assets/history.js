/**
 * wong://history: visits grouped by day, with search and per-visit delete.
 */

"use strict";

/** Delay between the last keystroke and the search request. */
const SEARCH_DELAY_MILLISECONDS = 150;

const titleElement = document.getElementById("title");
const searchField = document.getElementById("search");
const content = document.getElementById("content");

let searchTimer = 0;

/**
 * Fetches visits for the current search text and renders them.
 */
async function refresh() {
  const data = await loadPageData({ q: searchField.value });
  document.documentElement.lang = data.language;
  document.title = data.strings.title;
  titleElement.textContent = data.strings.title;
  searchField.placeholder = data.strings.search;
  render(data);
}

/**
 * @param {{strings: Record<string, string>, language: string,
 *   entries: {id: number, url: string, title: string, visitedAt: number}[]}} data
 */
function render(data) {
  content.replaceChildren();
  if (data.entries.length === 0) {
    const message = searchField.value ? data.strings.noResults : data.strings.empty;
    content.append(element("div", { className: "empty", textContent: message }));
    return;
  }

  const dayFormat = new Intl.DateTimeFormat(data.language, { weekday: "long", day: "numeric", month: "long" });
  const timeFormat = new Intl.DateTimeFormat(data.language, { hour: "2-digit", minute: "2-digit" });

  let currentDay = "";
  let list = null;
  for (const entry of data.entries) {
    const visited = new Date(entry.visitedAt * 1000);
    const day = dayLabel(visited, dayFormat, data.strings);
    if (day !== currentDay) {
      currentDay = day;
      list = element("div", { className: "list" });
      content.append(element("h2", { textContent: day }), list);
    }
    list.append(historyRow(entry, timeFormat.format(visited), data.strings));
  }
}

/**
 * "Today", "Yesterday" or a formatted date.
 * @param {Date} date
 * @param {Intl.DateTimeFormat} dayFormat
 * @param {Record<string, string>} strings
 */
function dayLabel(date, dayFormat, strings) {
  const startOfToday = new Date();
  startOfToday.setHours(0, 0, 0, 0);
  const daysAgo = Math.floor((startOfToday - startOfDay(date)) / 86_400_000);
  if (daysAgo === 0) return strings.today;
  if (daysAgo === 1) return strings.yesterday;
  return dayFormat.format(date);
}

/** @param {Date} date */
function startOfDay(date) {
  const copy = new Date(date);
  copy.setHours(0, 0, 0, 0);
  return copy;
}

/**
 * One visit: badge, title, host, time and a delete button.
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
    className: "row-action",
    textContent: "✕",
    title: strings.delete,
    "aria-label": strings.delete,
    onclick: async (event) => {
      event.preventDefault();
      if (await performAction({ op: "delete", id: entry.id })) {
        refresh();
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

// Coming back to the tab shows visits made meanwhile.
document.addEventListener("visibilitychange", () => {
  if (document.visibilityState === "visible") refresh();
});

refresh();
searchField.focus();
