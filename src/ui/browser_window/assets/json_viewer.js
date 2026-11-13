// wong's JSON viewer (decision 48). Runs at the end of every main-frame
// document in wong's own content world, so the page cannot see or change
// it. When the document is JSON, it asks wong whether the viewer is on and
// for its button labels, then shows the data as a readable tree with a
// switch back to the raw text. Data is only ever written with
// `textContent`; nothing from the page becomes markup.
(async () => {
  "use strict";

  // Larger documents stay as they are: building the tree would take longer
  // than reading the raw text.
  const MAXIMUM_LENGTH = 5 * 1024 * 1024;
  // Above this many values, only the first two levels start open.
  const OPEN_EVERYTHING_BELOW = 2000;

  const type = (document.contentType || "").toLowerCase();
  const isJson = type === "application/json" || type === "text/json" || type.endsWith("+json");
  if (!isJson || !document.body) {
    return;
  }
  const raw = document.body.textContent || "";
  if (raw.length === 0 || raw.length > MAXIMUM_LENGTH) {
    return;
  }
  let data;
  try {
    data = JSON.parse(raw);
  } catch {
    return; // Not valid JSON after all: leave the page alone.
  }

  let settings;
  try {
    settings = await webkit.messageHandlers.wongJson.postMessage("settings");
  } catch {
    return;
  }
  if (!settings || !settings.enabled) {
    return;
  }

  let valueCount = 0;
  const countValues = (value) => {
    valueCount += 1;
    if (valueCount > OPEN_EVERYTHING_BELOW || value === null || typeof value !== "object") {
      return;
    }
    for (const child of Object.values(value)) {
      countValues(child);
    }
  };
  countValues(data);
  const openDepth = valueCount > OPEN_EVERYTHING_BELOW ? 2 : Infinity;

  const element = (tag, className, text) => {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined) node.textContent = text;
    return node;
  };

  const scalar = (value) => {
    if (value === null) return element("span", "json-null", "null");
    switch (typeof value) {
      case "string":
        return element("span", "json-string", JSON.stringify(value));
      case "number":
        return element("span", "json-number", String(value));
      case "boolean":
        return element("span", "json-boolean", String(value));
      default:
        return element("span", "json-null", String(value));
    }
  };

  // One line: an optional key, then the value (a scalar, or a collapsible
  // block for objects and arrays).
  const entry = (key, value, depth, isLast) => {
    const comma = isLast ? "" : ",";
    const isCollection = value !== null && typeof value === "object";
    const keyNode = key === undefined ? null : element("span", "json-key", JSON.stringify(key));
    if (!isCollection) {
      const line = element("div", "json-line");
      if (keyNode) line.append(keyNode, ": ");
      line.append(scalar(value), comma);
      return line;
    }
    const isArray = Array.isArray(value);
    const entries = isArray ? value.map((item, index) => [undefined, item, index]) : Object.entries(value).map(([name, item], index) => [name, item, index]);
    const [open, close] = isArray ? ["[", "]"] : ["{", "}"];
    if (entries.length === 0) {
      const line = element("div", "json-line");
      if (keyNode) line.append(keyNode, ": ");
      line.append(open + close + comma);
      return line;
    }
    const block = element("details", "json-block");
    block.open = depth < openDepth;
    const summary = element("summary", "json-line");
    if (keyNode) summary.append(keyNode, ": ");
    summary.append(open);
    const count = element("span", "json-count", ` ${entries.length} ${close}${comma}`);
    summary.append(count);
    const children = element("div", "json-children");
    entries.forEach(([name, item, index]) => {
      children.append(entry(name, item, depth + 1, index === entries.length - 1));
    });
    block.append(summary, children, element("div", "json-line json-close", close + comma));
    return block;
  };

  const style = element(
    "style",
    "",
    `
    :root { color-scheme: light dark; --json-key: #9a3e9d; --json-string: #1f7a3a; --json-number: #1a5fb4; --json-literal: #b45309; --json-muted: #8a8a8e; --json-bar: rgba(246, 246, 248, 0.92); --json-line: rgba(0, 0, 0, 0.08); }
    @media (prefers-color-scheme: dark) { :root { --json-key: #e39bf0; --json-string: #8fd99b; --json-number: #8cc2ff; --json-literal: #f5b46a; --json-muted: #98989d; --json-bar: rgba(28, 28, 30, 0.92); --json-line: rgba(255, 255, 255, 0.1); } }
    body.wong-json { margin: 0; font: 12px/1.6 ui-monospace, SFMono-Regular, Menlo, monospace; }
    .json-toolbar { position: sticky; top: 0; display: flex; gap: 4px; padding: 8px 16px; background: var(--json-bar); border-bottom: 1px solid var(--json-line); backdrop-filter: blur(12px); font: 12px -apple-system, sans-serif; }
    .json-toolbar button { font: inherit; padding: 4px 12px; border: 1px solid var(--json-line); border-radius: 8px; background: transparent; color: inherit; }
    .json-toolbar button[aria-pressed="true"] { background: AccentColor; border-color: AccentColor; color: AccentColorText; }
    .json-raw { padding: 12px 16px; }
    /* The extra left room holds the open and closed markers. */
    .json-tree { padding: 12px 16px 12px 28px; }
    .json-raw { margin: 0; white-space: pre-wrap; word-break: break-all; }
    .json-children { padding-left: 16px; border-left: 1px solid var(--json-line); margin-left: 4px; }
    .json-block > summary { cursor: default; list-style: none; }
    .json-block > summary::-webkit-details-marker { display: none; }
    .json-block > summary::before { content: "▾"; display: inline-block; width: 12px; margin-left: -12px; color: var(--json-muted); }
    .json-block:not([open]) > summary::before { content: "▸"; }
    .json-block[open] > summary > .json-count { display: none; }
    .json-block:not([open]) > .json-close { display: none; }
    .json-count { color: var(--json-muted); }
    .json-key { color: var(--json-key); }
    .json-string { color: var(--json-string); word-break: break-word; }
    .json-number { color: var(--json-number); }
    .json-boolean, .json-null { color: var(--json-literal); }
    `
  );

  const tree = element("div", "json-tree");
  tree.append(entry(undefined, data, 0, true));
  const rawView = element("pre", "json-raw", raw);
  rawView.hidden = true;

  const toolbar = element("div", "json-toolbar");
  const formattedButton = element("button", "", settings.formatted);
  const rawButton = element("button", "", settings.raw);
  const show = (formatted) => {
    tree.hidden = !formatted;
    rawView.hidden = formatted;
    formattedButton.setAttribute("aria-pressed", String(formatted));
    rawButton.setAttribute("aria-pressed", String(!formatted));
  };
  formattedButton.addEventListener("click", () => show(true));
  rawButton.addEventListener("click", () => show(false));
  toolbar.append(formattedButton, rawButton);
  show(true);

  (document.head || document.documentElement).append(style);
  document.body.replaceChildren(toolbar, tree, rawView);
  document.body.classList.add("wong-json");
})();
