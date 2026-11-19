/**
 * wong "YouTube ads" category: the page-world user script (project
 * decision 88, ADR 0051).
 *
 * Written for wong from its own reading of YouTube's public page data
 * (research of 2026-11-19). It reuses no filter-list scriptlet code.
 *
 * Why a script at all
 * -------------------
 * YouTube serves its video ads from its own hosts and decides them inside
 * the "player response" JSON: `adPlacements`, `playerAds` and `adSlots`
 * tell the player when to stop the video for an ad. Content rules can
 * block requests and hide elements, but they cannot edit that JSON, and
 * in the research the rules alone still let pre-rolls play. Feeds, search
 * results and the watch-page sidebar carry ad cards as `adSlotRenderer`
 * (and similar) items in the same kind of data.
 *
 * That data reaches the page in three ways:
 *
 *   1. inline in the HTML, as `var ytInitialPlayerResponse = {...}` and
 *      `var ytInitialData = {...}`;
 *   2. as `fetch` responses of `/youtubei/v1/...` during in-app
 *      navigation;
 *   3. now and then through `XMLHttpRequest`, or `JSON.parse` of a
 *      string the page already holds.
 *
 * The script removes the ad fields and ad cards from every one of those
 * copies before the player reads them, and changes nothing else.
 *
 * Every copy, and every object that carries ad fields
 * ---------------------------------------------------
 * The player keeps more than one copy of its data. An earlier version
 * cleaned only objects shaped like a full player response and left alone
 * the partial player updates YouTube also sends (objects with only
 * `adPlacements`, `playerAds` and `playerConfig`). The player then waited
 * for an ad that never came and the video stalled, which is worse than
 * an ad. So any object that holds `adPlacements` or `playerAds` is
 * cleaned. A lone `adSlots` elsewhere is left alone, because that generic
 * name may mean something else.
 *
 * Rules this script keeps (ADR 0051)
 * ----------------------------------
 * - It runs in the page's own content world at document start, because
 *   only there can it see the page's `fetch`, `JSON.parse` and the two
 *   bootstrap variables. wong attaches it only to the main frame of
 *   www.youtube.com and m.youtube.com pages, and it checks the host again
 *   here and returns at once anywhere else.
 * - It talks to nobody: it posts to no message handler (wong registers
 *   none in the page world), sends no request of its own, and reads no
 *   cookies or storage.
 * - It never edits a request the page sends. It only reads and cleans
 *   responses of the endpoints listed in `AD_BEARING_PATH`; every other
 *   response is passed on without being read.
 * - It leaves no globals of its own. The only properties it defines on
 *   `window` are `ytInitialPlayerResponse` and `ytInitialData`, the two
 *   names YouTube's page assigns itself, so it can clean them as they
 *   are set; it also wraps `fetch`, `JSON.parse` and three members of
 *   `XMLHttpRequest.prototype`.
 * - It fails open: any error while cleaning returns the original value
 *   untouched, so a change on YouTube's side can bring ads back but
 *   should not stop a video from playing.
 */
(() => {
  "use strict";

  /** The only hosts the script acts on. */
  const YOUTUBE_HOSTS = new Set(["www.youtube.com", "m.youtube.com"]);
  if (!YOUTUBE_HOSTS.has(location.hostname)) {
    return;
  }

  /** Player-response fields that carry video ad decisions. */
  const PLAYER_AD_FIELDS = ["adPlacements", "playerAds", "adSlots"];

  /** Renderer names of ad cards inside feed, search and sidebar lists. */
  const AD_CARD_RENDERERS = new Set([
    "adSlotRenderer",
    "promotedSparklesWebRenderer",
    "promotedVideoRenderer",
    "searchPyvRenderer",
    "displayAdRenderer",
    "compactPromotedVideoRenderer",
  ]);

  /**
   * Request paths whose responses may carry ad decisions. Any other
   * response passes through without being read, so the cost elsewhere is
   * one string test per request.
   */
  const AD_BEARING_PATH =
    /^\/youtubei\/v1\/(player|next|browse|search|get_watch|navigation\/resolve_url|reel\/reel_watch_sequence|reel\/reel_item_watch)\b/;

  /** Strings a body must contain before it is worth parsing and walking. */
  const AD_HINTS = [
    '"adPlacements"',
    '"playerAds"',
    '"adSlots"',
    '"adSlotRenderer"',
    '"isAd"',
    "promotedSparklesWebRenderer",
  ];

  /** Walk limits, so an unexpectedly huge object cannot stall the page. */
  const MAXIMUM_DEPTH = 40;
  const MAXIMUM_NODES = 200000;

  // The originals, kept before the page can replace them. The wrappers
  // below call these, never whatever `window` holds later.
  const originalParse = JSON.parse;
  const originalStringify = JSON.stringify;
  const originalFetch = window.fetch;
  const OriginalResponse = window.Response;
  const originalResponseText = Response.prototype.text;
  const originalXhrOpen = XMLHttpRequest.prototype.open;
  const originalXhrResponse = Object.getOwnPropertyDescriptor(XMLHttpRequest.prototype, "response").get;
  const originalXhrResponseText = Object.getOwnPropertyDescriptor(XMLHttpRequest.prototype, "responseText").get;
  const reflectApply = Reflect.apply;

  /** Whether a text body might contain ad data. */
  function mightContainAds(text) {
    return typeof text === "string" && AD_HINTS.some((hint) => text.includes(hint));
  }

  /** Whether `object` has one of the ad card renderers as a key. */
  function hasAdCardRenderer(object) {
    return Object.keys(object).some((key) => AD_CARD_RENDERERS.has(key));
  }

  /** Whether an array item is an ad card that should be dropped. */
  function isAdCard(item) {
    if (item === null || typeof item !== "object") {
      return false;
    }
    if (hasAdCardRenderer(item)) {
      return true;
    }
    // Home grid cells wrap their card: { richItemRenderer: { content: { adSlotRenderer } } }.
    const gridContent = item.richItemRenderer && item.richItemRenderer.content;
    if (gridContent && typeof gridContent === "object" && hasAdCardRenderer(gridContent)) {
      return true;
    }
    // Shorts feed entries flagged as ads.
    const reel = item.command && item.command.reelWatchEndpoint;
    return Boolean(reel && reel.adClientParams && reel.adClientParams.isAd);
  }

  /**
   * Whether `node` is player data whose ad fields must go: a full player
   * response, or a partial player update that holds ad fields (see "Every
   * copy" above for why the partial ones matter).
   */
  function carriesPlayerAds(node) {
    return (
      "adPlacements" in node ||
      "playerAds" in node ||
      "playabilityStatus" in node ||
      "videoDetails" in node ||
      "streamingData" in node
    );
  }

  /** Deletes the player ad fields `node` owns. */
  function removePlayerAdFields(node) {
    for (const field of PLAYER_AD_FIELDS) {
      if (Object.prototype.hasOwnProperty.call(node, field)) {
        delete node[field];
      }
    }
  }

  /**
   * Removes ad fields and ad cards from `root` in place and returns it.
   * The walk is iterative, with a depth and node budget, so deep or huge
   * data cannot overflow the stack or hold the page for long.
   */
  function removeAds(root) {
    if (root === null || typeof root !== "object") {
      return root;
    }
    const pending = [[root, 0]];
    let visited = 0;
    while (pending.length > 0 && visited < MAXIMUM_NODES) {
      const [node, depth] = pending.pop();
      visited += 1;
      if (Array.isArray(node)) {
        // Backwards, so removing an item does not shift the ones still to see.
        for (let index = node.length - 1; index >= 0; index -= 1) {
          const item = node[index];
          if (isAdCard(item)) {
            node.splice(index, 1);
          } else if (depth < MAXIMUM_DEPTH && item !== null && typeof item === "object") {
            pending.push([item, depth + 1]);
          }
        }
        continue;
      }
      // The body root counts as player data too: an ad-break reply is
      // nothing but ad fields.
      if (node === root || carriesPlayerAds(node)) {
        removePlayerAdFields(node);
      }
      if (depth < MAXIMUM_DEPTH) {
        for (const key of Object.keys(node)) {
          const child = node[key];
          if (child !== null && typeof child === "object") {
            pending.push([child, depth + 1]);
          }
        }
      }
    }
    return root;
  }

  /** Cleans `value` in place; on any error it is returned as it was. */
  function removeAdsSafely(value) {
    try {
      removeAds(value);
    } catch (error) {
      // Fail open: an unexpected shape must never break the page.
    }
    return value;
  }

  /** Whether `address` is a YouTube endpoint whose answer can carry ads. */
  function isAdBearingAddress(address) {
    try {
      const parsed = new URL(address, location.href);
      return YOUTUBE_HOSTS.has(parsed.hostname) && AD_BEARING_PATH.test(parsed.pathname);
    } catch (error) {
      return false;
    }
  }

  /**
   * A proxy keeps the wrapped function's name, length and native-looking
   * `toString()`, so the page's own checks see the shapes they expect.
   */
  function wrapFunction(target, apply) {
    return new Proxy(target, { apply });
  }

  // 1. Inline bootstrap data. `var name = {...}` in a classic script
  //    assigns to an existing property of `window`, so a setter defined
  //    here sees the object before the player does.
  function cleanWhenAssigned(name) {
    let current;
    Object.defineProperty(window, name, {
      configurable: true,
      enumerable: true,
      get() {
        return current;
      },
      set(value) {
        current = removeAdsSafely(value);
      },
    });
  }
  cleanWhenAssigned("ytInitialPlayerResponse");
  cleanWhenAssigned("ytInitialData");

  /** A response like `response` whose body is `text`. */
  function responseWithBody(response, text) {
    const cleaned = new OriginalResponse(text, {
      status: response.status,
      statusText: response.statusText,
      headers: response.headers,
    });
    // A constructed response has an empty `url` and `redirected` false;
    // the player reads both.
    Object.defineProperty(cleaned, "url", { value: response.url });
    Object.defineProperty(cleaned, "redirected", { value: response.redirected });
    return cleaned;
  }

  /** The response of an ad-bearing request, with its ads removed. */
  async function cleanedFetchResponse(response) {
    try {
      const text = await reflectApply(originalResponseText, response.clone(), []);
      if (!mightContainAds(text)) {
        return response;
      }
      const body = removeAdsSafely(reflectApply(originalParse, JSON, [text]));
      return responseWithBody(response, reflectApply(originalStringify, JSON, [body]));
    } catch (error) {
      return response;
    }
  }

  // 2. fetch: the request goes out exactly as the page made it. Only the
  //    answer of an ad-bearing endpoint is replaced by a cleaned copy;
  //    every other answer is returned untouched and never read.
  window.fetch = wrapFunction(originalFetch, (target, thisArgument, argumentList) => {
    // The address is read before the request goes out, and a resource
    // whose string form throws is simply not cleaned: the original fetch
    // then meets it exactly as it would without the script.
    let address = "";
    try {
      const request = argumentList[0];
      address = request instanceof Request ? request.url : String(request);
    } catch (error) {
      address = "";
    }
    const pending = reflectApply(target, thisArgument, argumentList);
    if (!isAdBearingAddress(address)) {
      return pending;
    }
    return pending.then(cleanedFetchResponse);
  });

  // 3. XMLHttpRequest: `open` only notes the address (the request itself
  //    is not changed); the body is cleaned when the page reads it. A page
  //    may reuse one object for several requests, so `open` also forgets
  //    the body cleaned for the previous one.
  const xhrAddresses = new WeakMap();
  const xhrCleanedBodies = new WeakMap();
  XMLHttpRequest.prototype.open = wrapFunction(originalXhrOpen, (target, thisArgument, argumentList) => {
    xhrCleanedBodies.delete(thisArgument);
    xhrAddresses.set(thisArgument, String(argumentList[1]));
    return reflectApply(target, thisArgument, argumentList);
  });

  /** The cleaned body of a finished ad-bearing request, or undefined. */
  function cleanedXhrBody(xhr) {
    if (xhr.readyState !== 4 || !isAdBearingAddress(xhrAddresses.get(xhr) || "")) {
      return undefined;
    }
    if (xhrCleanedBodies.has(xhr)) {
      return xhrCleanedBodies.get(xhr);
    }
    let cleaned;
    try {
      const raw = reflectApply(originalXhrResponse, xhr, []);
      if (typeof raw === "string" && mightContainAds(raw)) {
        const body = removeAdsSafely(reflectApply(originalParse, JSON, [raw]));
        cleaned = reflectApply(originalStringify, JSON, [body]);
      } else if (raw !== null && typeof raw === "object" && xhr.responseType === "json") {
        cleaned = removeAdsSafely(raw);
      }
    } catch (error) {
      cleaned = undefined;
    }
    xhrCleanedBodies.set(xhr, cleaned);
    return cleaned;
  }

  for (const [property, originalGetter] of [
    ["response", originalXhrResponse],
    ["responseText", originalXhrResponseText],
  ]) {
    Object.defineProperty(XMLHttpRequest.prototype, property, {
      configurable: true,
      enumerable: true,
      get: wrapFunction(originalGetter, (target, thisArgument, argumentList) => {
        const cleaned = cleanedXhrBody(thisArgument);
        // `responseText` of a JSON request is not a string body: the
        // original getter throws there, and must keep doing so.
        if (cleaned === undefined || (property === "responseText" && typeof cleaned !== "string")) {
          return reflectApply(target, thisArgument, argumentList);
        }
        return cleaned;
      }),
    });
  }

  // 4. JSON.parse: the last line, for player data parsed from strings the
  //    page already holds (embedded configuration, for example). Only
  //    strings that mention an ad field are walked, so ordinary parsing
  //    costs one substring test.
  JSON.parse = wrapFunction(originalParse, (target, thisArgument, argumentList) => {
    const value = reflectApply(target, thisArgument, argumentList);
    if (value !== null && typeof value === "object" && mightContainAds(argumentList[0])) {
      return removeAdsSafely(value);
    }
    return value;
  });
})();
