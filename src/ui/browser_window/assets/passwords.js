// wong's password script (project decision 80, ADR 0048 "Detecting
// logins"). It runs in every frame, in wong's own content world
// "wong-passwords": the page shares the DOM with it but cannot see its
// variables, call its functions or post to its message channel.
//
// It never says which site it runs on: wong reads that from WebKit's
// frame info. It reports
//   {kind: "capture", username, password, action}  after a login submit,
//   {kind: "focus", field, rect, open_menu,        when a login or one-time-
//    new_password, rules, passkey}                 code field gets focus or a
//                                                   click (field "code" for a
//                                                   code field, ADR 0049),
//   {kind: "login_form", action}                   once, in the main frame,
//                                                   when a page has a login
//                                                   form (for auto-fill),
// and offers wongPasswordsFill(...), wongPasswordsFillGenerated(...),
// wongPasswordsAutoFill(...) and wongPasswordsFillCode(...) for wong to
// call in this world and this frame only. It fills nothing by itself.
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
  // A form's own properties, taken from the prototype at injection: a page
  // can clobber them on the element itself (an <input name="action">
  // makes the action property that input, one named "getAttribute" hides the
  // method), so the script never reads them through the form.
  const formActionGetter = Object.getOwnPropertyDescriptor(HTMLFormElement.prototype, "action").get;
  const formElementsGetter = Object.getOwnPropertyDescriptor(HTMLFormElement.prototype, "elements").get;
  const getAttributeOf = Element.prototype.getAttribute;
  const querySelectorAllOf = Element.prototype.querySelectorAll;
  const addListenerTo = EventTarget.prototype.addEventListener;
  // The same for what the visibility walk reads on every ancestor, forms
  // included: an <input name="hidden">, "inert" or "parentElement" would
  // otherwise stand in for the real property and could make a hidden
  // ancestor look shown or move the walk off its path.
  const parentElementGetter = prototypeGetter(Node.prototype, "parentElement");
  const hiddenGetter = prototypeGetter(HTMLElement.prototype, "hidden");
  const inertGetter = prototypeGetter(HTMLElement.prototype, "inert");

  /**
   * The getter of `prototype`'s own property `name`, or null when this
   * WebKit does not define it (the caller then falls back to the
   * attribute, so a missing getter never makes an element look shown).
   */
  function prototypeGetter(prototype, name) {
    const descriptor = Object.getOwnPropertyDescriptor(prototype, name);
    return descriptor && descriptor.get ? descriptor.get : null;
  }

  /** The attribute `name` of `form`, read through the prototype's getAttribute. */
  function formAttribute(form, name) {
    return getAttributeOf.call(form, name);
  }

  /** The controls of `form` as an array, read through the prototype's getter. */
  function formElements(form) {
    return Array.from(formElementsGetter.call(form));
  }

  /** Where `form` posts: its resolved action when it states one, else "". */
  function formAction(form) {
    return form && formAttribute(form, "action") ? formActionGetter.call(form) : "";
  }

  // The login field that had focus last; ⌘\ and the field menu fill its
  // form.
  let lastFocused = null;
  let pending = null;
  let watchTimer = 0;
  let lastSent = { key: "", at: 0 };
  // Set while wong fills: the focus that moves into the filled field is
  // the fill's own and must not ask for the menu again.
  let filling = false;

  /** Whether `element` is an <input>. */
  function isInput(element) {
    return element instanceof HTMLInputElement;
  }

  /** Whether `element` is a password field; one marked one-time-code is a code field instead. */
  function isPasswordField(element) {
    return isInput(element) && element.type === "password" &&
      (element.autocomplete || "").toLowerCase() !== "one-time-code";
  }

  /** Whether `element` is an input a user name can be typed into. */
  function isTextField(element) {
    return isInput(element) && TEXT_TYPES.has(element.type);
  }

  // Words a sign-up form says about itself (ADR 0048, "Phase 2: the
  // generator"), in English and Turkish.
  const SIGN_UP_HINTS = /sign.?up|register|registration|create.?account|new.?account|join|kay[ıi]t|kaydol|[üu]ye ol|hesap olu[şs]tur/i;

  /** Whether `form` says it signs up (its id, name, action or button words). */
  function looksLikeSignUp(form) {
    if (!form) {
      return false;
    }
    const buttons = Array.from(querySelectorAllOf.call(form, "button, input[type=submit]"))
      .map((button) => button.textContent || button.value || "");
    const words = [formAttribute(form, "id") || "", formAttribute(form, "name") || "",
      formAttribute(form, "action") || "", ...buttons].join(" ");
    return SIGN_UP_HINTS.test(words);
  }

  /**
   * The password fields of `field`'s form that take a new password: those
   * marked new-password; else all but those marked current-password; else
   * both of a pair (password and confirmation), or all but the first of
   * three (current, new, confirmation); a single one only in a form that
   * says it signs up.
   */
  function newPasswordFields(field) {
    const passwords = scopeInputs(field).filter((input) => isPasswordField(input) && isVisible(input));
    const marked = (input, hint) => autocompleteOf(input).includes(hint);
    if (passwords.some((input) => marked(input, "new-password"))) {
      return passwords.filter((input) => marked(input, "new-password"));
    }
    if (passwords.some((input) => marked(input, "current-password"))) {
      return passwords.filter((input) => !marked(input, "current-password"));
    }
    if (passwords.length === 2) {
      return passwords;
    }
    if (passwords.length >= 3) {
      return passwords.slice(1);
    }
    return passwords.length === 1 && looksLikeSignUp(field.form) ? passwords : [];
  }

  /** Whether `element` is a password field that takes a new password. */
  function isNewPasswordField(element) {
    return isPasswordField(element) && newPasswordFields(element).includes(element);
  }

  /** What a new-password field says about the password it takes. */
  function fieldRules(field) {
    return {
      maxlength: field.maxLength > 0 ? field.maxLength : null,
      minlength: field.minLength > 0 ? field.minLength : null,
      pattern: field.getAttribute("pattern") || null,
      passwordrules: field.getAttribute("passwordrules") || null,
    };
  }

  /** The words of `element`'s autocomplete attribute, in lower case. */
  function autocompleteOf(element) {
    return (element.getAttribute("autocomplete") || "").toLowerCase().split(/\s+/);
  }

  // One-time-code fields (decision 82, 5C; ADR 0049, "Code fields"). A
  // field is a code field when:
  //  1. its autocomplete says one-time-code (text, tel, number, or a
  //     password-type field so marked); or
  //  2. by a bounded guess: a text, tel or number field with no other
  //     autocomplete purpose, a maxlength unset or from 5 to 10 (one
  //     whole code, not one of six one-digit boxes), whose name or id
  //     names a code (otp, totp, mfa, 2fa, one-time code, verification
  //     code, authentication code, security code, two-factor, dogrulama),
  //     and with no visible password field in its form (that is a login
  //     form, whose text field is a user name).
  // Nothing else is guessed: split boxes, fields named only "code" or
  // "token", and fields the page labels some other way get no code menu.
  const CODE_TYPES = new Set(["text", "tel", "number", ""]);
  const CODE_LENGTH_MIN = 5;
  const CODE_LENGTH_MAX = 10;
  const CODE_HINTS = /(^|_)(otp|totp|mfa|2fa|one_?time_?(code|password|pin)|verification_?code|auth(entication)?_?code|security_?code|two_?factor|dogrulama(_?kodu)?)(_|$)/;

  /**
   * `name id` in lower case with words joined by "_": "loginOTP" and
   * "login-otp" both read "login_otp".
   */
  function codeWords(element) {
    return `${element.name} ${element.id}`
      .replace(/([a-z])([A-Z])/g, "$1_$2")
      .toLowerCase()
      .split(/[^a-z0-9]+/)
      .filter((word) => word !== "")
      .join("_");
  }

  /** Whether `element` is a one-time-code field, by the rules above. */
  function isCodeField(element) {
    if (!isInput(element)) {
      return false;
    }
    const hints = autocompleteOf(element);
    if (hints.includes("one-time-code")) {
      return CODE_TYPES.has(element.type) || element.type === "password";
    }
    if (!CODE_TYPES.has(element.type)) {
      return false;
    }
    if (hints.some((hint) => hint !== "" && hint !== "on" && hint !== "off")) {
      return false;
    }
    const length = element.maxLength;
    if (length > 0 && (length < CODE_LENGTH_MIN || length > CODE_LENGTH_MAX)) {
      return false;
    }
    if (!CODE_HINTS.test(codeWords(element))) {
      return false;
    }
    return visiblePasswordFields(scopeInputs(element)).length === 0;
  }

  /**
   * A field that asks the browser for a passkey (`autocomplete` with
   * "webauthn", the conditional-mediation hint). wong cannot answer
   * WebAuthn without Apple's entitlement (decision 82, 1C); the menu says
   * so. Read from the DOM only: navigator.credentials is never touched.
   */
  function asksForPasskey(element) {
    return isInput(element) && autocompleteOf(element).includes("webauthn");
  }

  /** Whether `element` is a text field that looks like it takes a user name. */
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
  /**
   * The smallest share of its layout width a field may keep after CSS
   * transforms: below it, a scale squashes the field to a sliver nobody
   * can read or click (a trap), even though its layout box is full size.
   */
  const MINIMUM_SCALE = 0.1;
  const MAXIMUM_BLUR_PX = 2;

  /**
   * Whether the element `node` hides itself and what it holds: the
   * hidden or inert property, or aria-hidden="true". Every read goes
   * through the prototype, so a form's named controls cannot answer for
   * it. Elements outside HTML (SVG) have neither property, as before.
   */
  function hidesItsContent(node) {
    if (getAttributeOf.call(node, "aria-hidden") === "true") {
      return true;
    }
    if (!(node instanceof HTMLElement)) {
      return false;
    }
    const hidden = hiddenGetter ? hiddenGetter.call(node) : getAttributeOf.call(node, "hidden") !== null;
    const inert = inertGetter ? inertGetter.call(node) : getAttributeOf.call(node, "inert") !== null;
    return Boolean(hidden || inert);
  }

  /** Whether `element` is visible by the rules above. */
  function isVisible(element) {
    if (!element.isConnected || element.disabled || element.type === "hidden") {
      return false;
    }
    const rect = element.getBoundingClientRect();
    if (rect.width < MINIMUM_SIZE || rect.height < MINIMUM_SIZE) {
      return false;
    }
    // A transform that scales the field to almost nothing.
    if (element.offsetWidth > 0 && rect.width < element.offsetWidth * MINIMUM_SCALE) {
      return false;
    }
    let opacity = 1;
    for (let node = element; node instanceof Element; node = parentElementGetter.call(node)) {
      if (hidesItsContent(node)) {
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

  /**
   * Whether a CSS filter makes what it applies to invisible: opacity()
   * below the minimum or a blur too strong to read.
   */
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

  /** Whether a computed CSS colour is fully transparent. */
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

  /**
   * Whether a field can be filled: visible, its middle inside the viewport
   * on every side, and the topmost element at its middle is the field
   * itself or something inside it, never an element over it and never an
   * ancestor (a field under an overlay, or with pointer-events off inside
   * a box, is a trap). Filling is something the user asks for while
   * looking at the field, so a field out of view is not filled.
   */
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

  /**
   * The inputs a login form is made of: its <form>, or for fields outside
   * any form, the inputs of the document that are outside forms too.
   */
  function scopeInputs(field) {
    if (field.form) {
      return formElements(field.form).filter(isInput);
    }
    return Array.from(document.querySelectorAll("input")).filter((input) => !input.form);
  }

  /**
   * The username field that belongs with `passwordField`: one with an
   * `autocomplete` username or email hint, in the same form and before the
   * password field; otherwise the nearest text field before it. With
   * `forFill` only fillable fields count and nothing else is guessed; for
   * saving, a hidden hinted field still tells the name (multi-step logins
   * keep it there) and a field named like a user name is a last resort.
   */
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

  /** The visible password fields among `inputs`. */
  function visiblePasswordFields(inputs) {
    return inputs.filter((input) => isPasswordField(input) && isVisible(input));
  }

  /** The password fields among `inputs` that can be filled (`isFillable`). */
  function fillablePasswordFields(inputs) {
    return inputs.filter((input) => isPasswordField(input) && isFillable(input));
  }

  /**
   * The password field a submit of `form` (or of the page, without one)
   * carries: the first visible new-password field with a value (a sign-up
   * or change form), else the first visible one with a value.
   */
  function filledPasswordField(form) {
    const inputs = form ? formElements(form).filter(isInput)
      : Array.from(document.querySelectorAll("input"));
    const filled = visiblePasswordFields(inputs).filter((input) => input.value !== "");
    if (filled.length === 0) {
      return null;
    }
    const fresh = newPasswordFields(filled[0]).filter((input) => input.value !== "");
    return fresh[0] || filled[0];
  }

  /** What a login submit through `passwordField` would send, with where and when it was taken. */
  function snapshot(passwordField, form) {
    const username = usernameFor(passwordField, false);
    return {
      username: username ? username.value : "",
      password: passwordField.value,
      action: formAction(form),
      field: passwordField,
      href: location.href,
      at: Date.now(),
    };
  }

  /**
   * Reports `capture` to wong, once per login within REPEAT_WINDOW_MS; nothing in a private window or without a password.
   */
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

  /** A form's submit event: the plainest sign of a login. */
  function onSubmit(event) {
    const form = event.target instanceof HTMLFormElement ? event.target : null;
    const passwordField = filledPasswordField(form);
    if (passwordField) {
      send(snapshot(passwordField, form));
    }
  }

  /**
   * A click on something that may log in by script: remembered, and sent
   * once the page shows the login went through.
   */
  function onActivate(event) {
    const target = event.target instanceof Element
      ? event.target.closest("button, input[type=submit], input[type=button], input[type=image], [role=button], a")
      : null;
    if (target) {
      arm(target.form || target.closest("form"));
    }
  }

  /** Return in a login field may submit by script: watched like a click. */
  function onKeyDown(event) {
    if (event.key === "Enter" && isInput(event.target) &&
        (isPasswordField(event.target) || isTextField(event.target))) {
      arm(event.target.form);
    }
  }

  /** Remembers the login `form` holds now and watches for a sign that it went through. */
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

  /** One look for a sign of success; gives up after CONFIRM_WINDOW_MS. */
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

  /** Stops the watch timer, if one runs. */
  function stopWatching() {
    if (watchTimer) {
      clearInterval(watchTimer);
      watchTimer = 0;
    }
  }

  /** Leaving the page right after a login click counts as success. */
  function onPageHide() {
    if (pending && Date.now() - pending.at <= CONFIRM_WINDOW_MS) {
      send(pending);
    }
  }

  /**
   * Whether `element` is a password field, a user name field, or a text field in a form with a visible password field.
   */
  function isLoginField(element) {
    return isPasswordField(element) || looksLikeUsername(element) ||
      (isTextField(element) && element.form && visiblePasswordFields(scopeInputs(element)).length > 0);
  }

  /**
   * Where `element` is in the top page's viewport, through same-origin
   * frames; null when a frame above cannot be seen through.
   */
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

  /**
   * Tells wong which login field has the focus (where ⌘\ fills). With
   * `openMenu` it also asks for the field menu; that is only ever done for
   * the user's own click or arrow key on the field (security review M1).
   */
  function reportFocus(element, openMenu) {
    if (filling) {
      return;
    }
    const code = isCodeField(element);
    if (!(code || isLoginField(element)) || !isVisible(element)) {
      return;
    }
    lastFocused = element;
    const report = {
      kind: "focus",
      field: code ? "code" : (isPasswordField(element) ? "password" : "username"),
      open_menu: openMenu,
      rect: topRect(element),
    };
    if (!code && isNewPasswordField(element)) {
      report.new_password = true;
      report.rules = fieldRules(element);
    }
    if (asksForPasskey(element)) {
      report.passkey = true;
    }
    channel.postMessage(JSON.stringify(report));
  }

  // The user's last real press on a login field: a trusted pointerdown
  // (never one a page script dispatched), and when.
  const GESTURE_WINDOW_MS = 1000;
  let gesture = { field: null, at: 0 };

  /** Whether the page has the user's transient activation now. */
  function userIsActing() {
    // Absent in old engines: then the trusted event alone decides.
    return !navigator.userActivation || navigator.userActivation.isActive;
  }

  /** Remembers a trusted press on an input, for `onClickField`. */
  function onPointerDown(event) {
    gesture = event.isTrusted && isInput(event.target)
      ? { field: event.target, at: Date.now() } : { field: null, at: 0 };
  }

  /**
   * The click that follows the user's own pointerdown on the same field
   * opens the menu. A focus that a page moves by script never does.
   */
  function onClickField(event) {
    const field = event.target;
    const fresh = gesture.field === field && Date.now() - gesture.at <= GESTURE_WINDOW_MS;
    if (event.isTrusted && fresh && userIsActing()) {
      reportFocus(field, true);
    }
    gesture = { field: null, at: 0 };
  }

  /** ↓ (or ⌥↓) in a login field opens the menu from the keyboard. */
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

  /**
   * The form to fill: the one of the login field focused last, or the
   * first visible password field's. A code field focused last is never
   * taken for a user name field.
   */
  function fillTarget() {
    if (lastFocused && lastFocused.isConnected && !isCodeField(lastFocused) &&
        isFillable(lastFocused)) {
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

  /** Sets `field`'s value through the prototype's setter and tells the page, as typing would. */
  function setValue(field, value) {
    valueSetter.call(field, value);
    field.dispatchEvent(new Event("input", { bubbles: true }));
    field.dispatchEvent(new Event("change", { bubbles: true }));
  }

  /**
   * The live check every fill makes: this document, and the top frame for
   * a subframe, still have the origins wong checked. Both the address's
   * origin and the document's own: a sandboxed or otherwise opaque
   * document has the address of the site but the origin "null", and is
   * not the site (security review L5).
   */
  function originsHold(expectedOrigin, expectedTop) {
    if (location.origin !== expectedOrigin || self.origin !== expectedOrigin) {
      return false;
    }
    if (window === window.top) {
      return true;
    }
    try {
      return window.top.location.origin === expectedTop;
    } catch (_) {
      return false;
    }
  }

  /**
   * Called by wong (callAsyncJavaScript in this world and this frame only)
   * with the login the user chose. Fills nothing unless the origins hold.
   * Answers "filled" only when a field was set: wong copies the login's
   * code and notes its use on that answer alone.
   */
  window.wongPasswordsFill = (expectedOrigin, expectedTop, username, password) => {
    if (!originsHold(expectedOrigin, expectedTop)) {
      return "origin changed";
    }
    const target = fillTarget();
    let filled = false;
    if (target.username && username !== "" && isFillable(target.username)) {
      setValue(target.username, username);
      filled = true;
    }
    if (target.password && isFillable(target.password)) {
      setValue(target.password, password);
      filled = true;
      filling = true;
      try {
        target.password.focus();
      } finally {
        filling = false;
      }
    }
    return filled ? "filled" : "no field";
  };

  /**
   * Whether `value` fits the field's own pattern and maxlength. A pattern
   * the engine cannot compile is ignored, as the browser ignores it.
   */
  function fitsField(field, value) {
    if (field.maxLength > 0 && value.length > field.maxLength) {
      return false;
    }
    const pattern = field.getAttribute("pattern");
    if (!pattern) {
      return true;
    }
    for (const flags of ["v", "u"]) {
      try {
        return new RegExp(`^(?:${pattern})$`, flags).test(value);
      } catch (_) {
        // Try the older flag, then give up on the pattern.
      }
    }
    return true;
  }

  /**
   * Called by wong with a password it generated for the new-password field
   * the user clicked: fills that field and the form's other new-password
   * fields (the confirmation), visible ones only. Nothing is filled when a
   * field's own pattern or length refuses the password.
   */
  window.wongPasswordsFillGenerated = (expectedOrigin, expectedTop, password) => {
    if (!originsHold(expectedOrigin, expectedTop)) {
      return "origin changed";
    }
    if (!lastFocused || !lastFocused.isConnected || !isNewPasswordField(lastFocused)) {
      return "no field";
    }
    const targets = newPasswordFields(lastFocused).filter(isFillable);
    if (targets.length === 0) {
      return "no field";
    }
    if (!targets.every((field) => fitsField(field, password))) {
      return "pattern";
    }
    for (const field of targets) {
      setValue(field, password);
    }
    return "filled";
  };

  /**
   * Called by wong with the verification code the user chose for the code
   * field focused last (ADR 0049). The same live origin check as every
   * fill; the field must still be a visible, fillable code field, and the
   * code must fit its maxlength.
   */
  window.wongPasswordsFillCode = (expectedOrigin, expectedTop, code) => {
    if (!originsHold(expectedOrigin, expectedTop)) {
      return "origin changed";
    }
    const field = lastFocused;
    if (!field || !field.isConnected || !isCodeField(field) || !isFillable(field)) {
      return "no field";
    }
    if (field.maxLength > 0 && code.length > field.maxLength) {
      return "too long";
    }
    setValue(field, code);
    return "filled";
  };

  // Auto-fill (decision 80, 3A, opt-in per login; ADR 0048 "Phase 2:
  // auto-fill"). Only the main frame reports a login form, once, after
  // the page has loaded; wong decides whether to fill.
  const IS_TOP = window === window.top;
  const LATE_FORM_CHECKS_MS = [1000, 3000];
  let loginFormReported = false;

  /** The origin of `address` resolved against the page, or "null". */
  function originOf(address) {
    try {
      return new URL(address, location.href).origin;
    } catch (_) {
      return "null";
    }
  }

  /** Where the form of `field` posts (`formAction`). */
  function formActionOf(field) {
    return formAction(field.form);
  }

  /**
   * The login form auto-fill would use: the first fillable password field
   * that does not take a new password, and its user name field.
   */
  function loginFormTarget() {
    const inputs = Array.from(document.querySelectorAll("input"));
    const password = fillablePasswordFields(inputs).find((input) => !isNewPasswordField(input));
    return password ? { password, username: usernameFor(password, true) } : null;
  }

  /** Tells wong, once and from the top frame only, that the page has a login form. */
  function reportLoginForm() {
    if (loginFormReported || !CAPTURE_ENABLED || !IS_TOP) {
      return;
    }
    const target = loginFormTarget();
    if (!target) {
      return;
    }
    loginFormReported = true;
    channel.postMessage(JSON.stringify({ kind: "login_form", action: formActionOf(target.password) }));
  }

  if (IS_TOP && CAPTURE_ENABLED) {
    window.addEventListener("load", () => {
      reportLoginForm();
      for (const delay of LATE_FORM_CHECKS_MS) {
        setTimeout(reportLoginForm, delay);
      }
    }, true);
  }

  /**
   * After an auto-fill, the password is taken back out of the field if
   * the form is pointed at another origin before it is sent: its action
   * changing, or a submit button with a formaction elsewhere. This covers
   * markup without script (an injected form or button); a script of the
   * page's own origin can read the field anyway, which is the accepted
   * risk of opt-in auto-fill (ADR 0048, "Phase 2").
   */
  function guardAutoFilled(field) {
    const form = field.form;
    if (!form) {
      return;
    }
    const clearIfElsewhere = (submitter) => {
      const action = submitter && submitter.hasAttribute && submitter.hasAttribute("formaction")
        ? submitter.formAction : formActionOf(field);
      if (action !== "" && originOf(action) !== location.origin) {
        setValue(field, "");
      }
    };
    new MutationObserver(() => clearIfElsewhere(null))
      .observe(form, { attributes: true, attributeFilter: ["action"] });
    // The submit event comes before the form's data is collected.
    addListenerTo.call(form, "submit", (event) => clearIfElsewhere(event.submitter), true);
  }

  /**
   * Called by wong, in the main frame only, with the one login it chose to
   * auto-fill. Checks again, live: the top document's origin, the form
   * posting to this origin, and the fields still empty (or the user name
   * already the same), so nothing the user typed is overwritten.
   */
  window.wongPasswordsAutoFill = (expectedOrigin, username, password) => {
    if (!IS_TOP || !originsHold(expectedOrigin, expectedOrigin)) {
      return "origin changed";
    }
    const target = loginFormTarget();
    if (!target) {
      return "no field";
    }
    const action = formActionOf(target.password);
    if (action !== "" && originOf(action) !== location.origin) {
      return "form posts elsewhere";
    }
    const typedName = target.username && target.username.value !== "" &&
      target.username.value !== username;
    if (target.password.value !== "" || typedName) {
      return "already typed";
    }
    if (target.username && username !== "" && isFillable(target.username)) {
      setValue(target.username, username);
    }
    setValue(target.password, password);
    guardAutoFilled(target.password);
    return "filled";
  };
})();
