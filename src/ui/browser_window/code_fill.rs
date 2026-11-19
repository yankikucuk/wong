//! Verification codes in pages (phase 3, decisions 82 and 83; ADR 0049,
//! "Delivery").
//!
//! - **The code menu.** A one-time-code field (the script's `isCodeField`:
//!   `autocomplete="one-time-code"`, or the bounded name guess the ADR
//!   lists) gets the field menu with the codes of the logins that match
//!   the page, each with its countdown, and "Add Code for …" for matching
//!   logins without one (never in a private window, which writes
//!   nothing). It opens under exactly the password menu's rules: the
//!   user's own click or ↓ (or ⌘\\), a generation per request, the 400 ms
//!   grace, the tab on screen, the frame's origin from WebKit, the
//!   container rules of `matching`. Choosing a code asks the code lock
//!   (`codes::access`: by default a fresh Touch ID), then calls
//!   `wongPasswordsFillCode` in that frame and world, with the code as an
//!   argument, after the same live origin check as a password fill.
//! - **The copy after a password fill.** When a password fill the user
//!   chose succeeds and its login has a code, the code goes to the
//!   pasteboard (concealed, this Mac only, cleared after 60 seconds) and
//!   the page bar says "Code copied". At most one authentication per fill,
//!   and never a code without one from that fill (decision 84): a fill
//!   that prompted carries a `FillGrant` and the copy asks nothing more;
//!   a fill through an open unlock window under "ask every time" asks once
//!   for the code, and a refused prompt only skips the copy ("Code not
//!   copied"). Never in a private window, never after an auto-fill (not a
//!   user action), and not when Settings switched it off
//!   (`codes::access::auto_copy`).
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use objc2_app_kit::NSMenuItem;
use objc2_foundation::{NSRunLoop, NSRunLoopCommonModes, NSTimer};

use super::password_fill::{MenuRequest, content_world, disabled_item, top_origin};
use super::*;
use crate::model::passwords::codes::access::{AutoCopyFacts, CodeRead, FillTrigger, auto_copy};
use crate::model::passwords::codes::record::CodeMetadata;
use crate::model::passwords::codes::totp::{self, CurrentCode};
use crate::model::passwords::field_menu::{CodeAction, CodeChoice};
use crate::model::passwords::login::{LoginMetadata, Place};
use crate::model::passwords::matching;
use crate::services::passwords::{self, CopyPermission, clipboard};

/// What the script answers when it filled the field.
const FILLED: &str = "filled";
/// How long the "Code copied" note stays in the page bar.
const NOTE_LIFETIME: Duration = Duration::from_secs(5);

/// The code part of a field menu: the matching logins with a code, and
/// those without one that a code can be added to.
pub struct CodeMenu {
    pub offers: Vec<(LoginMetadata, CodeMetadata)>,
    pub addable: Vec<LoginMetadata>,
}

impl CodeMenu {
    /// The code menu for `logins` (already matched to the page) in
    /// `place`: nothing is added in a private window.
    pub fn for_logins(logins: &[LoginMetadata], place: &Place) -> CodeMenu {
        passwords::with(|manager| {
            let mut offers = Vec::new();
            let mut addable = Vec::new();
            for login in logins {
                match manager.code_of(&login.id) {
                    Some(code) => offers.push((login.clone(), code)),
                    None if *place != Place::Private => addable.push(login.clone()),
                    None => {}
                }
            }
            CodeMenu { offers, addable }
        })
    }
}

/// One code item whose countdown runs while the menu is open.
struct Countdown {
    item: Retained<NSMenuItem>,
    login: LoginMetadata,
    period: u32,
    /// Whether the item shows the code itself (only under "same as
    /// passwords" while unlocked); it is read again when it changes.
    shows_code: bool,
    last_left: Cell<u32>,
}

thread_local! {
    /// The countdowns of the menu being built or shown. Main thread only.
    static COUNTDOWNS: RefCell<Vec<Countdown>> = const { RefCell::new(Vec::new()) };
}

/// Seconds since 1970 by the wall clock (a code's time).
fn unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default()
}

/// The user name as the menu shows it.
fn shown_name(login: &LoginMetadata) -> String {
    if login.username.is_empty() {
        text(Text::PasswordNoUsername).to_string()
    } else {
        login.username.clone()
    }
}

/// The code items for `request`: a code per login that has one, then "Add
/// Code for …" per login without; a note when there is neither.
pub fn code_items(
    request: &MenuRequest,
    menu: &CodeMenu,
    target: &BrowserWindowController,
    mtm: MainThreadMarker,
) -> Vec<Retained<NSMenuItem>> {
    COUNTDOWNS.with_borrow_mut(Vec::clear);
    let host = request.origin.display_host();
    let mut items = Vec::new();
    if menu.offers.is_empty() && menu.addable.is_empty() {
        items.push(disabled_item(
            &text(Text::CodeMenuNone).replace("{host}", &host),
            mtm,
        ));
    }
    for (login, code) in &menu.offers {
        let shown = passwords::with(|manager| manager.code_shown_in_menu(login));
        let item = code_item(
            request.generation,
            CodeAction::Fill,
            login,
            "timer",
            target,
            mtm,
        );
        let period = code.parameters.period();
        let left = shown.as_ref().map_or_else(
            || totp::seconds_left(period, unix_seconds()),
            |code| code.seconds_left,
        );
        label_code_item(&item, login, &host, shown.as_ref(), left);
        COUNTDOWNS.with_borrow_mut(|countdowns| {
            countdowns.push(Countdown {
                item: item.clone(),
                login: login.clone(),
                period,
                shows_code: shown.is_some(),
                last_left: Cell::new(left),
            })
        });
        items.push(item);
    }
    for login in &menu.addable {
        let item = code_item(
            request.generation,
            CodeAction::Add,
            login,
            "plus",
            target,
            mtm,
        );
        let title = text(Text::CodeMenuAdd).replace("{username}", &shown_name(login));
        item.setTitle(&NSString::from_str(&title));
        item.setSubtitle(Some(&NSString::from_str(&host)));
        items.push(item);
    }
    items
}

/// An item of the code menu carrying its `CodeChoice`.
fn code_item(
    generation: u64,
    action: CodeAction,
    login: &LoginMetadata,
    symbol: &str,
    target: &BrowserWindowController,
    mtm: MainThreadMarker,
) -> Retained<NSMenuItem> {
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::new(),
            Some(sel!(codeItemChosen:)),
            &NSString::new(),
        )
    };
    unsafe { item.setTarget(Some(target)) };
    let choice = CodeChoice {
        generation,
        action,
        login: login.id.clone(),
    };
    unsafe { item.setRepresentedObject(Some(&NSString::from_str(&choice.encode()))) };
    item.setImage(Some(&controls::symbol_image(
        symbol,
        design::symbol_size::SMALL,
        Weight::Regular,
        None,
    )));
    item
}

/// The title and subtitle of a code item: the code itself when it may be
/// shown, else "Verification code for …"; under it the site (and name)
/// and the seconds left.
fn label_code_item(
    item: &NSMenuItem,
    login: &LoginMetadata,
    host: &str,
    shown: Option<&CurrentCode>,
    seconds_left: u32,
) {
    let name = shown_name(login);
    let (title, subtitle) = match shown {
        Some(code) => (
            totp::grouped(code.code.expose()),
            text(Text::CodeMenuShownSubtitle).replace("{username}", &name),
        ),
        None => (
            text(Text::CodeMenuFill).replace("{username}", &name),
            text(Text::CodeMenuSecondsLeft).to_string(),
        ),
    };
    let subtitle = subtitle
        .replace("{host}", host)
        .replace("{seconds}", &seconds_left.to_string());
    item.setTitle(&NSString::from_str(&title));
    item.setSubtitle(Some(&NSString::from_str(&subtitle)));
}

/// Starts the countdown of the code items among `items`: once a second,
/// in the common run loop modes (so it runs while the menu tracks the
/// pointer). Returns the timer, which the caller invalidates when the menu
/// closes; `None` when no item counts down.
pub fn start_countdown(items: &[Retained<NSMenuItem>]) -> Option<Retained<NSTimer>> {
    let counting = COUNTDOWNS.with_borrow(|countdowns| {
        countdowns
            .iter()
            .any(|countdown| items.iter().any(|item| ptr::eq(&**item, &*countdown.item)))
    });
    if !counting {
        return None;
    }
    let tick = block2::RcBlock::new(|_timer: std::ptr::NonNull<NSTimer>| {
        COUNTDOWNS.with_borrow(|countdowns| countdowns.iter().for_each(refresh_countdown));
    });
    // SAFETY: a repeating timer on the main run loop, where the menu and
    // its items live; invalidated by the caller once the menu closes.
    unsafe {
        let timer = NSTimer::timerWithTimeInterval_repeats_block(1.0, true, &tick);
        NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
        Some(timer)
    }
}

/// Stops the countdown `timer` (from [`start_countdown`]) once the menu
/// closed, and forgets the items it updated.
pub fn end_countdown(timer: Option<Retained<NSTimer>>) {
    if let Some(timer) = timer {
        timer.invalidate();
    }
    COUNTDOWNS.with_borrow_mut(Vec::clear);
}

/// One second of a countdown: the seconds left, and a shown code read
/// again when a new one begins.
fn refresh_countdown(countdown: &Countdown) {
    let left = totp::seconds_left(countdown.period, unix_seconds());
    let renewed = left > countdown.last_left.get();
    countdown.last_left.set(left);
    let host = countdown.login.origin.display_host();
    let shown = if countdown.shows_code && renewed {
        passwords::with(|manager| manager.code_shown_in_menu(&countdown.login))
    } else {
        None
    };
    if countdown.shows_code && !renewed {
        // Keep the code in the title; only the seconds change.
        let subtitle = text(Text::CodeMenuShownSubtitle)
            .replace("{username}", &shown_name(&countdown.login))
            .replace("{host}", &host)
            .replace("{seconds}", &left.to_string());
        countdown
            .item
            .setSubtitle(Some(&NSString::from_str(&subtitle)));
        return;
    }
    label_code_item(
        &countdown.item,
        &countdown.login,
        &host,
        shown.as_ref(),
        left,
    );
}

impl BrowserWindowController {
    /// A code item of the field menu was chosen; `encoded` is its
    /// `field_menu::CodeChoice`. The same rules as a login's choice: the
    /// current request, the tab on screen, after the grace.
    pub(super) fn choose_code_item(&self, encoded: &str) {
        COUNTDOWNS.with_borrow_mut(Vec::clear);
        let Some(choice) = CodeChoice::decode(encoded) else {
            return;
        };
        let request = self.ivars().passwords.borrow_mut().menu.take();
        let Some(request) = request else {
            return;
        };
        let shown = self.web_view_is_shown(&request.web_view);
        let accepted = self
            .ivars()
            .passwords
            .borrow_mut()
            .menu_state
            .accept_generation(
                choice.generation,
                page_key(&request.web_view),
                shown,
                Instant::now(),
            );
        if !accepted || request.generation != choice.generation {
            return;
        }
        let Some(login) = request
            .logins
            .iter()
            .find(|login| login.id == choice.login)
            .cloned()
        else {
            return;
        };
        match choice.action {
            CodeAction::Fill => self.fill_code(request, login),
            CodeAction::Add => {
                // Never from a private window: adding writes.
                if self.password_place(&request.web_view) == Some(Place::Private) {
                    return;
                }
                crate::ui::verification_codes::add_code(
                    login,
                    Some(request.web_view.clone()),
                    self.mtm(),
                );
            }
        }
    }

    /// Reads the code of `login` under the code lock, then sends it.
    fn fill_code(&self, request: MenuRequest, login: LoginMetadata) {
        let reason =
            text(Text::PasswordReasonCodeFill).replace("{host}", &request.origin.display_host());
        let controller = self.retain();
        passwords::with(|manager| {
            manager.with_code(&login.clone(), CodeRead::Fill, &reason, move |code| {
                if let Some(code) = code {
                    controller.send_code_to_frame(&request, &login, &code);
                }
                // The code is wiped as it drops.
            });
        });
    }

    /// Sends one code to the frame of `request`, after the checks a login's
    /// fill makes: the web view's address still has the matched origin,
    /// the login still matches the tab's place; the script checks the
    /// frame's live origin and that the field is still a code field.
    fn send_code_to_frame(&self, request: &MenuRequest, login: &LoginMetadata, code: &CurrentCode) {
        let web_view = &request.web_view;
        let Some(top) = top_origin(web_view) else {
            return;
        };
        let frame_still_matches = match &request.frame {
            Some(frame) => {
                self.usable_frame_origin(web_view, frame).as_ref() == Some(&request.origin)
            }
            None => top == request.origin,
        };
        let Some(place) = self.password_place(web_view) else {
            return;
        };
        let login_still_matches = matching::login_matches(login, &request.origin, &place);
        if !frame_still_matches || !login_still_matches || !self.holds_web_view(web_view) {
            return;
        }
        let keys = [
            NSString::from_str("expectedOrigin"),
            NSString::from_str("expectedTop"),
            NSString::from_str("code"),
        ];
        let values = [
            NSString::from_str(&request.origin.serialized()),
            NSString::from_str(&top.serialized()),
            NSString::from_str(code.code.expose()),
        ];
        let key_refs: Vec<&NSString> = keys.iter().map(|key| &**key).collect();
        let value_refs: Vec<&AnyObject> = values.iter().map(|value| value.as_ref()).collect();
        let arguments = NSDictionary::from_slices(&key_refs, &value_refs);
        let completion =
            block2::RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
                // SAFETY: WebKit passes a valid object or null.
                let filled = unsafe { result.as_ref() }
                    .and_then(|object| object.downcast_ref::<NSString>())
                    .is_some_and(|answer| answer.to_string() == FILLED);
                if filled {
                    crate::services::crash_journal::note("verification code filled");
                }
            });
        unsafe {
            web_view.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
                &NSString::from_str(
                    "return wongPasswordsFillCode(expectedOrigin, expectedTop, code);",
                ),
                Some(&arguments),
                request.frame.as_deref(),
                &content_world(self.mtm()),
                Some(&completion),
            );
        }
    }

    /// After a password fill the user chose in tab `page`: copies the
    /// login's code when `codes::access::auto_copy` allows, under the fill's
    /// `permission` (decision 84), then says so in the page bar.
    pub(super) fn copy_code_after_fill(
        &self,
        page: usize,
        login: &LoginMetadata,
        place: &Place,
        filled: bool,
        permission: CopyPermission,
    ) {
        let (enabled, has_code) = passwords::with(|manager| {
            (
                manager.copies_code_after_fill(),
                manager.has_code(&login.id),
            )
        });
        let facts = AutoCopyFacts {
            enabled,
            place,
            trigger: FillTrigger::UserChoice,
            filled,
            has_code,
        };
        if let Err(skip) = auto_copy(&facts) {
            #[cfg(debug_assertions)]
            eprintln!("wong code copy skipped: {skip:?}");
            let _ = skip;
            return;
        }
        match permission {
            CopyPermission::Grant(grant) => {
                let code = passwords::with(|manager| manager.code_after_fill(grant, login));
                if let Some(code) = code {
                    self.copy_filled_code(page, &code);
                }
            }
            CopyPermission::AskForCode => {
                // One fresh authentication, for the code alone; refused,
                // the password stays filled and only the copy is skipped.
                let controller = self.retain();
                passwords::with(|manager| {
                    manager.code_after_fill_asking(
                        login,
                        text(Text::PasswordReasonCodeCopy),
                        move |code| match code {
                            Some(code) => controller.copy_filled_code(page, &code),
                            None => controller.show_code_note(
                                page,
                                Text::CodeNotCopiedTitle,
                                Text::CodeNotCopiedDetail,
                            ),
                        },
                    );
                });
            }
        }
    }

    /// Puts `code` on the pasteboard and says so in tab `page`'s bar.
    fn copy_filled_code(&self, page: usize, code: &CurrentCode) {
        clipboard::copy_concealed(&code.code);
        crate::services::crash_journal::note("verification code copied after fill");
        self.show_code_note(page, Text::CodeCopiedTitle, Text::CodeCopiedDetail);
    }

    /// A note ("Code copied", "Code not copied") in the page bar of tab
    /// `page`, when it is on screen and the bar is not asking to save a
    /// password; hidden again after [`NOTE_LIFETIME`].
    fn show_code_note(&self, page: usize, title: Text, detail: Text) {
        let selected = self.selected_web_view().map(|web_view| page_key(&web_view));
        let asking = self.ivars().passwords.borrow().offer.is_some();
        let Some(bar) = self.ivars().password_bar.get() else {
            return;
        };
        if selected != Some(page) || asking {
            return;
        }
        bar.show_note(text(title), text(detail));
        let controller = objc2::rc::Weak::from_retained(&self.retain());
        let hide = block2::RcBlock::new(move |_timer: std::ptr::NonNull<NSTimer>| {
            let Some(controller) = controller.load() else {
                return;
            };
            if let Some(bar) = controller.ivars().password_bar.get() {
                // Only the note: a save question shown since stays.
                if bar.shows_note() {
                    bar.hide();
                }
            }
        });
        // SAFETY: a one-shot timer on the main run loop, where the window
        // lives; it holds the controller weakly.
        unsafe {
            let timer = NSTimer::timerWithTimeInterval_repeats_block(
                NOTE_LIFETIME.as_secs_f64(),
                false,
                &hide,
            );
            NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
        }
    }
}
