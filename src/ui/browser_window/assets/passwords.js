// wong's password script (project decision 80, ADR 0048 "Detecting
// logins"). It runs in every frame, in wong's own content world
// "wong-passwords": the page shares the DOM with it but cannot see its
// variables, call its functions or post to its message channel.
//
// It never says which site it runs on: wong reads that from WebKit's
// frame info. It reports
//   {kind: "capture", username, password, action}  after a login submit,
//   {kind: "focus", field, rect}                   when a login field gets
//                                                   focus or a click,
// and offers wongPasswordsFill(...) for wong to call in this world and
// this frame only. It fills nothing by itself.
//
// The capture switch (CAPTURE_ENABLED) is written in by wong before
// injection: false in private windows, which never report captures
// (decision 80, 6A).
(() => {
  "use strict";
  const channel = window.webkit && window.webkit.messageHandlers &&
    window.webkit.messageHandlers.wongPasswords;
  if (!channel) {
    return;
  }
  const CAPTURE_ENABLED = __WONG_CAPTURE__;
  // How long after a click on a login button a sign of success (the
  // address changing, the password field emptied, hidden or removed) still
  // counts as that login going through.
  const CONFIRM_WINDOW_MS = 10000;
  const WATCH_INTERVAL_MS = 250;
  // The same login reported twice in this time (a submit event after the
  // click that caused it) is sent once.
  const REPEAT_WINDOW_MS = 3000;
  const USERNAME_HINTS = /user|login|email|e-mail|account|identifier|kullanici/i;
  const TEXT_TYPES = new Set(["text", "email", "tel", ""]);
  const valueSetter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;

  // The login field that had focus last; ⌘\ and the field menu fill its
  // form.
  let lastFocused = null;
  let pending = null;
  let watchTimer = 0;
  let lastSent = { key: "", at: 0 };
  // Set while wong fills: the focus that moves into the filled field is
  // the fill's own and must not ask for the menu again.
  let filling = false;

  function isInput(element) {
    return element instanceof HTMLInputElement;
  }

  function isPasswordField(element) {
    return isInput(element) && element.type === "password" &&
      (element.autocomplete || "").toLowerCase() !== "one-time-code";
  }

  function isTextField(element) {
    return isInput(element) && TEXT_TYPES.has(element.type);
  }

  function autocompleteOf(element) {
    return (element.getAttribute("autocomplete") || "").toLowerCase().split(/\s+/);
  }

  function looksLikeUsername(element) {
    if (!isTextField(element)) {
      return false;
    }
    const hints = autocompleteOf(element);
    if (hints.includes("username") || hints.includes("email")) {
      return true;
    }
    const words = `${element.name} ${element.id}`;
    return USERNAME_HINTS.test(words) || element.type === "email";
  }

  // Whether a person can see and type into `element`. Hidden-field traps
  // (display none, invisible, zero size, off screen, transparent, covered,
  // aria-hidden) are not visible and are never filled.
  //
  // The rules (security review M3): at least 4 by 4 points and not
  // squashed by a transform; no ancestor hidden, inert, aria-hidden,
  // display none, visibility hidden, clipped (clip-path, clip) or filtered
  // to nothing (opacity() or blur()); the opacity of the field and all its
  // ancestors multiplied together at least 0.1; text and background not
  // both transparent.
  const MINIMUM_SIZE = 4;
  const MINIMUM_OPACITY = 0.1;
  const MAXIMUM_BLUR_PX = 2;

  function isVisible(element) {
    if (!element.isConnected || element.disabled || element.type === "hidden") {
      return false;
    }
    const rect = element.getBoundingClientRect();
    if (rect.width < MINIMUM_SIZE || rect.height < MINIMUM_SIZE) {
      return false;
    }
    // A transform that scales the field to almost nothing.
    if (element.offsetWidth > 0 && rect.width < element.offsetWidth * MINIMUM_OPACITY) {
      return false;
    }
    let opacity = 1;
    for (let node = element; node && node.nodeType === Node.ELEMENT_NODE; node = node.parentElement) {
      if (node.hidden || node.inert || node.getAttribute("aria-hidden") === "true") {
        return false;
      }
      const style = getComputedStyle(node);
      if (style.display === "none" || style.visibility === "hidden" ||
          style.visibility === "collapse") {
        return false;
      }
      if (style.clipPath && style.clipPath !== "none") {
        return false;
      }
      if (style.clip && style.clip !== "auto") {
        return false;
      }
      if (filterHides(style.filter)) {
        return false;
      }
      opacity *= parseFloat(style.opacity);
      if (!(opacity >= MINIMUM_OPACITY)) {
        return false;
      }
    }
    const own = getComputedStyle(element);
    return !(isTransparent(own.color) && isTransparent(own.backgroundColor));
  }

  // Whether a CSS filter makes what it applies to invisible: opacity()
  // below the minimum or a blur too strong to read.
  function filterHides(filter) {
    if (!filter || filter === "none") {
      return false;
    }
    const opacity = /opacity\(\s*([\d.]+)(%?)\s*\)/.exec(filter);
    if (opacity) {
      const value = parseFloat(opacity[1]) / (opacity[2] === "%" ? 100 : 1);
      if (value < MINIMUM_OPACITY) {
        return true;
      }
    }
    const blur = /blur\(\s*([\d.]+)px\s*\)/.exec(filter);
    return Boolean(blur && parseFloat(blur[1]) > MAXIMUM_BLUR_PX);
  }

  function isTransparent(colour) {
    if (!colour || colour === "transparent") {
      return true;
    }
    // A computed colour with three numbers has no alpha; one with four
    // (comma or slash separated) has it last.
    const inner = /^rgba?\(([^)]*)\)$/.exec(colour.trim());
    if (!inner) {
      return false;
    }
    const parts = inner[1].split(/[\s,/]+/).filter((part) => part !== "");
    if (parts.length !== 4) {
      return false;
    }
    const alpha = parts[3];
    const value = alpha.endsWith("%") ? parseFloat(alpha) / 100 : parseFloat(alpha);
    return value === 0;
  }

  // Whether a field can be filled: visible, its middle inside the viewport
  // on every side, and the topmost element at its middle is the field
  // itself or something inside it, never an element over it and never an
  // ancestor (a field under an overlay, or with pointer-events off inside
  // a box, is a trap). Filling is something the user asks for while
  // looking at the field, so a field out of view is not filled.
  function isFillable(element) {
    if (!isVisible(element)) {
      return false;
    }
    const rect = element.getBoundingClientRect();
    const x = rect.left + rect.width / 2;
    const y = rect.top + rect.height / 2;
    if (x < 0 || y < 0 || x > window.innerWidth || y > window.innerHeight) {
      return false;
    }
    const hit = document.elementFromPoint(x, y);
    return Boolean(hit) && (hit === element || element.contains(hit));
  }

  // The inputs a login form is made of: its <form>, or for fields outside
  // any form, the inputs of the document that are outside forms too.
  function scopeInputs(field) {
    if (field.form) {
      return Array.from(field.form.elements).filter(isInput);
    }
    return Array.from(document.querySelectorAll("input")).filter((input) => !input.form);
  }

  // The username field that belongs with `passwordField`: one with an
  // `autocomplete` username or email hint, in the same form and before the
  // password field; otherwise the nearest text field before it. With
  // `forFill` only fillable fields count and nothing else is guessed; for
  // saving, a hidden hinted field still tells the name (multi-step logins
  // keep it there) and a field named like a user name is a last resort.
  function usernameFor(passwordField, forFill) {
    const inputs = scopeInputs(passwordField);
    const position = inputs.indexOf(passwordField);
    const before = position < 0 ? [] : inputs.slice(0, position);
    const usable = (input) => (forFill ? isFillable(input) : true);
    const hinted = before.find((input) => {
      const hints = autocompleteOf(input);
      return (hints.includes("username") || hints.includes("email")) && usable(input) &&
        (isTextField(input) || (!forFill && input.type === "hidden"));
    });
    if (hinted) {
      return hinted;
    }
    for (let index = before.length - 1; index >= 0; index -= 1) {
      const input = before[index];
      if (isTextField(input) && (forFill ? isFillable(input) : isVisible(input))) {
        return input;
      }
    }
    if (forFill) {
      return null;
    }
    return inputs.find((input) => looksLikeUsername(input)) || null;
  }

  function visiblePasswordFields(inputs) {
    return inputs.filter((input) => isPasswordField(input) && isVisible(input));
  }

  function fillablePasswordFields(inputs) {
    return inputs.filter((input) => isPasswordField(input) && isFillable(input));
  }

  // The password field a submit of `form` (or of the page, without one)
  // carries: the first visible one with a value.
  function filledPasswordField(form) {
    const inputs = form ? Array.from(form.elements).filter(isInput)
      : Array.from(document.querySelectorAll("input"));
    return visiblePasswordFields(inputs).find((input) => input.value !== "") || null;
  }

  function snapshot(passwordField, form) {
    const username = usernameFor(passwordField, false);
    return {
      username: username ? username.value : "",
      password: passwordField.value,
      action: form && form.getAttribute("action") ? form.action : "",
      field: passwordField,
      href: location.href,
      at: Date.now(),
    };
  }

  function send(capture) {
    stopWatching();
    pending = null;
    if (!CAPTURE_ENABLED || !capture || capture.password === "") {
      return;
    }
    const key = `${capture.username}\u0000${capture.password}`;
    const now = Date.now();
    if (key === lastSent.key && now - lastSent.at < REPEAT_WINDOW_MS) {
      return;
    }
    lastSent = { key, at: now };
    channel.postMessage(JSON.stringify({
      kind: "capture",
      username: capture.username,
      password: capture.password,
      action: capture.action,
    }));
  }

  // A form's submit event: the plainest sign of a login.
  function onSubmit(event) {
    const form = event.target instanceof HTMLFormElement ? event.target : null;
    const passwordField = filledPasswordField(form);
    if (passwordField) {
      send(snapshot(passwordField, form));
    }
  }

  // A click on something that may log in by script: remembered, and sent
  // once the page shows the login went through.
  function onActivate(event) {
    const target = event.target instanceof Element
      ? event.target.closest("button, input[type=submit], input[type=button], input[type=image], [role=button], a")
      : null;
    if (target) {
      arm(target.form || target.closest("form"));
    }
  }

  function onKeyDown(event) {
    if (event.key === "Enter" && isInput(event.target) &&
        (isPasswordField(event.target) || isTextField(event.target))) {
      arm(event.target.form);
    }
  }

  function arm(form) {
    if (!CAPTURE_ENABLED) {
      return;
    }
    const passwordField = filledPasswordField(form);
    if (!passwordField) {
      return;
    }
    pending = snapshot(passwordField, form);
    stopWatching();
    watchTimer = setInterval(watch, WATCH_INTERVAL_MS);
  }

  function watch() {
    if (!pending) {
      stopWatching();
      return;
    }
    if (Date.now() - pending.at > CONFIRM_WINDOW_MS) {
      pending = null;
      stopWatching();
      return;
    }
    const field = pending.field;
    const gone = !field.isConnected || field.value === "" || !isVisible(field);
    if (gone || location.href !== pending.href) {
      send(pending);
    }
  }

  function stopWatching() {
    if (watchTimer) {
      clearInterval(watchTimer);
      watchTimer = 0;
    }
  }

  function onPageHide() {
    if (pending && Date.now() - pending.at <= CONFIRM_WINDOW_MS) {
      send(pending);
    }
  }

  function isLoginField(element) {
    return isPasswordField(element) || looksLikeUsername(element) ||
      (isTextField(element) && element.form && visiblePasswordFields(scopeInputs(element)).length > 0);
  }

  // Where `element` is in the top page's viewport, through same-origin
  // frames; null when a frame above cannot be seen through.
  function topRect(element) {
    const rect = element.getBoundingClientRect();
    let x = rect.left;
    let y = rect.top;
    try {
      for (let view = window; view !== view.top; view = view.parent) {
        const frame = view.frameElement;
        if (!frame) {
          return null;
        }
        const frameRect = frame.getBoundingClientRect();
        x += frameRect.left + frame.clientLeft;
        y += frameRect.top + frame.clientTop;
      }
    } catch (_) {
      return null;
    }
    return { x, y, width: rect.width, height: rect.height };
  }

  // Tells wong which login field has the focus (where ⌘\ fills). With
  // `openMenu` it also asks for the field menu; that is only ever done for
  // the user's own click or arrow key on the field (security review M1).
  function reportFocus(element, openMenu) {
    if (filling) {
      return;
    }
    if (!isLoginField(element) || !isVisible(element)) {
      return;
    }
    lastFocused = element;
    channel.postMessage(JSON.stringify({
      kind: "focus",
      field: isPasswordField(element) ? "password" : "username",
      open_menu: openMenu,
      rect: topRect(element),
    }));
  }

  // The user's last real press on a login field: a trusted pointerdown
  // (never one a page script dispatched), and when.
  const GESTURE_WINDOW_MS = 1000;
  let gesture = { field: null, at: 0 };

  function userIsActing() {
    // Absent in old engines: then the trusted event alone decides.
    return !navigator.userActivation || navigator.userActivation.isActive;
  }

  function onPointerDown(event) {
    gesture = event.isTrusted && isInput(event.target)
      ? { field: event.target, at: Date.now() } : { field: null, at: 0 };
  }

  // The click that follows the user's own pointerdown on the same field
  // opens the menu. A focus that a page moves by script never does.
  function onClickField(event) {
    const field = event.target;
    const fresh = gesture.field === field && Date.now() - gesture.at <= GESTURE_WINDOW_MS;
    if (event.isTrusted && fresh && userIsActing()) {
      reportFocus(field, true);
    }
    gesture = { field: null, at: 0 };
  }

  // ↓ (or ⌥↓) in a login field opens the menu from the keyboard.
  function onArrowDown(event) {
    const plain = !event.metaKey && !event.ctrlKey && !event.shiftKey;
    if (event.isTrusted && event.key === "ArrowDown" && plain && isInput(event.target) &&
        userIsActing()) {
      reportFocus(event.target, true);
    }
  }

  document.addEventListener("submit", onSubmit, true);
  document.addEventListener("click", onActivate, true);
  document.addEventListener("keydown", onKeyDown, true);
  document.addEventListener("keydown", onArrowDown, true);
  // A focus only records the field for ⌘\; it opens nothing.
  document.addEventListener("focusin", (event) => reportFocus(event.target, false), true);
  document.addEventListener("pointerdown", onPointerDown, true);
  document.addEventListener("click", onClickField, true);
  window.addEventListener("pagehide", onPageHide, true);

  // The form to fill: the one of the login field focused last, or the
  // first visible password field's.
  function fillTarget() {
    if (lastFocused && lastFocused.isConnected && isFillable(lastFocused)) {
      const inputs = scopeInputs(lastFocused);
      const password = isPasswordField(lastFocused) ? lastFocused
        : fillablePasswordFields(inputs)[0] || null;
      const username = isPasswordField(lastFocused)
        ? usernameFor(lastFocused, true) : lastFocused;
      return { username, password };
    }
    const password = fillablePasswordFields(Array.from(document.querySelectorAll("input")))[0];
    if (!password) {
      return { username: null, password: null };
    }
    return { username: usernameFor(password, true), password };
  }

  function setValue(field, value) {
    valueSetter.call(field, value);
    field.dispatchEvent(new Event("input", { bubbles: true }));
    field.dispatchEvent(new Event("change", { bubbles: true }));
  }

  // Called by wong (callAsyncJavaScript in this world and this frame only)
  // with the login the user chose. Fills nothing unless this frame, and
  // the top frame for a subframe, still have the origins wong checked.
  window.wongPasswordsFill = (expectedOrigin, expectedTop, username, password) => {
    // Both the address's origin and the document's own: a sandboxed or
    // otherwise opaque document has the address of the site but the
    // origin "null", and is not the site (security review L5).
    if (location.origin !== expectedOrigin || self.origin !== expectedOrigin) {
      return "origin changed";
    }
    if (window !== window.top) {
      try {
        if (window.top.location.origin !== expectedTop) {
          return "top origin changed";
        }
      } catch (_) {
        return "top origin unknown";
      }
    }
    const target = fillTarget();
    if (!target.password && !target.username) {
      return "no field";
    }
    if (target.username && username !== "" && isFillable(target.username)) {
      setValue(target.username, username);
    }
    if (target.password && isFillable(target.password)) {
      setValue(target.password, password);
      filling = true;
      try {
        target.password.focus();
      } finally {
        filling = false;
      }
    }
    return "filled";
  };
})();
