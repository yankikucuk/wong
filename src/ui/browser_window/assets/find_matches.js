// Counts the matches of the find bar's text on the page and says which of
// them WebKit has just selected (ADR 0042, "Find bar").
//
// WebKit's public find API (`findString:withConfiguration:`) highlights
// and selects one match at a time and only says whether there was one; it
// does not count them. This script runs right after it, in wong's own
// content world (the page cannot see or change it), with two arguments:
//
//   query          the text in the find bar
//   caseSensitive  whether the bar's "Aa" option is on
//
// It answers a JSON string `{"total": n, "current": i}`: `current` is the
// 1-based position of the selected match in page order, or 0 when the
// selection is not one of the counted matches (a match inside a frame, a
// shadow tree or a form field, which this script does not read).
//
// The page's visible text is read once into a folded copy and kept until
// the page changes (a MutationObserver marks it stale), so typing does not
// walk the page again on every key.
//
// Folding follows WebKit's own matching closely enough for counting:
// runs of white space are one space, curly quotes are straight ones,
// letters are compared without case and accents unless the case option is
// on (then both count, as in WebKit), and text in different blocks never
// runs together into one match.

/** Stands between text of different blocks, so no match runs across them. */
const BLOCK_BREAK = "￿";
/** Elements whose text is not drawn as page text, or lives in form fields. */
const SKIPPED = new Set(["SCRIPT", "STYLE", "NOSCRIPT", "TEMPLATE", "TEXTAREA", "INPUT", "SELECT", "OPTION"]);
/** Display values that keep an element's text in its parent's block. */
const INLINE_DISPLAYS = new Set(["inline", "inline-block", "inline-flex", "inline-grid", "contents", "ruby", "ruby-text"]);

/**
 * Folds one character the way the count compares text, or returns "" to
 * drop it (a combining accent).
 * @param {string} character one code point
 * @param {boolean} caseSensitive whether case and accents count
 * @returns {string}
 */
function foldCharacter(character, caseSensitive) {
  if (/\s/.test(character)) return " ";
  if (character === "‘" || character === "’") return "'";
  if (character === "“" || character === "”") return "\"";
  // WebKit (seen on macOS 27): without case it also ignores accents
  // ("cafe" finds "Café"); with case it keeps them ("cafe" misses "café").
  if (caseSensitive) return character;
  return character.normalize("NFD").toLowerCase().replace(/\p{M}/gu, "");
}

/**
 * Folds a whole string, collapsing runs of spaces, and keeps for every
 * folded character the offset in `text` it came from.
 *
 * The pieces are joined once at the end, and whether the last one was a
 * space is remembered: asking the growing string `endsWith` made the
 * engine flatten it on every character, which grew with the square of
 * the page's length.
 * @param {string} text
 * @param {boolean} caseSensitive
 * @returns {{folded: string, origins: number[]}}
 */
function fold(text, caseSensitive) {
  const pieces = [];
  const origins = [];
  let lastWasSpace = false;
  for (let offset = 0; offset < text.length; ) {
    const codePoint = text.codePointAt(offset);
    const character = String.fromCodePoint(codePoint);
    const piece = character === BLOCK_BREAK ? BLOCK_BREAK : foldCharacter(character, caseSensitive);
    for (const part of piece) {
      if (part === " " && lastWasSpace) continue;
      lastWasSpace = part === " ";
      pieces.push(part);
      for (let unit = 0; unit < part.length; unit++) origins.push(offset);
    }
    offset += character.length;
  }
  return { folded: pieces.join(""), origins };
}

/**
 * The nearest ancestor of `element` (itself included) that is laid out as
 * a block, or the body. `blocks` caches the answer per starting element.
 * @param {Element} element
 * @param {Map<Element, Element>} blocks
 * @returns {Element}
 */
function blockOf(element, blocks) {
  let current = element;
  while (current && current !== document.body) {
    if (blocks.has(current)) return blocks.get(current);
    const display = getComputedStyle(current).display;
    if (!INLINE_DISPLAYS.has(display)) {
      blocks.set(element, current);
      return current;
    }
    current = current.parentElement;
  }
  return document.body;
}

/**
 * Whether the text inside `element` is drawn. `shown` caches the answer.
 * @param {Element} element
 * @param {Map<Element, boolean>} shown
 * @returns {boolean}
 */
function isShown(element, shown) {
  if (shown.has(element)) return shown.get(element);
  let answer = true;
  for (let current = element; current; current = current.parentElement) {
    if (SKIPPED.has(current.tagName)) { answer = false; break; }
  }
  if (answer && element.checkVisibility) {
    answer = element.checkVisibility({ visibilityProperty: true, contentVisibilityAuto: true });
  }
  shown.set(element, answer);
  return answer;
}

/**
 * Reads the page's visible text: one string, with a block break between
 * text in different blocks, and where each text node starts in it.
 * @returns {{text: string, starts: Map<Text, number>}}
 */
function readPage() {
  const starts = new Map();
  const blocks = new Map();
  const shown = new Map();
  let text = "";
  let lastBlock = null;
  const root = document.body || document.documentElement;
  if (!root) return { text, starts };
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const parent = node.parentElement;
    if (!parent || !node.data || !isShown(parent, shown)) continue;
    const block = blockOf(parent, blocks);
    if (lastBlock && block !== lastBlock) text += BLOCK_BREAK;
    lastBlock = block;
    starts.set(node, text.length);
    text += node.data;
  }
  return { text, starts };
}

/**
 * The page's text and its folded copies, read again only when the page
 * changed since. Kept on the content world's global object between runs.
 * @returns {{page: {text: string, starts: Map<Text, number>}, folds: Object}}
 */
function pageIndex() {
  const state = (globalThis.wongFindState ??= { page: null, folds: {} });
  if (!state.observer) {
    state.observer = new MutationObserver(() => { state.page = null; state.folds = {}; });
    state.observer.observe(document, { subtree: true, childList: true, characterData: true, attributes: true });
  }
  if (!state.page) state.page = readPage();
  return state;
}

const state = pageIndex();
const foldKey = caseSensitive ? "cased" : "uncased";
const page = (state.folds[foldKey] ??= fold(state.page.text, caseSensitive));
const needle = fold(query, caseSensitive).folded;
if (!needle.trim()) return JSON.stringify({ total: 0, current: 0 });

// Where the selection WebKit just made starts, in the page's text.
let selected = -1;
const selection = getSelection();
if (selection && selection.rangeCount > 0) {
  const range = selection.getRangeAt(0);
  if (state.page.starts.has(range.startContainer)) {
    selected = state.page.starts.get(range.startContainer) + range.startOffset;
  }
}

let total = 0;
let current = 0;
for (let at = page.folded.indexOf(needle); at !== -1; at = page.folded.indexOf(needle, at + needle.length)) {
  total += 1;
  const origin = page.origins[at];
  const end = page.origins[at + needle.length - 1];
  if (current === 0 && selected >= origin && selected <= end) current = total;
}
return JSON.stringify({ total, current });
