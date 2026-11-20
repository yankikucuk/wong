/**
 * Helpers shared by wong:// pages.
 *
 * Pages talk to the browser through same-origin endpoints served by the
 * app (src/services/internal_pages/routes.rs), which answer wong:// pages
 * only:
 *   GET  api/data    the page's strings and data as JSON
 *   POST api/action  a change, described by query parameters
 *   GET  api/icon    a site's cached icon (host=…), linked from the data
 */

"use strict";

/**
 * Loads the page data.
 * @param {Record<string, string>} [parameters] Query parameters.
 * @returns {Promise<any>} Parsed JSON.
 */
async function loadPageData(parameters = {}) {
  const response = await fetch(`api/data?${new URLSearchParams(parameters)}`);
  if (!response.ok) {
    throw new Error(`api/data answered ${response.status}`);
  }
  return response.json();
}

/**
 * Asks the browser to change something.
 * @param {Record<string, string | number>} parameters `op` plus its arguments.
 * @returns {Promise<boolean>} Whether the change was applied.
 */
async function performAction(parameters) {
  const query = new URLSearchParams(Object.entries(parameters).map(([key, value]) => [key, String(value)]));
  const response = await fetch(`api/action?${query}`, { method: "POST" });
  return response.ok;
}

/**
 * Creates an element with attributes and children.
 * @param {string} tag
 * @param {Record<string, any>} [attributes] `className`, `textContent`, event
 *   handlers (`onclick`), `data-*` and `aria-*` attributes, and any other DOM
 *   property.
 * @param {...(Node | string)} children
 * @returns {HTMLElement}
 */
function element(tag, attributes = {}, ...children) {
  const node = document.createElement(tag);
  for (const [name, value] of Object.entries(attributes)) {
    if (name.startsWith("data-") || name.startsWith("aria-")) {
      node.setAttribute(name, value);
    } else {
      node[name] = value;
    }
  }
  node.append(...children);
  return node;
}

/**
 * The first letter or digit of `label`, upper case; "?" when it has none.
 * @param {string} label
 * @returns {string}
 */
function initial(label) {
  const match = label.match(/[\p{L}\p{N}]/u);
  return match ? match[0].toLocaleUpperCase() : "?";
}

/**
 * A neutral placeholder where a row has no site icon: the site's initial
 * in the secondary colour on the field colour (decision 55: the only
 * colour on wong's pages is a site's own icon). Nothing is fetched for
 * it.
 * @param {string} label Site name or host.
 * @returns {HTMLElement}
 */
function letterBadge(label) {
  return element("span", { className: "badge", textContent: initial(label) });
}

/**
 * What stands for a site: its own icon when wong keeps one, else the
 * first letter of `name`. An icon that fails to load gives way to the
 * letter. The icon comes from wong's icon cache (`api/icon`), which
 * holds icons of bookmarks and open tabs only and never contacts a site.
 * @param {string | null} icon Where the cached icon is (`api/icon?host=…`).
 * @param {string} name The site's name, for the letter.
 * @param {boolean} [plate] Whether the icon is too dark for a dark
 *   surface and gets the light plate there.
 * @returns {HTMLElement}
 */
function siteMark(icon, name, plate = false) {
  const letter = element("span", { className: "site-letter", textContent: initial(name) });
  if (!icon) return letter;
  const image = element("img", { className: plate ? "site-icon plated" : "site-icon", alt: "", src: icon });
  image.addEventListener("error", () => image.replaceWith(letter));
  return image;
}

/**
 * The mark at the start of a list row: the site's cached icon in a
 * badge-sized box when wong keeps one, else the neutral letter badge.
 * @param {string | null} icon Where the cached icon is, if there is one.
 * @param {string} label Site name or host, for the letter.
 * @param {boolean} [plate] As for `siteMark`.
 * @returns {HTMLElement}
 */
function rowMark(icon, label, plate = false) {
  if (!icon) return letterBadge(label);
  const image = element("img", { className: plate ? "site-icon plated" : "site-icon", alt: "", src: icon });
  const box = element("span", { className: "badge icon-badge" }, image);
  image.addEventListener("error", () => box.replaceWith(letterBadge(label)));
  return box;
}

/**
 * The host of a URL without "www.", or the URL itself when it has none.
 * @param {string} url
 * @returns {string}
 */
function displayHost(url) {
  try {
    return new URL(url).host.replace(/^www\./, "") || url;
  } catch {
    return url;
  }
}
