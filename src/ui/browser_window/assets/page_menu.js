// The page context menu (project decision 57; ADR 0036).
//
// WebKit tells an app that a menu is about to open, but not what was
// under the pointer. This script says so: at every right click it reports
// the link, the picture and the selection there, and whether the click
// was in something the user types into. wong builds the menu from that
// (`model/page_menu.rs`).
//
// It runs in every frame, in wong's own content world: the page's scripts
// cannot see it, call it or post on its channel. It changes nothing in
// the page and never stops the event, so a page that shows a menu of its
// own still does.
(() => {
  "use strict";
  const channel = window.webkit?.messageHandlers?.wongPageMenu;
  if (!channel) {
    return;
  }

  // How much text is sent at most; wong shortens it further.
  const LONGEST_TEXT = 2000;

  // The absolute address `value` stands for on this page.
  const addressOf = (value) => {
    if (!value) {
      return null;
    }
    try {
      return new URL(value, document.baseURI).href;
    } catch {
      return null;
    }
  };

  const report = (event) => {
    // From the clicked element outwards, through open shadow roots.
    const path = typeof event.composedPath === "function" ? event.composedPath() : [event.target];
    let link = null;
    let linkText = "";
    let image = null;
    let editable = false;
    for (const node of path) {
      if (!(node instanceof Element)) {
        continue;
      }
      const name = node.localName;
      if (link === null && (name === "a" || name === "area")) {
        link = addressOf(node.getAttribute("href") ?? node.getAttribute("xlink:href"));
        linkText = (node.textContent || "").slice(0, LONGEST_TEXT);
      }
      if (image === null && name === "img") {
        image = addressOf(node.currentSrc || node.getAttribute("src"));
      }
      if (name === "input" || name === "textarea" || node.isContentEditable) {
        editable = true;
      }
    }
    const selection = String(window.getSelection() ?? "").slice(0, LONGEST_TEXT);
    channel.postMessage(JSON.stringify({ link, linkText, image, selection, editable }));
  };

  // On the window, in the capture phase, added before the page's own
  // scripts run: the report leaves before a page's listener can stop
  // the event.
  window.addEventListener("contextmenu", report, { capture: true });
})();
