// wong's link hints (decision 50), like Vimium's: View > Click with the
// Keyboard (⌃⌥F) labels every visible link and control on the page with
// letters from the home row; typing a label clicks it. Holding ⇧ while
// typing the last letter opens a link in a new background tab. Esc, a
// click, or a label that matches nothing ends it.
//
// Runs in wong's own content world, so the page cannot see or call it.
// Labels live in a closed shadow root, so page styles cannot change them.
"use strict";

(() => {
  if (globalThis.wongShowHints) {
    return;
  }
  const LETTERS = "asdfghjkl";
  const CLICKABLE = [
    "a[href]",
    "button",
    "input:not([type=hidden])",
    "select",
    "textarea",
    "summary",
    "label[for]",
    "[role=button]",
    "[role=link]",
    "[role=tab]",
    "[role=menuitem]",
    "[role=checkbox]",
    "[contenteditable=true]",
    "[tabindex]:not([tabindex='-1'])",
  ].join(",");

  /** Labels: single letters while they suffice, then pairs. */
  function labels(count) {
    if (count <= LETTERS.length) {
      return [...LETTERS].slice(0, count);
    }
    const pairs = [];
    for (const first of LETTERS) {
      for (const second of LETTERS) {
        pairs.push(first + second);
      }
    }
    return pairs.slice(0, count);
  }

  /** Whether `element` can be seen in the window right now. */
  function isVisible(element) {
    const box = element.getBoundingClientRect();
    if (box.width < 2 || box.height < 2) return false;
    if (box.bottom < 0 || box.right < 0 || box.top > innerHeight || box.left > innerWidth) return false;
    const style = getComputedStyle(element);
    if (style.visibility === "hidden" || style.display === "none" || Number(style.opacity) === 0) return false;
    // The element itself (or one of its children) must be on top at its centre.
    const x = Math.min(Math.max(box.left + box.width / 2, 0), innerWidth - 1);
    const y = Math.min(Math.max(box.top + box.height / 2, 0), innerHeight - 1);
    const top = document.elementFromPoint(x, y);
    return top !== null && (top === element || element.contains(top) || top.contains(element));
  }

  // Whether the labels are on the page right now.
  let showing = false;

  /**
   * Shows the labels and waits for typing. Resolves when the hints end:
   * with a link's address when ⇧ asked for it in a new tab (wong opens
   * it), otherwise with null.
   * @param {string} theme wong's colour tokens as JSON (`page_theme.rs`)
   * @returns {Promise<string | null>}
   */
  globalThis.wongShowHints = (theme) => new Promise((resolve) => {
    // Asked again while the labels are up (the command chosen twice):
    // the labels on the page stay the only ones. A second set used to be
    // laid over them, with a second set of listeners.
    if (showing) {
      resolve(null);
      return;
    }
    const targets = [...document.querySelectorAll(CLICKABLE)].filter(isVisible).slice(0, LETTERS.length ** 2);
    if (targets.length === 0) {
      resolve(null);
      return;
    }
    showing = true;
    const names = labels(targets.length);
    const host = document.createElement("wong-hints");
    const shadow = host.attachShadow({ mode: "closed" });
    const style = document.createElement("style");
    // The labels are drawn with wong's colour tokens (`page_theme.rs`),
    // the set for the window's appearance; no colour is written here.
    // They are key labels turned inside out: the text colour as the
    // fill and the card colour as the text, so a label stands out on a
    // page of the same appearance, where a quiet chip would not.
    const dark = matchMedia("(prefers-color-scheme: dark)").matches;
    const colours = JSON.parse(theme)[dark ? "dark" : "light"];
    style.textContent = `
      :host { all: initial; }
      .hint { position: fixed; z-index: 2147483647; padding: 1px 5px; border-radius: 5px;
        font: 600 12px/16px -apple-system, sans-serif; letter-spacing: 0.04em; text-transform: uppercase;
        color: ${colours.card}; background: ${colours.text};
        border: 1px solid ${colours.hairline}; box-shadow: 0 1px 3px ${colours.shadow}; }
      .hint .typed { opacity: 0.35; }
      .hint.hidden { display: none; }
    `;
    shadow.append(style);
    const hints = targets.map((element, index) => {
      const box = element.getBoundingClientRect();
      const hint = document.createElement("div");
      hint.className = "hint";
      hint.textContent = names[index];
      hint.style.left = `${Math.max(box.left, 0)}px`;
      hint.style.top = `${Math.max(box.top, 0)}px`;
      shadow.append(hint);
      return { element, name: names[index], hint };
    });
    document.documentElement.append(host);

    let typed = "";
    /** Removes the labels and listeners and resolves with `href`. */
    const finish = (href = null) => {
      showing = false;
      removeEventListener("keydown", onKey, true);
      removeEventListener("mousedown", end, true);
      removeEventListener("scroll", end, true);
      host.remove();
      resolve(href);
    };
    const end = () => finish();
    /**
     * Acts on a chosen label: hands a link to wong for a new tab, or
     * focuses the element and clicks it (text fields are only focused).
     */
    const activate = (target, newTab) => {
      const element = target.element;
      if (newTab && element instanceof HTMLAnchorElement && element.href) {
        finish(element.href);
        return;
      }
      finish();
      element.focus({ preventScroll: true });
      if (!(element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement || element.isContentEditable)) {
        element.click();
      }
    };
    /** Every key goes to the hints while they show, never to the page. */
    const onKey = (event) => {
      event.preventDefault();
      event.stopImmediatePropagation();
      if (event.key === "Escape") {
        finish();
        return;
      }
      if (event.key === "Backspace") {
        typed = typed.slice(0, -1);
      } else if (event.key.length === 1 && LETTERS.includes(event.key.toLowerCase())) {
        typed += event.key.toLowerCase();
      } else {
        return;
      }
      const matching = hints.filter((target) => target.name.startsWith(typed));
      if (matching.length === 0) {
        finish();
        return;
      }
      if (matching.length === 1 && matching[0].name === typed) {
        activate(matching[0], event.shiftKey);
        return;
      }
      for (const target of hints) {
        const shown = target.name.startsWith(typed);
        target.hint.classList.toggle("hidden", !shown);
        if (shown) {
          target.hint.replaceChildren();
          const done = document.createElement("span");
          done.className = "typed";
          done.textContent = typed;
          target.hint.append(done, target.name.slice(typed.length));
        }
      }
    };
    addEventListener("keydown", onKey, true);
    addEventListener("mousedown", end, true);
    addEventListener("scroll", end, true);
  });
})();
