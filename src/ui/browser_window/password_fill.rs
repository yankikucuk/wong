//! Saving and filling logins in pages (project decision 80, 3A to 6A;
//! ADR 0048, "Data flow").
//!
//! `assets/passwords.js` runs in every frame of a tab, in wong's own
//! content world `wong-passwords`, and posts to the `wongPasswords`
//! handler registered in that world only. Each message goes through
//! [`BrowserWindowController::password_message`]:
//!
//! 1. the frame's origin is taken from `WKScriptMessage.frameInfo` and
//!    the web view's address, never from the message
//!    (`model::passwords::frames`); a frame that is not https, or a
//!    subframe of another origin than the page, is dropped;
//! 2. a capture (a submitted login) becomes the save or update bar
//!    (`model::passwords::save_offer`), never in a private window;
//! 3. a focused login field gets the field menu when logins match
//!    (`model::passwords::matching`); ⌘\ shows the same menu.
//!
//! Choosing a login asks the lock gate, reads the password and calls
//! `wongPasswordsFill` in that frame and that world only, with the values
//! as arguments. Before the call wong compares the web view's *current*
//! address with the origin the login matched; the frame info it has is
//! the snapshot WebKit took when the field reported, so it cannot tell
//! whether that frame navigated since. The guard against such races is
//! the script's own live check, in the frame, right before it sets
//! anything: `location.origin` and `self.origin` of the document and, for
//! a subframe, the top frame's origin (security review L6).
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use objc2_app_kit::NSMenu;
use objc2_web_kit::{
    WKContentWorld, WKFrameInfo, WKScriptMessage, WKScriptMessageHandler, WKUserScript,
    WKUserScriptInjectionTime,
};

use super::*;
use crate::model::passwords::field_menu::{Choice, FieldMenuState};
use crate::model::passwords::frames::{FrameFacts, FrameVerdict, frame_verdict};
use crate::model::passwords::login::{LoginMetadata, Place};
use crate::model::passwords::origin::Origin;
use crate::model::passwords::page_messages::{self, FieldRect, PageMessage};
use crate::model::passwords::save_offer::{Offer, Submission};
use crate::services::passwords;

/// The form script (see its header).
const PASSWORDS_SCRIPT: &str = include_str!("assets/passwords.js");
/// What the script's capture switch is written as, replaced before
/// injection.
const CAPTURE_PLACEHOLDER: &str = "__WONG_CAPTURE__";
/// The script's message channel, registered in its world only.
const MESSAGE_HANDLER_NAME: &str = "wongPasswords";
/// wong's content world for the script and every call into it.
const CONTENT_WORLD_NAME: &str = "wong-passwords";
/// How long the bar's offer (and the typed password it holds) is kept
/// at most without an answer.
const OFFER_LIFETIME: Duration = Duration::from_secs(5 * 60);
/// What the script answers when it filled the form.
const FILLED: &str = "filled";
/// Below the field, before the menu: the menu must not hide the field.
const MENU_GAP: f64 = 4.0;

thread_local! {
    static MESSAGES: OnceCell<Retained<PasswordMessages>> = const { OnceCell::new() };
}

define_class!(
    /// Receives every tab's password messages and hands each to the
    /// window that holds the tab. One instance for the whole app.
    // SAFETY: NSObject has no subclassing requirements; no Drop impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongPasswordMessages"]
    struct PasswordMessages;

    unsafe impl NSObjectProtocol for PasswordMessages {}

    unsafe impl WKScriptMessageHandler for PasswordMessages {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn did_receive_message(
            &self,
            _controller: &WKUserContentController,
            message: &WKScriptMessage,
        ) {
            let body = unsafe { message.body() };
            let Some(parsed) = body
                .downcast_ref::<NSString>()
                .and_then(|json| page_messages::parse(json.to_string()))
            else {
                return;
            };
            let (Some(web_view), frame) =
                (unsafe { message.webView() }, unsafe { message.frameInfo() })
            else {
                return;
            };
            let owner = OPEN_WINDOWS.with_borrow(|windows| {
                windows
                    .iter()
                    .find(|controller| controller.holds_web_view(&web_view))
                    .cloned()
            });
            if let Some(controller) = owner {
                controller.password_message(&web_view, frame, parsed);
            }
        }
    }
);

/// Adds the script and its message channel to a tab's configuration.
/// In a private window the script never reports captures (decision 80,
/// 6A); filling still works there.
pub fn install(configuration: &WKWebViewConfiguration, mode: BrowsingMode, mtm: MainThreadMarker) {
    let handler = MESSAGES.with(|cell| {
        cell.get_or_init(|| unsafe { msg_send![PasswordMessages::alloc(mtm), init] })
            .clone()
    });
    let world = content_world(mtm);
    let source = script_source(mode == BrowsingMode::Private);
    let script = unsafe {
        WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
            WKUserScript::alloc(mtm),
            &NSString::from_str(&source),
            WKUserScriptInjectionTime::AtDocumentStart,
            false,
            &world,
        )
    };
    unsafe {
        let content = configuration.userContentController();
        content.addUserScript(&script);
        content.addScriptMessageHandler_contentWorld_name(
            ProtocolObject::from_ref(&*handler),
            &world,
            &NSString::from_str(MESSAGE_HANDLER_NAME),
        );
    }
}

/// The script with its capture switch set: off in private windows.
fn script_source(private: bool) -> String {
    PASSWORDS_SCRIPT.replace(CAPTURE_PLACEHOLDER, if private { "false" } else { "true" })
}

fn content_world(mtm: MainThreadMarker) -> Retained<WKContentWorld> {
    unsafe { WKContentWorld::worldWithName(&NSString::from_str(CONTENT_WORLD_NAME), mtm) }
}

/// A login form submitted in a tab, waiting for the bar's answer.
pub struct PendingOffer {
    page: usize,
    submission: Submission,
    place: Place,
    offer: Offer,
    since: Instant,
}

/// The login field a tab reported focus in last: where ⌘\ fills.
pub struct FocusedField {
    frame: Retained<WKFrameInfo>,
    origin: Origin,
    rect: Option<FieldRect>,
}

/// The field menu on its way to the screen, and what its items fill.
pub struct MenuRequest {
    /// Set by `request_password_menu`; each item carries it, and only
    /// the current one fills (security review M2).
    generation: u64,
    web_view: Retained<WKWebView>,
    /// `None` fills the main frame (⌘\ before any field had focus).
    frame: Option<Retained<WKFrameInfo>>,
    origin: Origin,
    rect: Option<FieldRect>,
    logins: Vec<LoginMetadata>,
}

/// What the password state of a window keeps per tab.
#[derive(Default)]
pub struct PasswordState {
    pub offer: Option<PendingOffer>,
    pub focused: HashMap<usize, FocusedField>,
    pub menu: Option<MenuRequest>,
    /// Generations, the menu's grace and the pause after a dismissal
    /// (`model::passwords::field_menu`).
    pub menu_state: FieldMenuState,
}

/// The answer the bar was given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarAnswer {
    Save,
    Never,
    NotNow,
}

impl BrowserWindowController {
    /// One message from the form script of `web_view`'s `frame`.
    fn password_message(
        &self,
        web_view: &WKWebView,
        frame: Retained<WKFrameInfo>,
        message: PageMessage,
    ) {
        let Some(origin) = self.usable_frame_origin(web_view, &frame) else {
            return;
        };
        match message {
            PageMessage::Capture {
                username,
                password,
                action,
            } => {
                let submission = Submission {
                    origin,
                    username,
                    password,
                    action,
                };
                self.offer_to_save(web_view, submission);
            }
            PageMessage::Focus { rect, open_menu } => {
                // A tab that is not on screen cannot have the user's
                // click in it (M2).
                if !self.web_view_is_shown(web_view) {
                    return;
                }
                self.ivars().passwords.borrow_mut().focused.insert(
                    page_key(web_view),
                    FocusedField {
                        frame: frame.clone(),
                        origin: origin.clone(),
                        rect,
                    },
                );
                let Some(place) = self.password_place(web_view) else {
                    return;
                };
                // Only the user's own click or ↓ on the field opens the
                // menu, and not again right after they dismissed it (M1).
                let may_open = self
                    .ivars()
                    .passwords
                    .borrow()
                    .menu_state
                    .may_open(page_key(web_view), Instant::now());
                if !open_menu || !may_open {
                    return;
                }
                let logins = passwords::with(|manager| manager.matching(&origin, &place));
                if !logins.is_empty() {
                    self.request_password_menu(MenuRequest {
                        generation: 0,
                        web_view: web_view.retain(),
                        frame: Some(frame),
                        origin,
                        rect,
                        logins,
                    });
                }
            }
        }
    }

    /// The origin of `frame` when the password manager may use it: an
    /// https frame that is the main frame or of the main frame's origin
    /// (`model::passwords::frames`). Facts from WebKit only.
    fn usable_frame_origin(&self, web_view: &WKWebView, frame: &WKFrameInfo) -> Option<Origin> {
        let security = unsafe { frame.securityOrigin() };
        let facts = FrameFacts {
            scheme: unsafe { security.protocol() }.to_string(),
            host: unsafe { security.host() }.to_string(),
            port: u16::try_from(unsafe { security.port() }).unwrap_or(u16::MAX),
            is_main_frame: unsafe { frame.isMainFrame() },
        };
        match frame_verdict(&facts, top_origin(web_view).as_ref()) {
            FrameVerdict::Use(origin) => Some(origin),
            FrameVerdict::Ignore(_) => None,
        }
    }

    /// Where `web_view` browses for the password manager, taken from the
    /// workspace model: the shown workspace's container (none in private
    /// windows), confirmed by the tab's data store being the store that
    /// container has. `None` when the store is any other (a tab still on
    /// another container's store, a store that could not be made): such a
    /// tab is neither filled nor saved from (security review L4).
    fn password_place(&self, web_view: &WKWebView) -> Option<Place> {
        let tab_store = unsafe { web_view.configuration().websiteDataStore() };
        let container = self.workspace_container(None);
        let expected_store = if container.is_empty() {
            Some(self.ivars().data_store.clone())
        } else {
            web_view_configuration::container_data_store(&container, self.mtm())
        };
        let store_is_expected =
            expected_store.is_some_and(|expected| ptr::eq(&*expected, &*tab_store));
        Place::of_tab(self.is_private(), &container, store_is_expected)
    }

    // MARK: The bar

    /// Shows the save or update bar for `submission`, if the rules offer
    /// anything (`save_offer::decide`).
    fn offer_to_save(&self, web_view: &WKWebView, submission: Submission) {
        // A tab of an unknown place saves nothing (L4).
        let Some(place) = self.password_place(web_view) else {
            return;
        };
        if place == Place::Private {
            // Never in a private window (6A); the script there does not
            // even report, this is the second line.
            return;
        }
        let offer = passwords::with(|manager| manager.offer(&submission, &place));
        if matches!(offer, Offer::Nothing(_)) {
            return;
        }
        crate::services::crash_journal::note("password bar");
        self.ivars().passwords.borrow_mut().offer = Some(PendingOffer {
            page: page_key(web_view),
            submission,
            place,
            offer,
            since: Instant::now(),
        });
        self.show_password_bar_for_selected_tab();
        self.schedule_password_offer_expiry();
    }

    /// Shows the bar when the pending offer belongs to the tab on screen,
    /// and drops the offer otherwise: an offer is for the tab it was made
    /// in, while it is in front.
    pub(super) fn show_password_bar_for_selected_tab(&self) {
        let Some(bar) = self.ivars().password_bar.get() else {
            return;
        };
        let selected = self.selected_web_view().map(|web_view| page_key(&web_view));
        let mut state = self.ivars().passwords.borrow_mut();
        let Some(pending) = state.offer.as_ref() else {
            bar.hide();
            return;
        };
        if Some(pending.page) != selected || pending.since.elapsed() > OFFER_LIFETIME {
            state.offer = None;
            bar.hide();
            return;
        }
        let host = pending.submission.origin.display_host();
        let username = if pending.submission.username.is_empty() {
            text(Text::PasswordNoUsername).to_string()
        } else {
            pending.submission.username.clone()
        };
        match pending.offer {
            Offer::Update(_) => bar.show(
                text(Text::PasswordBarUpdateTitle),
                &text(Text::PasswordBarUpdateDetail)
                    .replace("{username}", &username)
                    .replace("{host}", &host),
                Text::PasswordBarUpdate,
            ),
            _ => bar.show(
                &text(Text::PasswordBarSaveTitle).replace("{host}", &host),
                &text(Text::PasswordBarSaveDetail).replace("{username}", &username),
                Text::DialogSave,
            ),
        }
    }

    /// The bar's buttons.
    pub(super) fn answer_password_bar(&self, answer: BarAnswer) {
        let pending = self.ivars().passwords.borrow_mut().offer.take();
        if let Some(bar) = self.ivars().password_bar.get() {
            bar.hide();
        }
        let Some(pending) = pending else {
            return;
        };
        let result = passwords::with(|manager| match answer {
            BarAnswer::NotNow => Ok(()),
            BarAnswer::Never => {
                manager.never_for(&pending.submission.origin, &pending.place);
                Ok(())
            }
            BarAnswer::Save => match &pending.offer {
                Offer::Update(id) => manager.update_password(id, &pending.submission.password),
                _ => manager
                    .save(&pending.submission, &pending.place)
                    .map(|_| ()),
            },
        });
        // `pending` (and the typed password in it) is dropped here.
        drop(pending);
        if result.is_err() {
            crate::ui::design::dialog_window::Dialog::titled(Text::PasswordSaveFailed)
                .icon(crate::ui::design::dialog_window::DialogIcon::Warning(
                    "exclamationmark.triangle",
                ))
                .message(text(Text::PasswordSaveFailedNote))
                .run_modal(self.mtm());
        }
    }

    /// Checks again in a while whether the offer is too old to keep.
    fn schedule_password_offer_expiry(&self) {
        let none: Option<&AnyObject> = None;
        unsafe {
            let _: () = msg_send![
                self,
                performSelector: sel!(expirePasswordOffer:),
                withObject: none,
                afterDelay: OFFER_LIFETIME.as_secs_f64() + 1.0
            ];
        }
    }

    /// Drops the offer when it outlived [`OFFER_LIFETIME`].
    pub(super) fn expire_password_offer(&self) {
        let expired = self
            .ivars()
            .passwords
            .borrow()
            .offer
            .as_ref()
            .is_some_and(|pending| pending.since.elapsed() > OFFER_LIFETIME);
        if expired {
            self.answer_password_bar(BarAnswer::NotNow);
        }
    }

    /// Forgets what a closing tab left: its offer and its focused field.
    pub(super) fn forget_password_state(&self, web_view: &WKWebView) {
        let key = page_key(web_view);
        let mut state = self.ivars().passwords.borrow_mut();
        state.focused.remove(&key);
        if state
            .offer
            .as_ref()
            .is_some_and(|pending| pending.page == key)
        {
            state.offer = None;
            if let Some(bar) = self.ivars().password_bar.get() {
                bar.hide();
            }
        }
        if state
            .menu
            .as_ref()
            .is_some_and(|request| page_key(&request.web_view) == key)
        {
            state.menu = None;
        }
    }

    // MARK: Filling

    /// View > Fill Password (⌘\): the field menu at the login field that
    /// had focus last, or for the page itself when none did.
    pub(super) fn fill_password_command(&self) {
        let Some(web_view) = self.selected_web_view() else {
            return;
        };
        let focused = {
            let state = self.ivars().passwords.borrow();
            state
                .focused
                .get(&page_key(&web_view))
                .map(|field| (field.frame.clone(), field.origin.clone(), field.rect))
        };
        let (frame, origin, rect) = match focused {
            // The field's frame must still be usable (the page may have
            // moved on since it reported).
            Some((frame, origin, rect))
                if self.usable_frame_origin(&web_view, &frame).as_ref() == Some(&origin) =>
            {
                (Some(frame), origin, rect)
            }
            _ => match top_origin(&web_view).filter(Origin::is_https) {
                Some(origin) => (None, origin, None),
                None => {
                    self.show_password_menu_note(&web_view, text(Text::PasswordMenuNotHere));
                    return;
                }
            },
        };
        let Some(place) = self.password_place(&web_view) else {
            self.show_password_menu_note(&web_view, text(Text::PasswordMenuUnknownPlace));
            return;
        };
        let logins = passwords::with(|manager| manager.matching(&origin, &place));
        self.request_password_menu(MenuRequest {
            generation: 0,
            web_view,
            frame,
            origin,
            rect,
            logins,
        });
    }

    /// Keeps `request` and shows its menu on the next pass of the run
    /// loop: a menu tracks the mouse in a loop of its own, which must not
    /// run inside WebKit's message delivery.
    fn request_password_menu(&self, mut request: MenuRequest) {
        {
            let mut state = self.ivars().passwords.borrow_mut();
            request.generation = state.menu_state.request(page_key(&request.web_view));
            state.menu = Some(request);
        }
        let none: Option<&AnyObject> = None;
        unsafe {
            let _: () = msg_send![
                self,
                performSelector: sel!(showPasswordMenu:),
                withObject: none,
                afterDelay: 0.0f64
            ];
        }
    }

    /// Pops up the menu of the kept request: one item per matching login,
    /// then Manage Passwords…; a note when nothing matches.
    pub(super) fn show_requested_password_menu(&self) {
        let mtm = self.mtm();
        let (web_view, point, items) = {
            let mut state = self.ivars().passwords.borrow_mut();
            let Some(request) = state.menu.as_ref() else {
                return;
            };
            // A request whose tab left the screen is dropped, not kept for
            // a later menu (M2).
            if !self.web_view_is_shown(&request.web_view) {
                state.menu = None;
                return;
            }
            let items = menu_items(request, self, mtm);
            (
                request.web_view.clone(),
                menu_point(&request.web_view, request.rect),
                items,
            )
        };
        let menu = NSMenu::new(mtm);
        menu.setAutoenablesItems(false);
        for item in &items {
            menu.addItem(item);
        }
        // The logins can be chosen only once the menu has been open for
        // the grace: until then they are disabled, so a click, Return or
        // accessibility press already on its way picks nothing (M1).
        // NSMenu delivers an item's action only after its selection flash,
        // so the time of the action alone cannot tell a hasty choice.
        let logins: Vec<Retained<NSMenuItem>> = items
            .iter()
            .filter(|item| item.action() == Some(sel!(fillChosenLogin:)))
            .cloned()
            .collect();
        for item in &logins {
            item.setEnabled(false);
        }
        enable_after_grace(logins);
        self.ivars()
            .passwords
            .borrow_mut()
            .menu_state
            .shown(Instant::now());
        let chosen = pop_up_over(&menu, &web_view, point);
        if !chosen {
            // Dismissed: the page cannot push it back at once (M1).
            self.ivars()
                .passwords
                .borrow_mut()
                .menu_state
                .dismissed(Instant::now());
        }
    }

    /// Whether `web_view` is on screen in this window: the selected tab
    /// or a pane of its split view.
    fn web_view_is_shown(&self, web_view: &WKWebView) -> bool {
        self.shown_web_views()
            .iter()
            .any(|shown| ptr::eq(&**shown, web_view))
    }

    /// A menu with one disabled line and Manage Passwords…, under the
    /// page's top corner.
    fn show_password_menu_note(&self, web_view: &WKWebView, note: &str) {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        menu.setAutoenablesItems(false);
        menu.addItem(&disabled_item(note, mtm));
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        menu.addItem(&manage_item(self, mtm));
        pop_up_over(&menu, web_view, menu_point(web_view, None));
    }

    /// An item of the field menu was chosen; `encoded` is its
    /// `field_menu::Choice`. It fills only when it belongs to the request
    /// still current, in the tab still on screen, chosen after the menu's
    /// grace (M1, M2). Then the lock gate asks, and the login is sent.
    pub(super) fn fill_chosen_login(&self, encoded: &str) {
        let Some(choice) = Choice::decode(encoded) else {
            return;
        };
        let request = self.ivars().passwords.borrow_mut().menu.take();
        let Some(request) = request else {
            return;
        };
        let shown = self.web_view_is_shown(&request.web_view);
        let accepted = self.ivars().passwords.borrow_mut().menu_state.accept(
            &choice,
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
        let reason =
            text(Text::PasswordReasonFill).replace("{host}", &request.origin.display_host());
        let controller = self.retain();
        passwords::with(|manager| {
            manager.with_password(&login.id.clone(), &reason, move |password| {
                if let Some(password) = password {
                    controller.send_login_to_frame(&request, &login, &password);
                }
                // The password read for this fill is wiped here.
            });
        });
    }

    /// Sends one login to the frame it is for. The web view's current
    /// address must still have the matched origin, and the login must
    /// still match the tab's place; the frame's own origin is the
    /// snapshot of its last report, so the live check that the frame is
    /// still that site is the script's (`wongPasswordsFill`).
    fn send_login_to_frame(
        &self,
        request: &MenuRequest,
        login: &LoginMetadata,
        password: &crate::model::passwords::secret::Secret,
    ) {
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
        let login_still_matches =
            crate::model::passwords::matching::login_matches(login, &request.origin, &place);
        if !frame_still_matches || !login_still_matches || !self.holds_web_view(web_view) {
            return;
        }
        let keys = [
            NSString::from_str("expectedOrigin"),
            NSString::from_str("expectedTop"),
            NSString::from_str("username"),
            NSString::from_str("password"),
        ];
        let values = [
            NSString::from_str(&request.origin.serialized()),
            NSString::from_str(&top.serialized()),
            NSString::from_str(&login.username),
            NSString::from_str(password.expose()),
        ];
        let key_refs: Vec<&NSString> = keys.iter().map(|key| &**key).collect();
        let value_refs: Vec<&AnyObject> = values.iter().map(|value| value.as_ref()).collect();
        let arguments = NSDictionary::from_slices(&key_refs, &value_refs);
        let id = login.id.clone();
        // A private window's fill is not written down anywhere (M4).
        let records_use = place.records_use();
        let completion =
            block2::RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
                // SAFETY: WebKit passes a valid object or null.
                let filled = unsafe { result.as_ref() }
                    .and_then(|object| object.downcast_ref::<NSString>())
                    .is_some_and(|answer| answer.to_string() == FILLED);
                if filled {
                    crate::services::crash_journal::note("password filled");
                    if records_use {
                        passwords::with(|manager| manager.mark_used(&id));
                    }
                }
            });
        unsafe {
            web_view.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
                &NSString::from_str(
                    "return wongPasswordsFill(expectedOrigin, expectedTop, username, password);",
                ),
                Some(&arguments),
                request.frame.as_deref(),
                &content_world(self.mtm()),
                Some(&completion),
            );
        }
    }
}

/// Pops `menu` up at `point` of `web_view`, placed through the web view's
/// superview: a menu shown "in" the tab's web view would go through its
/// context-menu hook (`page_menu::PageWebView`), which would treat it as
/// the page's own menu (and, with no event behind it, crashed on a nil
/// event). Returns whether an item was chosen.
fn pop_up_over(menu: &NSMenu, web_view: &WKWebView, point: NSPoint) -> bool {
    match unsafe { web_view.superview() } {
        Some(container) => {
            let location = web_view.convertPoint_toView(point, Some(&container));
            menu.popUpMenuPositioningItem_atLocation_inView(None, location, Some(&container))
        }
        None => false,
    }
}

/// Enables `items` once `field_menu::SELECTION_GRACE` has passed. The
/// timer runs in the common modes, so it fires while the menu tracks the
/// pointer in a run loop mode of its own.
fn enable_after_grace(items: Vec<Retained<NSMenuItem>>) {
    let enable = block2::RcBlock::new(
        move |_timer: std::ptr::NonNull<objc2_foundation::NSTimer>| {
            for item in &items {
                item.setEnabled(true);
            }
        },
    );
    // SAFETY: a one-shot timer on the main run loop, which is where the
    // menu and its items live.
    unsafe {
        let timer = objc2_foundation::NSTimer::timerWithTimeInterval_repeats_block(
            crate::model::passwords::field_menu::SELECTION_GRACE.as_secs_f64(),
            false,
            &enable,
        );
        objc2_foundation::NSRunLoop::mainRunLoop()
            .addTimer_forMode(&timer, objc2_foundation::NSRunLoopCommonModes);
    }
}

/// The origin of the address `web_view` shows, if it has one.
fn top_origin(web_view: &WKWebView) -> Option<Origin> {
    let address = unsafe { web_view.URL() }?.absoluteString()?.to_string();
    Origin::parse(&address)
}

/// The items of the field menu for `request`.
fn menu_items(
    request: &MenuRequest,
    target: &BrowserWindowController,
    mtm: MainThreadMarker,
) -> Vec<Retained<NSMenuItem>> {
    let mut items = Vec::new();
    if request.logins.is_empty() {
        items.push(disabled_item(
            &text(Text::PasswordMenuNone).replace("{host}", &request.origin.display_host()),
            mtm,
        ));
    }
    for login in &request.logins {
        let name = if login.username.is_empty() {
            text(Text::PasswordNoUsername).to_string()
        } else {
            login.username.clone()
        };
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(&name),
                Some(sel!(fillChosenLogin:)),
                &NSString::new(),
            )
        };
        unsafe { item.setTarget(Some(target)) };
        let choice = Choice {
            generation: request.generation,
            login: login.id.clone(),
        };
        unsafe { item.setRepresentedObject(Some(&NSString::from_str(&choice.encode()))) };
        // The site under the name, as the decision page shows it.
        let subtitle = NSString::from_str(&login.origin.display_host());
        item.setSubtitle(Some(&subtitle));
        item.setImage(Some(&controls::symbol_image(
            "key.fill",
            design::symbol_size::SMALL,
            Weight::Regular,
            None,
        )));
        items.push(item);
    }
    items.push(NSMenuItem::separatorItem(mtm));
    items.push(manage_item(target, mtm));
    items
}

fn disabled_item(title: &str, mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(title),
            None,
            &NSString::new(),
        )
    };
    item.setEnabled(false);
    item
}

fn manage_item(target: &BrowserWindowController, mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(text(Text::PasswordMenuManage)),
            Some(sel!(managePasswords:)),
            &NSString::new(),
        )
    };
    unsafe { item.setTarget(Some(target)) };
    item
}

/// Where the menu opens in `web_view`: under the field's leading edge, or
/// near the page's top corner when the field's place is not known.
fn menu_point(web_view: &WKWebView, rect: Option<FieldRect>) -> NSPoint {
    let scale = unsafe { web_view.pageZoom() * web_view.magnification() };
    let (x, below) = match rect {
        Some(rect) => (rect.x * scale, (rect.y + rect.height) * scale + MENU_GAP),
        None => (space::EXTRA_LARGE, space::EXTRA_LARGE),
    };
    let height = web_view.bounds().size.height;
    let below = below.clamp(0.0, height);
    if web_view.isFlipped() {
        NSPoint::new(x, below)
    } else {
        NSPoint::new(x, height - below)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_capture_switch_is_set_once_per_window_kind() {
        assert_eq!(PASSWORDS_SCRIPT.matches(CAPTURE_PLACEHOLDER).count(), 1);
        let standard = script_source(false);
        let private = script_source(true);
        assert!(standard.contains("const CAPTURE_ENABLED = true;"));
        assert!(private.contains("const CAPTURE_ENABLED = false;"));
        assert!(!private.contains(CAPTURE_PLACEHOLDER));
    }

    #[test]
    fn the_script_posts_only_to_its_own_channel_and_never_names_an_origin() {
        assert!(PASSWORDS_SCRIPT.contains("messageHandlers.wongPasswords"));
        assert!(!PASSWORDS_SCRIPT.contains("origin:"));
        assert!(!PASSWORDS_SCRIPT.contains("console."));
    }
}
