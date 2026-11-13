/**
 * Helpers shared by wong:// pages.
 *
 * Pages talk to the browser through two same-origin endpoints served by the
 * app (src/internal_pages/routes.rs):
 *   GET  api/data    the page's strings and data as JSON
 *   POST api/action  a change, described by query parameters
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
 * A coloured letter standing in for a site icon. Fetching favicons would
 * contact every site in the list, so wong draws its own.
 * @param {string} label Site name or host.
 * @returns {HTMLElement}
 */
function letterBadge(label) {
  const letter = (label.trim()[0] || "?").toLocaleUpperCase();
  let hash = 0;
  for (const character of label) {
    hash = (hash * 31 + character.codePointAt(0)) % 360;
  }
  const badge = element("span", { className: "badge", textContent: letter });
  badge.style.background = `hsl(${hash}, 55%, 52%)`;
  return badge;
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
