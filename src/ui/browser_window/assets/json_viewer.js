// wong's JSON viewer (decision 48). Runs at the end of every main-frame
// document in wong's own content world, so the page cannot see or change
// it. When the document is JSON, it asks wong whether the viewer is on and
// for its button labels, then shows the data as a readable tree with a
// switch back to the raw text. Data is only ever written with
// `textContent`; nothing from the page becomes markup.
//
// Look (decision 55, step S7): the system's monospaced font, keys in the
// accent, punctuation in the secondary colour, a hairline as the
// indentation guide of every level, and a toolbar with the Formatted/Raw
// picker, the number of keys and the filter. The colours are wong's
// design tokens: wong sends them as CSS custom properties
// (`settings.theme`, built from `ui::design::colors`), for light and dark
// and for a private window, so no colour is written in this file.
(async () => {
  "use strict";

  // Larger documents stay as they are: building the tree would take longer
  // than reading the raw text.
  const MAXIMUM_LENGTH = 5 * 1024 * 1024;

  const type = (document.contentType || "").toLowerCase();
  const isJson = type === "application/json" || type === "text/json" || type.endsWith("+json");
  if (!isJson || !document.body) {
    return;
  }
  const raw = document.body.textContent || "";
  if (raw.length === 0 || raw.length > MAXIMUM_LENGTH) {
    return;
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
  let data;
  let parseError = null;
  try {
    data = JSON.parse(raw);
  } catch (error) {
    // Shown above the raw text, which stays as it is.
    parseError = String(error.message || error);
  }

  // Only the top level starts open (decision 50); the filter opens what
  // matches.
  const openDepth = 1;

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

  // Brackets, colons and commas: present, but quieter than the data.
  const punctuation = (marks) => element("span", "json-punctuation", marks);

  // One line: an optional key, then the value (a scalar, or a collapsible
  // block for objects and arrays).
  // Clicking a key copies its path (`nested.list[0].name`).
  const pathOf = (parentPath, key) => {
    if (key === undefined) return parentPath;
    if (typeof key === "number") return `${parentPath}[${key}]`;
    return /^[A-Za-z_$][\w$]*$/.test(key) ? (parentPath ? `${parentPath}.${key}` : key) : `${parentPath}[${JSON.stringify(key)}]`;
  };
  const copy = (textToCopy) => {
    const holder = element("textarea", "", textToCopy);
    document.body.append(holder);
    holder.select();
    document.execCommand("copy");
    holder.remove();
    toast.textContent = settings.copied;
    toast.hidden = false;
    setTimeout(() => { toast.hidden = true; }, 1200);
  };
  const entry = (key, value, depth, isLast, parentPath = "") => {
    const comma = isLast ? "" : ",";
    const isCollection = value !== null && typeof value === "object";
    const path = pathOf(parentPath, key);
    let keyNode = null;
    if (key !== undefined && typeof key === "string") {
      keyNode = element("span", "json-key", JSON.stringify(key));
      keyNode.title = path;
      keyNode.addEventListener("click", (event) => {
        event.preventDefault();
        copy(path);
      });
    } else if (key !== undefined) {
      keyNode = null;
    }
    // The key and its colon, when the entry has a key.
    const lead = () => (keyNode ? [keyNode, punctuation(": ")] : []);
    if (!isCollection) {
      const line = element("div", "json-line");
      line.append(...lead(), scalar(value));
      if (comma) line.append(punctuation(comma));
      return line;
    }
    const isArray = Array.isArray(value);
    const entries = isArray ? value.map((item, index) => [index, item, index]) : Object.entries(value).map(([name, item], index) => [name, item, index]);
    const [open, close] = isArray ? ["[", "]"] : ["{", "}"];
    if (entries.length === 0) {
      const line = element("div", "json-line");
      line.append(...lead(), punctuation(open + close + comma));
      return line;
    }
    const block = element("details", "json-block");
    block.open = depth < openDepth;
    const summary = element("summary", "json-line");
    summary.append(...lead(), punctuation(open));
    const count = element("span", "json-count", ` ${entries.length} ${close}${comma}`);
    summary.append(count);
    const children = element("div", "json-children");
    entries.forEach(([name, item, index]) => {
      children.append(entry(name, item, depth + 1, index === entries.length - 1, path));
    });
    block.append(summary, children, element("div", "json-line json-close json-punctuation", close + comma));
    return block;
  };

  // Sizes are the design tokens' (4/8 point grid, 11 and 12 point text);
  // every colour is one of the `--json-…` properties wong sent.
  const rules = `
    ${settings.theme}
    body.wong-json { margin: 0; background: var(--json-card); color: var(--json-text); font: 12.5px/1.75 ui-monospace, "SF Mono", SFMono-Regular, Menlo, monospace; }
    .json-toolbar { position: sticky; top: 0; z-index: 1; display: flex; align-items: center; gap: 8px; padding: 8px 16px; background: var(--json-card); border-bottom: 1px solid var(--json-hairline); color: var(--json-secondary); font: 12px/1.3 -apple-system, system-ui, sans-serif; }
    .json-picker { display: inline-flex; padding: 2px; border-radius: 8px; background: var(--json-field); }
    .json-picker button { font: inherit; font-weight: 500; padding: 4px 10px; border: 0; border-radius: 6px; background: transparent; color: var(--json-secondary); }
    .json-picker button[aria-pressed="true"] { background: var(--json-selected); color: var(--json-text); box-shadow: 0 0 0 1px var(--json-hairline); }
    .json-toolbar input { margin-left: auto; width: 200px; font: inherit; padding: 5px 10px; border: 0; border-radius: 8px; background: var(--json-field); color: var(--json-text); caret-color: var(--json-accent); -webkit-appearance: none; }
    .json-toolbar input::placeholder { color: var(--json-secondary); }
    .json-toolbar :focus-visible { outline: 1.5px solid var(--json-accent); outline-offset: 0; }
    /* The extra left room holds the open and closed markers. */
    .json-tree { padding: 12px 16px 12px 28px; }
    .json-raw { margin: 0; padding: 12px 16px; font: inherit; white-space: pre-wrap; word-break: break-all; }
    /* The indentation guide: one hairline per level. */
    .json-children { padding-left: 16px; border-left: 1px solid var(--json-hairline); margin-left: 4px; }
    .json-block > summary { cursor: default; list-style: none; }
    .json-block > summary::-webkit-details-marker { display: none; }
    .json-block > summary::before { content: "▾"; display: inline-block; width: 12px; margin-left: -12px; color: var(--json-secondary); }
    .json-block:not([open]) > summary::before { content: "▸"; }
    .json-block[open] > summary > .json-count { display: none; }
    .json-block:not([open]) > .json-close { display: none; }
    .json-count, .json-punctuation { color: var(--json-secondary); }
    .json-key { color: var(--json-accent); cursor: copy; }
    .json-string { word-break: break-word; }
    .json-error { padding: 8px 16px; background: var(--json-card); color: var(--json-text); font: 12px/1.3 -apple-system, system-ui, sans-serif; border-bottom: 1px solid var(--json-hairline); }
    .json-toast { position: fixed; right: 16px; bottom: 16px; padding: 6px 12px; border-radius: 8px; background: var(--json-floating); color: var(--json-text); box-shadow: 0 0 0 1px var(--json-hairline), 0 8px 24px var(--json-shadow); font: 12px/1.3 -apple-system, system-ui, sans-serif; }
    [hidden] { display: none !important; }
    `;
  // A constructed style sheet, not a <style> element: hosts that serve
  // JSON often send `Content-Security-Policy: default-src 'none'`, which
  // refuses inline style elements (the viewer then showed unstyled), but
  // not style sheets made by script. The element is the fallback where
  // constructed sheets are missing.
  const applyStyle = () => {
    try {
      const sheet = new CSSStyleSheet();
      sheet.replaceSync(rules);
      document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
    } catch {
      (document.head || document.documentElement).append(element("style", "", rules));
    }
  };

  const toast = element("div", "json-toast");
  toast.hidden = true;

  if (parseError !== null) {
    // Broken JSON: say so above the raw text, which stays untouched.
    document.body.prepend(element("div", "json-error", `${settings.invalid} ${parseError}`));
    applyStyle();
    return;
  }

  const tree = element("div", "json-tree");
  tree.append(entry(undefined, data, 0, true));
  const rawView = element("pre", "json-raw", raw);
  rawView.hidden = true;

  // The filter keeps lines whose key or value contains the text, with the
  // blocks around them open.
  const filter = element("input", "");
  filter.type = "search";
  // The placeholder is the hint ("⌘F to filter"); the name is what
  // assistive technology reads.
  filter.placeholder = settings.filterHint;
  filter.setAttribute("aria-label", settings.filter);
  const applyFilter = () => {
    const needle = filter.value.trim().toLowerCase();
    const visit = (node) => {
      if (node.classList.contains("json-block")) {
        const summary = node.querySelector(":scope > summary");
        let any = needle === "" || summary.textContent.toLowerCase().includes(needle);
        for (const child of node.querySelector(":scope > .json-children").children) {
          any = visit(child) || any;
        }
        node.hidden = !any;
        if (needle !== "") node.open = any;
        return any;
      }
      const matches = needle === "" || node.textContent.toLowerCase().includes(needle);
      node.hidden = !matches;
      return matches;
    };
    for (const child of tree.children) visit(child);
  };
  filter.addEventListener("input", applyFilter);
  document.addEventListener("keydown", (event) => {
    // Plain ⌘F only: ⇧⌘F (focus mode) and the others belong to the window.
    const plainCommand = event.metaKey && !event.shiftKey && !event.altKey && !event.ctrlKey;
    if (plainCommand && event.key.toLowerCase() === "f" && !tree.hidden) {
      event.preventDefault();
      filter.focus();
    }
  });

  // How much the document holds at its top level: "33 keys" for an
  // object, "12 items" for an array, nothing for a single value.
  const sizeLabel = (value) => {
    if (value === null || typeof value !== "object") return "";
    const count = Array.isArray(value) ? value.length : Object.keys(value).length;
    const [one, many] = Array.isArray(value) ? [settings.oneItem, settings.items] : [settings.oneKey, settings.keys];
    return (count === 1 ? one : many).replace("{count}", String(count));
  };

  const toolbar = element("div", "json-toolbar");
  const formattedButton = element("button", "", settings.formatted);
  const rawButton = element("button", "", settings.raw);
  const show = (formatted) => {
    tree.hidden = !formatted;
    rawView.hidden = formatted;
    filter.hidden = !formatted;
    formattedButton.setAttribute("aria-pressed", String(formatted));
    rawButton.setAttribute("aria-pressed", String(!formatted));
  };
  formattedButton.addEventListener("click", () => show(true));
  rawButton.addEventListener("click", () => show(false));
  const picker = element("span", "json-picker");
  picker.append(formattedButton, rawButton);
  toolbar.append(picker, element("span", "json-size", sizeLabel(data)), filter);
  show(true);

  applyStyle();
  document.body.replaceChildren(toolbar, tree, rawView, toast);
  document.body.classList.add("wong-json");
})();
