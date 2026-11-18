/**
 * The new tab page's clock (decision 65/5): hours and minutes in large
 * rounded numerals above the search field, in the 24-hour or 12-hour
 * format the Mac uses (`clock.hour12` in the page data, read by the app
 * from the system), updated at each new minute.
 *
 * Settings > Tabs > New Tab Page switches it off (`sections.clock`); the
 * page asks again whenever it becomes visible, so a change shows on the
 * next look at a new tab.
 */

"use strict";

const clockElement = document.getElementById("clock");
const clockIsPrivate = new URLSearchParams(location.search).get("private") === "1";
/** The timer that redraws the clock at the next minute. */
let clockTimer = 0;

/**
 * Reads whether the clock is shown and in which format, then draws it.
 */
async function refreshClock() {
  const data = await loadPageData(clockIsPrivate ? { private: "1" } : {});
  const shown = Boolean(data.sections && data.sections.clock);
  clockElement.hidden = !shown;
  document.body.classList.toggle("has-clock", shown);
  window.clearTimeout(clockTimer);
  if (!shown) {
    return;
  }
  const format = new Intl.DateTimeFormat(data.language, {
    hour: data.clock.hour12 ? "numeric" : "2-digit",
    minute: "2-digit",
    hourCycle: data.clock.hour12 ? "h12" : "h23",
  });
  drawClock(format);
}

/**
 * Writes the current time and plans the next redraw for the moment the
 * minute changes.
 * @param {Intl.DateTimeFormat} format
 */
function drawClock(format) {
  const now = new Date();
  clockElement.textContent = format.format(now);
  clockElement.dateTime = now.toISOString();
  const untilNextMinute = 60000 - (now.getSeconds() * 1000 + now.getMilliseconds());
  clockTimer = window.setTimeout(() => drawClock(format), untilNextMinute + 50);
}

document.addEventListener("visibilitychange", () => {
  if (document.visibilityState === "visible") refreshClock();
});

refreshClock();
