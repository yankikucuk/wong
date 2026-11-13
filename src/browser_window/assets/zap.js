// Zap picking (project decision 39), run by `site_style_views` with
// callAsyncJavaScript in wong's own content world, so the page cannot see
// or call it. It highlights the element under the pointer and resolves
// with a CSS selector for the element the user clicks, or null when the
// user presses Esc. The native side hides the element, saves the selector
// and calls this again until Esc.
//
// `message` (argument): the hint shown at the top of the page.
return await new Promise((resolve) => {
  const box = document.createElement("div");
  box.style.cssText =
    "position:fixed;pointer-events:none;z-index:2147483647;border:2px solid #ff3b30;" +
    "background:rgba(255,59,48,0.12);border-radius:4px;transition:all 60ms ease-out;display:none";
  const hint = document.createElement("div");
  hint.textContent = message;
  hint.style.cssText =
    "position:fixed;top:12px;left:50%;transform:translateX(-50%);z-index:2147483647;" +
    "font:13px -apple-system,system-ui,sans-serif;color:#fff;background:rgba(0,0,0,0.78);" +
    "padding:8px 14px;border-radius:10px;pointer-events:none";
  document.documentElement.append(box, hint);

  let current = null;
  const ignored = (element) =>
    !element || element === document.documentElement || element === document.body ||
    element === box || element === hint;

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

  // A selector that finds this element again on the next visit: its id if
  // it has a usable one, else a chain of tag:nth-of-type steps from the
  // nearest ancestor with an id (or from <body>).
  const selectorFor = (element) => {
    const usableId = (node) => node.id && !/\d{4,}/.test(node.id);
    if (usableId(element)) return `#${CSS.escape(element.id)}`;
    const steps = [];
    let node = element;
    while (node && node !== document.body && node.parentElement && steps.length < 12) {
      if (usableId(node)) {
        steps.unshift(`#${CSS.escape(node.id)}`);
        return steps.join(" > ");
      }
      const tag = node.tagName.toLowerCase();
      const siblings = Array.from(node.parentElement.children).filter((child) => child.tagName === node.tagName);
      steps.unshift(siblings.length > 1 ? `${tag}:nth-of-type(${siblings.indexOf(node) + 1})` : tag);
      node = node.parentElement;
    }
    return `body > ${steps.join(" > ")}`;
  };

  const finish = (result) => {
    document.removeEventListener("mousemove", onMove, true);
    document.removeEventListener("click", onClick, true);
    document.removeEventListener("keydown", onKey, true);
    box.remove();
    hint.remove();
    resolve(result);
  };
  const onClick = (event) => {
    event.preventDefault();
    event.stopPropagation();
    if (current) finish(selectorFor(current));
  };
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
