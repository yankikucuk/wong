// Offline check of wong's YouTube page script (ADR 0051), without a
// browser and without the network.
//
// Runs `youtube-ads.js` in a fresh Node.js `vm` context with small
// stand-ins for the browser objects it touches, then checks what decision
// 88 asks of it:
//
// - the ad fields and ad cards are removed from every copy of the data:
//   the inline bootstrap variables, fetch and XMLHttpRequest answers,
//   JSON.parse, and partial player updates (the v2 stall);
// - unrelated data, other endpoints' answers and the requests the page
//   sends are left exactly as they were;
// - it sends nothing itself, reads no cookies or storage and leaves no
//   global of its own;
// - on any other host it changes nothing at all.
//
// Usage: node offline-check.mjs <path to youtube-ads.js>
// Prints one PASS or FAIL line per check; exits 1 when any check fails.

import { readFileSync } from "node:fs";
import vm from "node:vm";

const source = readFileSync(process.argv[2], "utf8");
let failures = 0;

/** Prints the outcome of one check. */
function check(name, passed) {
  console.log(`${passed ? "PASS" : "FAIL"} ${name}`);
  if (!passed) {
    failures += 1;
  }
}

/** Player data with every kind of ad the script knows, plus content. */
function sampleBody() {
  return {
    playabilityStatus: { status: "OK" },
    adPlacements: [1],
    playerAds: [1],
    adSlots: [1],
    unrelated: { adSlots: "keep me" },
    partialUpdate: { adPlacements: [1], playerAds: [1], playerConfig: { keep: true } },
    contents: [
      { richItemRenderer: { content: { adSlotRenderer: {} } } },
      { videoRenderer: { videoId: "a" } },
      { adSlotRenderer: {} },
      { command: { reelWatchEndpoint: { adClientParams: { isAd: true } } } },
    ],
  };
}

/** Whether `value` is `sampleBody()` with exactly the ads removed. */
function isCleaned(value) {
  return (
    !("adPlacements" in value) &&
    !("playerAds" in value) &&
    !("adSlots" in value) &&
    value.unrelated.adSlots === "keep me" &&
    !("adPlacements" in value.partialUpdate) &&
    !("playerAds" in value.partialUpdate) &&
    value.partialUpdate.playerConfig.keep === true &&
    value.contents.length === 1 &&
    value.contents[0].videoRenderer.videoId === "a"
  );
}

/**
 * A fresh context on `address`, with stand-ins for fetch, XMLHttpRequest,
 * cookies and storage that record every use.
 */
function makePage(address) {
  const record = { fetches: [], cookieReads: 0, storageReads: 0 };
  const context = vm.createContext({
    location: new URL(address),
    URL,
    Request,
    Response,
    console,
  });
  vm.runInContext("globalThis.window = globalThis;", context);
  context.fetch = async function fetch(resource, init) {
    record.fetches.push({ resource, init });
    return new Response(JSON.stringify(sampleBody()), { status: 200 });
  };
  class FakeXMLHttpRequest {
    open(method, address) {
      this.address = address;
    }
    get readyState() {
      return 4;
    }
    get responseType() {
      return "";
    }
    // `fakeBody`, when a check sets it, stands for the server's answer.
    get response() {
      return this.fakeBody ?? JSON.stringify(sampleBody());
    }
    get responseText() {
      return this.fakeBody ?? JSON.stringify(sampleBody());
    }
  }
  context.XMLHttpRequest = FakeXMLHttpRequest;
  Object.defineProperty(context, "document", {
    value: Object.defineProperty({}, "cookie", {
      get() {
        record.cookieReads += 1;
        return "";
      },
    }),
  });
  for (const name of ["localStorage", "sessionStorage", "indexedDB"]) {
    Object.defineProperty(context, name, {
      get() {
        record.storageReads += 1;
        return undefined;
      },
    });
  }
  return { context, record };
}

/** The global names and the identities of the functions the script wraps. */
function snapshot(context) {
  return vm.runInContext(
    `({ names: Object.getOwnPropertyNames(globalThis).sort(),
        parse: JSON.parse, fetch: window.fetch, open: XMLHttpRequest.prototype.open })`,
    context,
  );
}

// On YouTube.
{
  const { context, record } = makePage("https://www.youtube.com/watch?v=x");
  const before = snapshot(context);
  vm.runInContext(source, context);
  const after = snapshot(context);
  const added = after.names.filter((name) => !before.names.includes(name));
  check(
    "youtube: only YouTube's own two bootstrap names are defined",
    JSON.stringify(added) === JSON.stringify(["ytInitialData", "ytInitialPlayerResponse"]),
  );
  check("youtube: JSON.parse, fetch and open are wrapped", after.parse !== before.parse && after.fetch !== before.fetch && after.open !== before.open);
  check(
    "youtube: the wrappers still look native",
    vm.runInContext("Function.prototype.toString.call(JSON.parse).includes('[native code]')", context),
  );

  const parsed = vm.runInContext(`JSON.parse(${JSON.stringify(JSON.stringify(sampleBody()))})`, context);
  check("JSON.parse: ads removed from every copy, content kept", isCleaned(parsed));

  vm.runInContext(`var ytInitialPlayerResponse = ${JSON.stringify(sampleBody())};`, context);
  check("inline ytInitialPlayerResponse: ads removed", isCleaned(context.ytInitialPlayerResponse));

  const init = { method: "POST", body: '{"context":{}}', headers: { "Content-Type": "application/json" } };
  const playerAnswer = await vm.runInContext(
    "(init) => fetch('https://www.youtube.com/youtubei/v1/player?prettyPrint=false', init).then((r) => r.json())",
    context,
  )(init);
  check("fetch /player: ads removed", isCleaned(playerAnswer));
  const sent = record.fetches[0];
  check(
    "fetch /player: the request went out unchanged",
    record.fetches.length === 1 &&
      sent.resource === "https://www.youtube.com/youtubei/v1/player?prettyPrint=false" &&
      sent.init === init &&
      sent.init.body === '{"context":{}}',
  );

  const otherAnswer = await vm.runInContext(
    "fetch('https://www.youtube.com/youtubei/v1/log_event').then((r) => r.text())",
    context,
  );
  check("fetch of another endpoint: answer untouched", otherAnswer.includes('"adPlacements"'));
  check("fetch: the script sent no request of its own", record.fetches.length === 2);

  const xhrText = vm.runInContext(
    "(() => { const xhr = new XMLHttpRequest(); xhr.open('POST', '/youtubei/v1/next'); return xhr.responseText; })()",
    context,
  );
  check("XMLHttpRequest /next: ads removed", isCleaned(JSON.parse(xhrText)));
  const otherXhr = vm.runInContext(
    "(() => { const xhr = new XMLHttpRequest(); xhr.open('GET', '/api/other'); return xhr.responseText; })()",
    context,
  );
  check("XMLHttpRequest of another endpoint: untouched", otherXhr.includes('"adPlacements"'));

  // One object reused for a second request must answer with the second
  // body, not the one cleaned for the first (review M1).
  const reused = vm.runInContext(
    `(() => {
      const xhr = new XMLHttpRequest();
      xhr.fakeBody = JSON.stringify({ request: 1, adPlacements: [1] });
      xhr.open("POST", "/youtubei/v1/next");
      const first = xhr.responseText;
      xhr.fakeBody = JSON.stringify({ request: 2, adPlacements: [1] });
      xhr.open("POST", "/youtubei/v1/next");
      return [first, xhr.responseText];
    })()`,
    context,
  );
  check(
    "XMLHttpRequest reused: each request gets its own cleaned body",
    JSON.parse(reused[0]).request === 1 && JSON.parse(reused[1]).request === 2 && !reused[1].includes("adPlacements"),
  );

  // responseText of a JSON request behaves as without the script (review L7).
  const jsonText = vm.runInContext(
    `(() => {
      const xhr = new XMLHttpRequest();
      Object.defineProperty(xhr, "responseType", { value: "json" });
      xhr.fakeBody = { adPlacements: [1], playabilityStatus: {} };
      xhr.open("POST", "/youtubei/v1/player");
      const response = xhr.response;
      let text = "no throw";
      try { text = xhr.responseText; } catch (error) { text = "threw"; }
      return [!("adPlacements" in response), typeof text === "object" ? "object" : text];
    })()`,
    context,
  );
  check("XMLHttpRequest json: response cleaned, responseText passed through", jsonText[0] === true && jsonText[1] === "object");

  // A resource whose string form throws reaches the original fetch untouched.
  const throwing = { toString() { throw new Error("no string"); } };
  const fetchesBefore = record.fetches.length;
  await vm.runInContext("(resource) => fetch(resource)", context)(throwing).catch(() => {});
  check("fetch: an unreadable resource still goes out as given", record.fetches.length === fetchesBefore + 1 && record.fetches.at(-1).resource === throwing);

  check("no cookies or storage read", record.cookieReads === 0 && record.storageReads === 0);
}

// On any other host, nothing changes.
for (const address of ["https://example.com/", "https://music.youtube.com/", "https://www.youtube.com.example/"]) {
  const { context, record } = makePage(address);
  const before = snapshot(context);
  vm.runInContext(source, context);
  const after = snapshot(context);
  check(
    `${address}: nothing changed`,
    JSON.stringify(before.names) === JSON.stringify(after.names) &&
      before.parse === after.parse &&
      before.fetch === after.fetch &&
      before.open === after.open &&
      record.fetches.length === 0,
  );
}

process.exit(failures === 0 ? 0 : 1);
