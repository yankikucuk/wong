// wong's JSON viewer (decision 48). Runs at the end of every main-frame
// document in wong's own content world, so the page cannot see or change
// it. When the document is JSON, it asks wong whether the viewer is on and
// for its button labels, then shows the data as a readable tree with a
// switch back to the raw text. Data is only ever written with
// `textContent`; nothing from the page becomes markup.
//
// Look (decision 65, ADR 0041): the shared page design. A toolbar on the
// page colour with the Formatted/Raw capsule picker, the number of keys
// and the filter field; the data on a card in the system's monospaced
// font, keys in the accent, punctuation in the secondary colour and a
// separator line as the indentation guide of every level. wong sends its
// shared style sheet (`settings.theme`, `wong-pages.css`) with the tokens
// for light and dark, and `settings.private` for a private window's
// tint, so no colour is written in this file.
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

  /** A new element with an optional class and text (never markup). */
  const element = (tag, className, text) => {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined) node.textContent = text;
    return node;
  };

  /** A string, number, boolean or null, coloured by its type. */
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

  /** Brackets, colons and commas: present, but quieter than the data. */
  const punctuation = (marks) => element("span", "json-punctuation", marks);

  /**
   * The path of `key` under `parentPath` (`nested.list[0].name`), which
   * clicking a key copies. Keys that are no identifier are quoted.
   */
  const pathOf = (parentPath, key) => {
    if (key === undefined) return parentPath;
    if (typeof key === "number") return `${parentPath}[${key}]`;
    return /^[A-Za-z_$][\w$]*$/.test(key) ? (parentPath ? `${parentPath}.${key}` : key) : `${parentPath}[${JSON.stringify(key)}]`;
  };
  // The pending hiding of the toast, replaced by each new copy.
  let toastTimer;
  /** Copies `textToCopy` to the clipboard and says so in the toast. */
  const copy = (textToCopy) => {
    const holder = element("textarea", "", textToCopy);
    document.body.append(holder);
    holder.select();
    document.execCommand("copy");
    holder.remove();
    toast.textContent = settings.copied;
    toast.hidden = false;
    // A second copy within the time keeps the toast up for the full time
    // again, instead of the first copy's timer hiding it early.
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => { toast.hidden = true; }, 1200);
  };
  /**
   * One line: an optional key, then the value (a scalar, or a collapsible
   * block for objects and arrays, open up to `openDepth`).
   */
  const entry = (key, value, depth, isLast, parentPath = "") => {
    const comma = isLast ? "" : ",";
    const isCollection = value !== null && typeof value === "object";
    const path = pathOf(parentPath, key);
    // Object members show their key; array items and the top level do not.
    let keyNode = null;
    if (typeof key === "string") {
      keyNode = element("span", "json-key", JSON.stringify(key));
      keyNode.title = path;
      keyNode.addEventListener("click", (event) => {
        event.preventDefault();
        copy(path);
      });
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

  // The shared sheet first, then the viewer's own parts, which draw with
  // its tokens only.
  const rules = `
    ${settings.theme}
    body.wong-json { font: var(--type-footnote)/1.75 var(--font-mono); }
    .json-toolbar { position: sticky; top: 0; z-index: 1; display: flex; align-items: center; gap: var(--space-md); padding: var(--space-lg) var(--space-2xl); background: var(--page); color: var(--text-secondary); font: var(--type-footnote)/1.3 var(--font-text); }
    .json-size { font-family: var(--font-rounded); font-variant-numeric: tabular-nums; }
    .json-toolbar .field { margin-left: auto; width: 220px; }
    .json-card { margin: 0 var(--space-2xl) var(--space-3xl); }
    /* The extra left room holds the open and closed markers. */
    .json-tree { padding: var(--space-lg) var(--space-xl) var(--space-lg) var(--space-3xl); }
    .json-raw { margin: 0; padding: var(--space-lg) var(--space-xl); font: inherit; white-space: pre-wrap; word-break: break-all; }
    /* The indentation guide: one separator line per level. */
    .json-children { padding-left: var(--space-xl); border-left: 1px solid var(--separator); margin-left: var(--space-xs); }
    .json-block > summary { cursor: default; list-style: none; }
    .json-block > summary::-webkit-details-marker { display: none; }
    .json-block > summary::before { content: "▾"; display: inline-block; width: var(--space-lg); margin-left: calc(-1 * var(--space-lg)); color: var(--text-secondary); }
    .json-block:not([open]) > summary::before { content: "▸"; }
    .json-block[open] > summary > .json-count { display: none; }
    .json-block:not([open]) > .json-close { display: none; }
    .json-count, .json-punctuation { color: var(--text-secondary); }
    .json-key { color: var(--accent); cursor: copy; }
    .json-string { word-break: break-word; }
    .json-error { margin: var(--space-lg) var(--space-2xl); padding: var(--space-md) var(--row-inset); border-radius: var(--radius-card); background: var(--card); color: var(--text); font: var(--type-footnote)/1.4 var(--font-text); }
    /* A short confirmation, as a capsule with a rim rather than a shadow. */
    .json-toast { position: fixed; right: var(--space-xl); bottom: var(--space-xl); padding: 6px var(--space-lg); border-radius: var(--radius-pill); background: var(--card); border: 1px solid var(--separator); color: var(--text); font: 500 var(--type-footnote)/1.3 var(--font-text); }
    `;
  // A constructed style sheet, not a <style> element: hosts that serve
  // JSON often send `Content-Security-Policy: default-src 'none'`, which
  // refuses inline style elements (the viewer then showed unstyled), but
  // not style sheets made by script. The element is the fallback where
  // constructed sheets are missing.
  /** Adopts the style rules into the document. */
  const applyStyle = () => {
    try {
      const sheet = new CSSStyleSheet();
      sheet.replaceSync(rules);
      document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
    } catch {
      (document.head || document.documentElement).append(element("style", "", rules));
    }
  };

  // The classes the shared sheet styles: the page base on the body, and
  // a private window's tint on the root element.
  /** Marks the document for the shared sheet. */
  const showAsWongPage = () => {
    document.body.classList.add("wong-page", "wong-json");
    if (settings.private) document.documentElement.classList.add("private");
  };

  const toast = element("div", "json-toast");
  toast.hidden = true;

  if (parseError !== null) {
    // Broken JSON: say so above the raw text, which stays untouched.
    document.body.prepend(element("div", "json-error", `${settings.invalid} ${parseError}`));
    applyStyle();
    showAsWongPage();
    return;
  }

  const tree = element("div", "json-tree");
  tree.append(entry(undefined, data, 0, true));
  const rawView = element("pre", "json-raw", raw);
  rawView.hidden = true;

  // The filter keeps lines whose key or value contains the text, with the
  // blocks around them open.
  const filter = element("input", "field");
  filter.type = "search";
  // The placeholder is the hint ("⌘F to filter"); the name is what
  // assistive technology reads.
  filter.placeholder = settings.filterHint;
  filter.setAttribute("aria-label", settings.filter);
  // The parts of a line the filter looks at: its key and its value. The
  // punctuation and a closed block's count (" 3 }") are drawing, not data,
  // so typing "3" or "}" must not keep every closed block.
  const SEARCHED_PARTS = ":scope > .json-key, :scope > .json-string, :scope > .json-number, :scope > .json-boolean, :scope > .json-null";
  /** The key and value text of one line (a leaf line or a block's summary), lowercased. */
  const searchableText = (line) =>
    Array.from(line.querySelectorAll(SEARCHED_PARTS), (part) => part.textContent).join(" ").toLowerCase();
  /** Shows only the lines that match the filter's text. */
  const applyFilter = () => {
    const needle = filter.value.trim().toLowerCase();
    const visit = (node) => {
      if (node.classList.contains("json-block")) {
        const summary = node.querySelector(":scope > summary");
        let any = needle === "" || searchableText(summary).includes(needle);
        for (const child of node.querySelector(":scope > .json-children").children) {
          any = visit(child) || any;
        }
        node.hidden = !any;
        if (needle !== "") node.open = any;
        return any;
      }
      const matches = needle === "" || searchableText(node).includes(needle);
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
  /** The top level's size as a label (see above). */
  const sizeLabel = (value) => {
    if (value === null || typeof value !== "object") return "";
    const count = Array.isArray(value) ? value.length : Object.keys(value).length;
    const [one, many] = Array.isArray(value) ? [settings.oneItem, settings.items] : [settings.oneKey, settings.keys];
    return (count === 1 ? one : many).replace("{count}", String(count));
  };

  const toolbar = element("div", "json-toolbar");
  const formattedButton = element("button", "", settings.formatted);
  const rawButton = element("button", "", settings.raw);
  /** Shows the tree (`formatted`) or the raw text. */
  const show = (formatted) => {
    tree.hidden = !formatted;
    rawView.hidden = formatted;
    filter.hidden = !formatted;
    formattedButton.setAttribute("aria-pressed", String(formatted));
    rawButton.setAttribute("aria-pressed", String(!formatted));
  };
  formattedButton.addEventListener("click", () => show(true));
  rawButton.addEventListener("click", () => show(false));
  const picker = element("span", "segmented");
  picker.append(formattedButton, rawButton);
  toolbar.append(picker, element("span", "json-size", sizeLabel(data)), filter);
  const card = element("div", "card json-card");
  card.append(tree, rawView);
  show(true);

  applyStyle();
  document.body.replaceChildren(toolbar, card, toast);
  showAsWongPage();
})();
