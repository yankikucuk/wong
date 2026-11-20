// Zap picking (project decision 39), run by `site_style_views` with
// callAsyncJavaScript in wong's own content world, so the page cannot see
// or call it. It highlights the element under the pointer and resolves
// with a CSS selector for the element the user clicks, or null when the
// user presses Esc. The native side hides the element, saves the selector
// and calls this again until Esc.
//
// `message` (argument): the hint shown at the top of the page.
// `theme` (argument): wong's colour tokens for both appearances as JSON
// text (`page_theme.rs`). No colour is written here: the outline is the
// window's accent over the scrim colour, and the hint is a floating
// surface like wong's own (floating colour, hairline, shadow).
return await new Promise((resolve) => {
  const dark = matchMedia("(prefers-color-scheme: dark)").matches;
  const colours = JSON.parse(theme)[dark ? "dark" : "light"];
  const box = document.createElement("div");
  box.style.cssText =
    `position:fixed;pointer-events:none;z-index:2147483647;border:2px solid ${colours.accent};` +
    `background:${colours.scrim};border-radius:5px;transition:all 60ms ease-out;display:none`;
  const hint = document.createElement("div");
  hint.textContent = message;
  hint.style.cssText =
    "position:fixed;top:12px;left:50%;transform:translateX(-50%);z-index:2147483647;" +
    `font:13px -apple-system,system-ui,sans-serif;color:${colours.text};background:${colours.floating};` +
    `border:1px solid ${colours.hairline};box-shadow:0 12px 30px ${colours.shadow};` +
    "padding:8px 12px;border-radius:10px;pointer-events:none";
  document.documentElement.append(box, hint);

  let current = null;
  /** Whether `element` cannot be zapped: the page itself or wong's own marks. */
  const ignored = (element) =>
    !element || element === document.documentElement || element === document.body ||
    element === box || element === hint;

  /** Outlines the element under the pointer and remembers it. */
  const onMove = (event) => {
    const element = document.elementFromPoint(event.clientX, event.clientY);
    if (ignored(element)) {
      box.style.display = "none";
      current = null;
      return;
    }
    current = element;
    const rect = element.getBoundingClientRect();
    Object.assign(box.style, {
      display: "block",
      left: `${rect.left}px`,
      top: `${rect.top}px`,
      width: `${rect.width}px`,
      height: `${rect.height}px`,
    });
  };

  /**
   * A chain of tag:nth-of-type steps that leads to `element`: from the
   * nearest ancestor with a usable id when `useIds`, else from <body>.
   * The walk goes all the way up. It used to stop after twelve steps and
   * still start the chain at <body>, so the selector of an element deeper
   * than that found nothing on the next visit, or another element. Ids
   * with four digits in a row look generated and are not used.
   * @param {Element} element
   * @param {boolean} useIds
   * @returns {string}
   */
  const chainTo = (element, useIds) => {
    const usableId = (node) => useIds && node.id && !/\d{4,}/.test(node.id);
    const steps = [];
    let node = element;
    while (node && node !== document.body && node.parentElement) {
      if (usableId(node)) {
        steps.unshift(`#${CSS.escape(node.id)}`);
        return steps.join(" > ");
      }
      const tag = node.tagName.toLowerCase();
      const siblings = Array.from(node.parentElement.children).filter((child) => child.tagName === node.tagName);
      steps.unshift(siblings.length > 1 ? `${tag}:nth-of-type(${siblings.indexOf(node) + 1})` : tag);
      node = node.parentElement;
    }
    // Reached <body>, or the top of a tree that is not under it.
    return node === document.body ? `body > ${steps.join(" > ")}` : steps.join(" > ");
  };

  /** Whether `selector` finds `element` and nothing else on this page. */
  const findsOnly = (selector, element) => {
    try {
      const found = document.querySelectorAll(selector);
      return found.length === 1 && found[0] === element;
    } catch (error) {
      return false;
    }
  };

  /**
   * A selector that finds this element again on the next visit: its id if
   * it has a usable one, else a chain of tag:nth-of-type steps from the
   * nearest ancestor with an id (or from <body>). An id that occurs twice
   * on the page is not relied on: the chain then starts at <body>.
   * @param {Element} element
   * @returns {string}
   */
  const selectorFor = (element) => {
    const short = chainTo(element, true);
    return findsOnly(short, element) ? short : chainTo(element, false);
  };

  /** Removes the outline, the hint and the listeners, then resolves. */
  const finish = (result) => {
    document.removeEventListener("mousemove", onMove, true);
    document.removeEventListener("click", onClick, true);
    document.removeEventListener("keydown", onKey, true);
    box.remove();
    hint.remove();
    resolve(result);
  };
  /** A click picks the outlined element; the page never sees it. */
  const onClick = (event) => {
    event.preventDefault();
    event.stopPropagation();
    if (current) finish(selectorFor(current));
  };
  /** Esc ends picking without a selector. */
  const onKey = (event) => {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      finish(null);
    }
  };
  document.addEventListener("mousemove", onMove, true);
  document.addEventListener("click", onClick, true);
  document.addEventListener("keydown", onKey, true);
});
