# 0018: Boosts and Zaps

Date: 2026-11-13
Status: accepted (project decision 39)

Per-site looks, as Zen has them: a Boost changes how a site looks, a Zap
hides parts of it. The owner picked both among Zen's features; the details
are Friday's defaults, reported to the owner.

- **One style sheet per site.** `site_styles.rs` stores, per site (the
  same site key as protection and zoom), a Boost (font, brightness,
  contrast, saturation from -50 to +50 percent, inverted colours, the
  user's own CSS) and the Zap selectors, and turns them into CSS. It is
  pure and tested, and stored in the settings as JSON.
- **Inverted colours, not "dark".** The look inverts the page and turns
  pictures and video back. It was first called "Dark look", but on a site
  that is already dark it makes it light, so it is named for what it does.
- **Getting the CSS into pages.** Each tab's configuration gets a
  document-start script, in wong's own content world, carrying every
  site's CSS as it was when the tab opened, so pages are styled before
  they first draw. WebKit has no public way to replace one content world's
  user scripts (an attempt to call `removeAllUserScriptsFromContentWorld:`
  crashed wong: the method is not public), so the current CSS is also
  applied when a page commits and finishes loading and, after a change,
  to the open pages it concerns: the edited site's pages after a Boost or
  Zap change, every open page after an import or a change in Settings.
  A tab older than a change may show the old look for a moment while a
  page loads.
- **Boost editor.** Since decision 55 a panel of the shared kind
  (`design::panel`; first a transient popover) with the controls; every
  change is saved and applied at once (the CSS field when it is left). Reset removes the Boost but keeps the Zaps.
- **Zap.** `assets/zap.js` runs through `callAsyncJavaScript` in wong's
  world: it outlines the element under the pointer and resolves with a
  selector for the clicked element (its id if usable, else a
  `tag:nth-of-type` chain from the nearest ancestor with an id), or null
  on Esc. The native side saves it and asks again until Esc. No message
  channel is needed. The outline and hint are page elements while picking,
  so a page could notice them; they are removed when picking ends.
  Selectors that could break out of their rule (`{`, `}`, `;`, `<`) are
  refused, and a site keeps at most 100.
- **Private windows** offer neither editor, so they never store which
  sites were visited. Saved Boosts and Zaps are not applied there either
  (changed by ADR 0033): the style element is visible to the site.
- **Undo.** View > Show Hidden Elements forgets the shown site's Zaps;
  Settings > Websites > Site looks removes a site's Boost and Zaps.
