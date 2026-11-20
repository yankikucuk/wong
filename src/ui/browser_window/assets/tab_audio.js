// Per-tab mute and the "playing sound" indicator (project decision 35, 10c;
// ADR 0010).
//
// WebKit has no public way to mute a web view or to ask whether it is
// audible, so this script does both from inside the page. It runs in every
// frame, in wong's own content world: the page's scripts cannot see it,
// call it or detect it, and it shares only the DOM with them.
//
// - Reports to wong whenever the frame starts or stops being audible.
// - Mutes every <audio> and <video> element while the tab is muted, and
//   unmutes only the elements it muted itself, so a video the page muted
//   stays muted afterwards.
//
// Known limits (ADR 0010): sound from Web Audio, and from media elements
// that were never added to the document or live in a shadow root, is
// neither muted nor indicated.
(() => {
  "use strict";
  const channel = window.webkit?.messageHandlers?.wongTabAudio;
  if (!channel) {
    return;
  }

  // Tells this frame's reports apart from the tab's other frames.
  const frame = `${Math.random().toString(36).slice(2)}${Date.now().toString(36)}`;
  const mutedByWong = new WeakSet();
  let tabMuted = false;
  let reportedAudible = false;

  /**
   * Every media element in the document (not in shadow roots; see the
   * known limits above).
   * @returns {HTMLMediaElement[]}
   */
  const mediaElements = () => Array.from(document.querySelectorAll("audio, video"));

  /**
   * Whether `element` makes sound as the page meant it: an element wong
   * muted still counts, so the speaker stays while the tab is muted.
   * @param {HTMLMediaElement} element
   * @returns {boolean}
   */
  const isAudible = (element) =>
    !element.paused &&
    !element.ended &&
    element.volume > 0 &&
    (!element.muted || mutedByWong.has(element));

  /**
   * Brings one element in line with the tab's mute state, remembering
   * which elements wong muted so unmuting leaves the page's own alone.
   * @param {HTMLMediaElement} element
   */
  const applyMute = (element) => {
    if (tabMuted && !element.muted) {
      mutedByWong.add(element);
      element.muted = true;
    } else if (!tabMuted && mutedByWong.has(element)) {
      mutedByWong.delete(element);
      element.muted = false;
    }
  };

  /**
   * Applies the tab's mute state to every media element of the frame.
   * @param {boolean} muted
   */
  const setMuted = (muted) => {
    if (muted === tabMuted) {
      return;
    }
    tabMuted = muted;
    mediaElements().forEach(applyMute);
  };

  /**
   * Reports whether the frame is audible. Every report is answered with
   * the tab's current mute state, which is applied at once.
   * @param {boolean} audible
   */
  const send = (audible) => {
    reportedAudible = audible;
    watchWhileAudible();
    channel
      .postMessage(JSON.stringify({ frame, audible }))
      .then((muted) => setMuted(muted === true))
      .catch(() => {});
  };

  /**
   * Whether any media element of the frame is audible now.
   * @returns {boolean}
   */
  const isFrameAudible = () => mediaElements().some(isAudible);

  /** Reports the frame's sound only when it differs from the last report. */
  const reportIfChanged = () => {
    const audible = isFrameAudible();
    if (audible !== reportedAudible) {
      send(audible);
    }
  };

  // Sound can end without any of the events below reaching the document:
  // a playing element is taken out of the page, for one. While the frame
  // counts as audible it is therefore looked at again every two seconds;
  // a silent frame runs no timer.
  const RECHECK_MILLISECONDS = 2000;
  let recheckTimer = 0;
  /** Starts the recheck timer while audible and stops it once silent. */
  const watchWhileAudible = () => {
    if (reportedAudible && !recheckTimer) {
      recheckTimer = setInterval(reportIfChanged, RECHECK_MILLISECONDS);
    } else if (!reportedAudible && recheckTimer) {
      clearInterval(recheckTimer);
      recheckTimer = 0;
    }
  };

  // The document is going away (navigation, or its frame was removed):
  // a last message lets wong forget the frame, so a removed player does
  // not leave the tab's speaker on. A page kept for Back introduces
  // itself again when it returns.
  addEventListener("pagehide", () => {
    reportedAudible = false;
    watchWhileAudible();
    channel.postMessage(JSON.stringify({ frame, audible: false, gone: true })).catch(() => {});
  });
  addEventListener("pageshow", (event) => {
    if (event.persisted) {
      send(isFrameAudible());
    }
  });

  // wong asks this of frames that said they play, in case neither the
  // timer nor the last message got through.
  globalThis.wongIsAudible = isFrameAudible;

  // Media events do not bubble, but they pass the document while
  // capturing.
  for (const type of ["play", "playing", "volumechange"]) {
    document.addEventListener(
      type,
      (event) => {
        if (event.target instanceof HTMLMediaElement) {
          applyMute(event.target);
        }
        reportIfChanged();
      },
      true,
    );
  }
  for (const type of ["pause", "ended", "emptied"]) {
    document.addEventListener(type, reportIfChanged, true);
  }

  // wong calls this in every reporting frame when the tab is muted or
  // unmuted.
  globalThis.wongSetTabMuted = setMuted;

  // The media card in the sidebar (decision 39): pause what plays, and
  // later resume only what wong paused, so media the page or the user
  // paused stays paused.
  const pausedByWong = new WeakSet();
  /** Pauses every playing media element and remembers which. */
  globalThis.wongPauseMedia = () => {
    for (const element of mediaElements()) {
      if (!element.paused) {
        pausedByWong.add(element);
        element.pause();
      }
    }
  };
  /** Plays again only the elements `wongPauseMedia` paused. */
  globalThis.wongResumeMedia = () => {
    for (const element of mediaElements()) {
      if (pausedByWong.has(element)) {
        pausedByWong.delete(element);
        element.play().catch(() => {});
      }
    }
  };

  // Introduces the frame and learns whether the tab is already muted (a
  // restored session, or a tab muted before it navigated).
  send(false);
})();
