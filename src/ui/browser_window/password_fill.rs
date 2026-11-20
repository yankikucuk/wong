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
//!    (`model::passwords::matching`), or when it takes a new password: the
//!    menu then offers a generated one (`model::passwords::generator`);
//!    ⌘\ shows the same menu;
//! 4. a login form in the main frame, reported once after the page
//!    loaded, may be auto-filled, only under every rule of
//!    `model::passwords::auto_fill` (opt-in per login, never a prompt).
//!
//! Phase 3 (ADR 0049): a one-time-code field gets the code menu
//! (`code_fill`), under the same rules; a password fill the user chose
//! copies the login's code afterwards (decision 83's `FillGrant`).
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

use super::code_fill::CodeMenu;
use super::*;
use crate::model::passwords::auto_fill::{self, FormAction, Initiator, NavigationTrail};
use crate::model::passwords::field_menu::{
    Choice, FieldMenuState, GeneratorAction, GeneratorChoice,
};
use crate::model::passwords::frames::{FrameFacts, FrameVerdict, frame_verdict};
use crate::model::passwords::generator::{Generated, PlanNote, SiteRules};
use crate::model::passwords::login::{LoginMetadata, Place};
use crate::model::passwords::origin::Origin;
use crate::model::passwords::page_messages::{self, FieldRect, PageMessage};
use crate::model::passwords::save_offer::{Offer, Submission};
use crate::model::passwords::secret::Secret;
use crate::services::passwords;
use crate::services::passwords::CopyPermission;
use crate::ui::dialogs::password_dialogs::shown_username;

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
/// How long a generated password waits for its form to be sent before it
/// is forgotten (a sign-up form can take a while to fill in).
const GENERATED_LIFETIME: Duration = Duration::from_secs(30 * 60);

thread_local! {
    /// The one message handler every tab's configuration registers.
    static MESSAGES: OnceCell<Retained<PasswordMessages>> = const { OnceCell::new() };
    /// Loads wong itself decided on (`load_on_wongs_behalf`: the address
    /// field, a bookmark, a restored tab, the home page), by tab,
    /// destination origin and time, until their navigation is allowed.
    /// WebKit names the page on screen as the source frame of such a load
    /// too, so without this list a typed address would count as sent
    /// there by the previous site. Loads a page asked for (links opened in
    /// a new tab, pop-ups, link hints, held startup navigations) are never
    /// noted (security review M3).
    static OWN_LOADS: RefCell<Vec<OwnLoad>> = const { RefCell::new(Vec::new()) };
}

/// A load wong noted as its own.
struct OwnLoad {
    /// The tab's page key.
    page: usize,
    /// The destination's origin, compared with the allowed navigation's.
    origin: Option<Origin>,
    /// When it was noted, for [`OWN_LOAD_LIFETIME`].
    at: Instant,
}

/// How long a noted own load waits for its navigation to be allowed; a
/// note older than this is not trusted (a load that never came).
const OWN_LOAD_LIFETIME: Duration = Duration::from_secs(30);

/// Notes that wong itself decided to load `url` in `web_view`. Only for
/// `load_on_wongs_behalf`, never for a load a page asked for.
pub fn note_own_load(web_view: &WKWebView, url: &NSURL) {
    let origin = url
        .absoluteString()
        .and_then(|address| Origin::parse(&address.to_string()));
    let page = page_key(web_view);
    OWN_LOADS.with_borrow_mut(|loads| {
        // One note per tab; notes past their lifetime would be refused
        // anyway, and dropping them keeps loads that never came (or tabs
        // closed since) from piling up.
        loads.retain(|load| load.page != page && load.at.elapsed() < OWN_LOAD_LIFETIME);
        loads.push(OwnLoad {
            page,
            origin,
            at: Instant::now(),
        });
    });
}

/// Whether an allowed main-frame navigation of `web_view` to `origin` is
/// the load wong noted, recently; the note is used up either way.
fn take_own_load(web_view: &WKWebView, origin: Option<&Origin>) -> bool {
    OWN_LOADS.with_borrow_mut(|loads| {
        let key = page_key(web_view);
        let noted = loads
            .iter()
            .position(|load| load.page == key)
            .map(|position| loads.remove(position));
        noted.is_some_and(|load| {
            load.origin.as_ref() == origin && load.at.elapsed() < OWN_LOAD_LIFETIME
        })
    })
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

/// wong's own content world, where the form script runs and every call
/// into it goes; the page's scripts cannot reach it.
fn content_world(mtm: MainThreadMarker) -> Retained<WKContentWorld> {
    unsafe { WKContentWorld::worldWithName(&NSString::from_str(CONTENT_WORLD_NAME), mtm) }
}

/// A login form submitted in a tab, waiting for the bar's answer.
pub struct PendingOffer {
    /// The tab the form was sent in.
    page: usize,
    /// What was sent, with the typed password.
    submission: Submission,
    /// Where the tab browses: the container the login is saved for.
    place: Place,
    /// Save or update, as the rules decided.
    offer: Offer,
    /// When it was made, for [`OFFER_LIFETIME`].
    since: Instant,
}

/// The login field a tab reported focus in last: where ⌘\ fills.
pub struct FocusedField {
    /// The frame the field is in, as WebKit reported it.
    frame: Retained<WKFrameInfo>,
    /// That frame's origin when it reported.
    origin: Origin,
    /// Where the field is on the page.
    rect: Option<FieldRect>,
    /// The field's rules when it takes a new password.
    new_password: Option<SiteRules>,
    /// A one-time-code field: ⌘\ shows the code menu.
    code_field: bool,
    /// The field asks for a passkey (`autocomplete="webauthn"`).
    passkey: bool,
}

/// The generator's part of a field menu.
pub struct GeneratorOffer {
    /// The field's rules, kept for Generate Another.
    site: SiteRules,
    /// The password the menu shows; `None` when the site's limits allow
    /// none.
    generated: Option<Generated>,
    /// Whether a fill can lead to the save bar: never in a private window,
    /// which says so in the menu.
    saves: bool,
}

/// A password wong generated and filled, waiting for its form to be sent:
/// the capture with the same password shows the bar even on a "Never"
/// site (a pending offer; it is never saved without the bar).
pub struct GeneratedFill {
    /// The tab it was filled in.
    page: usize,
    /// The origin of the frame it was filled into.
    origin: Origin,
    /// The password, wiped as it drops.
    password: Secret,
    /// When it was filled, for [`GENERATED_LIFETIME`].
    since: Instant,
}

/// How a tab's current page was reached, for auto-fill
/// (`auto_fill::NavigationTrail`), and whether it was tried for it.
pub struct TabNavigation {
    /// Who asked for the next main-frame navigation, from the navigation
    /// policy, until the navigation starts.
    initiator: Initiator,
    /// The trail of the navigation under way, until it commits.
    provisional: Option<NavigationTrail>,
    /// The verdict of the page committed last: whether the tab is tainted
    /// (sticky until wong's own load, security review M1).
    tainted: bool,
    /// Whether the committed page was already tried for auto-fill.
    auto_fill_tried: bool,
}

impl Default for TabNavigation {
    /// A tab wong has seen nothing of: tainted, as a new tab is.
    fn default() -> TabNavigation {
        TabNavigation {
            initiator: Initiator::Unknown,
            provisional: None,
            tainted: auto_fill::NEW_TAB_TAINTED,
            auto_fill_tried: false,
        }
    }
}

/// The field menu on its way to the screen, and what its items fill.
pub struct MenuRequest {
    /// Set by `request_password_menu`; each item carries it, and only
    /// the current one fills (security review M2).
    pub(super) generation: u64,
    /// The tab the field is in.
    pub(super) web_view: Retained<WKWebView>,
    /// `None` fills the main frame (⌘\ before any field had focus).
    pub(super) frame: Option<Retained<WKFrameInfo>>,
    /// The origin the logins matched, checked again before a fill.
    pub(super) origin: Origin,
    /// Where the field is on the page, to open the menu under it.
    rect: Option<FieldRect>,
    /// The matching logins, one menu item each.
    pub(super) logins: Vec<LoginMetadata>,
    /// Set for a field that takes a new password.
    generator: Option<GeneratorOffer>,
    /// Set for a one-time-code field: the codes to offer instead of
    /// logins (phase 3).
    codes: Option<CodeMenu>,
    /// The field asks for a passkey: the menu says wong cannot answer.
    passkey: bool,
}

/// What the password state of a window keeps per tab.
#[derive(Default)]
pub struct PasswordState {
    /// The login the bar offers to save or update, if any.
    pub offer: Option<PendingOffer>,
    /// The login field each tab reported focus in last, by page key.
    pub focused: HashMap<usize, FocusedField>,
    /// The field menu on its way to the screen or open now.
    pub menu: Option<MenuRequest>,
    /// Generations, the menu's grace and the pause after a dismissal
    /// (`model::passwords::field_menu`).
    pub menu_state: FieldMenuState,
    /// The generated password waiting for its form to be sent.
    pub generated: Option<GeneratedFill>,
    /// How each tab's page was reached, by page key, for auto-fill.
    pub navigation: HashMap<usize, TabNavigation>,
}

/// The answer the bar was given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarAnswer {
    /// Save (or Update): the login is stored.
    Save,
    /// Never for this site: no offer again on its origin.
    Never,
    /// The close button: the offer is dropped, nothing is stored.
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
                let generated = self.take_generated_fill(web_view, &origin, &password);
                let submission = Submission {
                    origin,
                    username,
                    password,
                    action,
                    generated,
                };
                self.offer_to_save(web_view, submission);
            }
            PageMessage::LoginForm { action } => {
                self.consider_auto_fill(web_view, &frame, &origin, action.as_deref());
            }
            PageMessage::Focus {
                rect,
                open_menu,
                new_password,
                code_field,
                passkey,
            } => {
                let new_password = new_password.map(|rules| rules.site_rules());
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
                        new_password: new_password.clone(),
                        code_field,
                        passkey,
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
                let codes = code_field.then(|| CodeMenu::for_logins(&logins, &place));
                let generator = new_password.map(|site| generator_offer(site, &place));
                // A code field without a login on this site, like a login
                // field without one, opens nothing.
                if !logins.is_empty() || generator.is_some() {
                    self.request_password_menu(MenuRequest {
                        generation: 0,
                        web_view: web_view.retain(),
                        frame: Some(frame),
                        origin,
                        rect,
                        logins,
                        generator,
                        codes,
                        passkey,
                    });
                }
            }
        }
    }

    /// The origin of `frame` when the password manager may use it: an
    /// https frame that is the main frame or of the main frame's origin
    /// (`model::passwords::frames`). Facts from WebKit only.
    pub(super) fn usable_frame_origin(
        &self,
        web_view: &WKWebView,
        frame: &WKFrameInfo,
    ) -> Option<Origin> {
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
    pub(super) fn password_place(&self, web_view: &WKWebView) -> Option<Place> {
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
        let username = shown_username(&pending.submission.username);
        match pending.offer {
            Offer::Update(_) => bar.show(
                text(Text::PasswordBarUpdateTitle),
                &text(Text::PasswordBarUpdateDetail)
                    .replace("{username}", &username)
                    .replace("{host}", &host),
                Text::PasswordBarUpdate,
                false,
            ),
            _ => bar.show(
                &text(Text::PasswordBarSaveTitle).replace("{host}", &host),
                &text(Text::PasswordBarSaveDetail).replace("{username}", &username),
                Text::DialogSave,
                true,
            ),
        }
    }

    /// The bar's buttons.
    pub(super) fn answer_password_bar(&self, answer: BarAnswer) {
        let pending = self.ivars().passwords.borrow_mut().offer.take();
        // The bar's option: auto-fill the new login on its site (off unless
        // the user ticked it; only offered for a new login).
        let auto_fill = self
            .ivars()
            .password_bar
            .get()
            .is_some_and(|bar| bar.auto_fill_chosen());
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
                    .save(&pending.submission, &pending.place, auto_fill)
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

    /// Forgets what a closing tab left: its offer (hiding the bar), its
    /// focused field, its navigation trail, its pending generated password
    /// and its field menu request.
    pub(super) fn forget_password_state(&self, web_view: &WKWebView) {
        let key = page_key(web_view);
        let mut state = self.ivars().passwords.borrow_mut();
        state.focused.remove(&key);
        state.navigation.remove(&key);
        if state
            .generated
            .as_ref()
            .is_some_and(|generated| generated.page == key)
        {
            state.generated = None;
        }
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

    /// Edit > Fill Password (⌘\): the field menu at the login field that
    /// had focus last, or for the page itself when none did.
    pub(super) fn fill_password_command(&self) {
        let Some(web_view) = self.selected_web_view() else {
            return;
        };
        let focused = {
            let state = self.ivars().passwords.borrow();
            state.focused.get(&page_key(&web_view)).map(|field| {
                (
                    field.frame.clone(),
                    field.origin.clone(),
                    field.rect,
                    field.new_password.clone(),
                    (field.code_field, field.passkey),
                )
            })
        };
        let (frame, origin, rect, new_password, (code_field, passkey)) = match focused {
            // The field's frame must still be usable (the page may have
            // moved on since it reported).
            Some((frame, origin, rect, new_password, kind))
                if self.usable_frame_origin(&web_view, &frame).as_ref() == Some(&origin) =>
            {
                (Some(frame), origin, rect, new_password, kind)
            }
            _ => match top_origin(&web_view).filter(Origin::is_https) {
                Some(origin) => (None, origin, None, None, (false, false)),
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
        // ⌘\ in a code field offers its codes (ADR 0049).
        let codes = code_field.then(|| CodeMenu::for_logins(&logins, &place));
        let generator = new_password.map(|site| generator_offer(site, &place));
        self.request_password_menu(MenuRequest {
            generation: 0,
            web_view,
            frame,
            origin,
            rect,
            logins,
            generator,
            codes,
            passkey,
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
            .filter(|item| {
                item.action() == Some(sel!(fillChosenLogin:))
                    || item.action() == Some(sel!(generatorItemChosen:))
                    || item.action() == Some(sel!(codeItemChosen:))
            })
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
        // The codes' countdown runs while the menu is open.
        let countdown = super::code_fill::start_countdown(&items);
        let chosen = pop_up_over(&menu, &web_view, point);
        super::code_fill::end_countdown(countdown);
        if !chosen {
            // Dismissed: the page cannot push it back at once (M1). No item
            // of it can count any more, so the request goes too, and with it
            // a generated password it offered (wiped as it drops).
            let mut state = self.ivars().passwords.borrow_mut();
            state.menu_state.dismissed(Instant::now());
            state.menu = None;
        }
    }

    /// Whether `web_view` is on screen in this window: the selected tab
    /// or a pane of its split view.
    pub(super) fn web_view_is_shown(&self, web_view: &WKWebView) -> bool {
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
            manager.with_password_for_fill(&login.id.clone(), &reason, move |read| {
                if let Some((password, permission)) = read {
                    controller.send_login_to_frame(&request, &login, &password, permission);
                }
                // The password read for this fill is wiped here.
            });
        });
    }

    /// Sends one login to the frame it is for. The web view's current
    /// address must still have the matched origin, and the login must
    /// still match the tab's place; the frame's own origin is the
    /// snapshot of its last report, so the live check that the frame is
    /// still that site is the script's (`wongPasswordsFill`). Once the
    /// script answers that it filled, `permission` says how the login's
    /// code may be copied (decisions 83 and 84, `code_fill`).
    fn send_login_to_frame(
        &self,
        request: &MenuRequest,
        login: &LoginMetadata,
        password: &crate::model::passwords::secret::Secret,
        permission: CopyPermission,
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
        let id = login.id.clone();
        // A private window's fill is not written down anywhere (M4).
        let records_use = place.records_use();
        // The completion block may be called once; the permission (with a
        // grant in it) is moved out of it then, so it is never used twice.
        let permission = Cell::new(Some(permission));
        let controller = self.retain();
        let page = page_key(web_view);
        let filled_login = login.clone();
        call_form_script(
            web_view,
            "return wongPasswordsFill(expectedOrigin, expectedTop, username, password);",
            &script_arguments(&[
                ("expectedOrigin", &request.origin.serialized()),
                ("expectedTop", &top.serialized()),
                ("username", &login.username),
                ("password", password.expose()),
            ]),
            request.frame.as_deref(),
            move |answer| {
                let filled = answered_filled(answer);
                if filled {
                    crate::services::crash_journal::note("password filled");
                    if records_use {
                        passwords::with(|manager| manager.mark_used(&id));
                    }
                }
                if let Some(permission) = permission.take() {
                    controller.copy_code_after_fill(
                        page,
                        &filled_login,
                        &place,
                        filled,
                        permission,
                    );
                }
            },
        );
    }
}

impl BrowserWindowController {
    // MARK: The generator

    /// A generator item of the field menu was chosen; `encoded` is its
    /// `field_menu::GeneratorChoice`. The same rules as a login's choice:
    /// the current request, the tab on screen, after the grace.
    pub(super) fn choose_generator_item(&self, encoded: &str) {
        let Some(choice) = GeneratorChoice::decode(encoded) else {
            return;
        };
        let request = self.ivars().passwords.borrow_mut().menu.take();
        let Some(mut request) = request else {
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
        match choice.action {
            GeneratorAction::Another => {
                if let Some(offer) = request.generator.as_mut() {
                    offer.generated = passwords::with(|manager| manager.generate(&offer.site));
                }
                self.request_password_menu(request);
            }
            GeneratorAction::Use => self.send_generated_to_frame(request),
        }
    }

    /// Fills the generated password of `request` into the new-password
    /// fields of the field's form, under the same checks as a login's
    /// fill. Outside private windows it is remembered as a pending offer,
    /// so the bar appears when the form is sent.
    fn send_generated_to_frame(&self, request: MenuRequest) {
        let web_view = request.web_view.clone();
        let Some(generated) = request.generator.and_then(|offer| offer.generated) else {
            return;
        };
        let (Some(top), Some(frame)) = (top_origin(&web_view), request.frame.clone()) else {
            return;
        };
        let frame_still_matches =
            self.usable_frame_origin(&web_view, &frame).as_ref() == Some(&request.origin);
        let Some(place) = self.password_place(&web_view) else {
            return;
        };
        if !frame_still_matches || !self.holds_web_view(&web_view) {
            return;
        }
        let arguments = script_arguments(&[
            ("expectedOrigin", &request.origin.serialized()),
            ("expectedTop", &top.serialized()),
            ("password", generated.password.expose()),
        ]);
        if place != Place::Private {
            self.ivars().passwords.borrow_mut().generated = Some(GeneratedFill {
                page: page_key(&web_view),
                origin: request.origin.clone(),
                password: generated.password,
                since: Instant::now(),
            });
            self.schedule_generated_expiry();
        }
        let controller = self.retain();
        let page = page_key(&web_view);
        call_form_script(
            &web_view,
            "return wongPasswordsFillGenerated(expectedOrigin, expectedTop, password);",
            &arguments,
            Some(&frame),
            move |answer| {
                let answer = answer
                    .and_then(|object| object.downcast_ref::<NSString>())
                    .map(|answer| answer.to_string())
                    .unwrap_or_default();
                controller.generated_fill_finished(page, &answer);
            },
        );
    }

    /// The script's answer to a generated fill in tab `page`. Anything but
    /// "filled" drops the pending offer; a password the field's own
    /// pattern refuses is said in a dialog.
    fn generated_fill_finished(&self, page: usize, answer: &str) {
        if answer == FILLED {
            crate::services::crash_journal::note("generated password filled");
            return;
        }
        let mut state = self.ivars().passwords.borrow_mut();
        if state
            .generated
            .as_ref()
            .is_some_and(|generated| generated.page == page)
        {
            state.generated = None;
        }
        drop(state);
        if answer == "pattern" {
            crate::ui::dialogs::password_dialogs::tell(
                Text::PasswordGeneratorRefusedTitle,
                text(Text::PasswordGeneratorRefused),
                self.mtm(),
            );
        }
    }

    /// Drops the pending generated password once its lifetime has passed,
    /// whether or not its form was sent: a timer in the common run loop
    /// modes, so it also fires while a menu or a dialog is open.
    fn schedule_generated_expiry(&self) {
        // A weak reference: the timer does not keep a closed window's
        // controller alive for half an hour.
        let controller = objc2::rc::Weak::from_retained(&self.retain());
        let expire = block2::RcBlock::new(
            move |_timer: std::ptr::NonNull<objc2_foundation::NSTimer>| {
                if let Some(controller) = controller.load() {
                    controller.expire_generated_password();
                }
            },
        );
        // SAFETY: a one-shot timer on the main run loop, where the window
        // controller lives.
        unsafe {
            let timer = objc2_foundation::NSTimer::timerWithTimeInterval_repeats_block(
                GENERATED_LIFETIME.as_secs_f64() + 1.0,
                false,
                &expire,
            );
            objc2_foundation::NSRunLoop::mainRunLoop()
                .addTimer_forMode(&timer, objc2_foundation::NSRunLoopCommonModes);
        }
    }

    /// Drops the pending generated password (wiped as it drops) when it is
    /// older than [`GENERATED_LIFETIME`].
    fn expire_generated_password(&self) {
        let mut state = self.ivars().passwords.borrow_mut();
        state
            .generated
            .take_if(|generated| generated.since.elapsed() >= GENERATED_LIFETIME);
    }

    /// Whether `password`, just captured in `web_view` on `origin`, is the
    /// one wong generated and filled there. The pending offer is used up
    /// by the tab's next capture either way.
    fn take_generated_fill(
        &self,
        web_view: &WKWebView,
        origin: &Origin,
        password: &Secret,
    ) -> bool {
        let mut state = self.ivars().passwords.borrow_mut();
        let key = page_key(web_view);
        let Some(generated) = state.generated.take_if(|generated| generated.page == key) else {
            return false;
        };
        generated.origin == *origin
            && generated.since.elapsed() < GENERATED_LIFETIME
            && generated.password.same_as(password)
    }

    // MARK: Auto-fill

    /// The navigation policy for a main-frame request of `web_view`: which
    /// page asked for it (`WKNavigationAction.sourceFrame`), kept until
    /// the navigation starts. wong's own loads have no such page.
    pub(super) fn note_password_navigation(
        &self,
        web_view: &WKWebView,
        action: &WKNavigationAction,
        policy: WKNavigationActionPolicy,
    ) {
        let for_main_frame =
            unsafe { action.targetFrame() }.is_some_and(|frame| unsafe { frame.isMainFrame() });
        // A navigation held or cancelled does not start; an own load held
        // until blocking is ready keeps its note for when it is sent.
        if !for_main_frame || policy != WKNavigationActionPolicy::Allow {
            return;
        }
        let destination = unsafe { action.request() }
            .URL()
            .and_then(|url| url.absoluteString())
            .and_then(|address| Origin::parse(&address.to_string()));
        // wong's own load has no page behind it, whatever WebKit names as
        // the source frame (the page that was on screen). Without a source
        // frame with a real origin, the starter is unknown.
        let initiator = if take_own_load(web_view, destination.as_ref()) {
            Initiator::Own
        } else {
            unsafe { action.sourceFrame() }
                .and_then(|frame| frame_origin(&frame))
                .map_or(Initiator::Unknown, Initiator::Page)
        };
        #[cfg(debug_assertions)]
        eprintln!(
            "wong auto-fill trail: navigation type {}, started by {}",
            unsafe { action.navigationType() }.0,
            match &initiator {
                Initiator::Own => "wong",
                Initiator::Page(_) => "a page",
                Initiator::Unknown => "nobody known",
            }
        );
        self.ivars()
            .passwords
            .borrow_mut()
            .navigation
            .entry(page_key(web_view))
            .or_default()
            .initiator = initiator;
    }

    /// The main frame of `web_view` started a provisional navigation.
    pub(super) fn password_navigation_started(&self, web_view: &WKWebView) {
        let address = current_address(web_view);
        let mut state = self.ivars().passwords.borrow_mut();
        let navigation = state.navigation.entry(page_key(web_view)).or_default();
        let initiator = std::mem::take(&mut navigation.initiator);
        navigation.provisional = Some(NavigationTrail::started(address.as_deref(), initiator));
    }

    /// The server redirected `web_view`'s provisional navigation.
    pub(super) fn password_navigation_redirected(&self, web_view: &WKWebView) {
        let address = current_address(web_view);
        let mut state = self.ivars().passwords.borrow_mut();
        if let Some(trail) = state
            .navigation
            .get_mut(&page_key(web_view))
            .and_then(|navigation| navigation.provisional.as_mut())
        {
            trail.redirected(address.as_deref());
        }
    }

    /// `web_view`'s navigation committed: the tab's taint follows from it
    /// and the taint before (`NavigationTrail::tainted`; a commit wong did
    /// not see start taints), and the page may be tried for auto-fill once.
    pub(super) fn password_navigation_committed(&self, web_view: &WKWebView) {
        let page = top_origin(web_view);
        let mut state = self.ivars().passwords.borrow_mut();
        let navigation = state.navigation.entry(page_key(web_view)).or_default();
        navigation.tainted = navigation
            .provisional
            .take()
            .is_none_or(|trail| trail.tainted(page.as_ref(), navigation.tainted));
        navigation.auto_fill_tried = false;
    }

    /// The main frame of `web_view` reported a login form posting to
    /// `action`: fills the one opted-in login when `auto_fill::decide`
    /// allows, without ever asking for the lock.
    fn consider_auto_fill(
        &self,
        web_view: &WKWebView,
        frame: &WKFrameInfo,
        origin: &Origin,
        action: Option<&str>,
    ) {
        let is_main_frame = unsafe { frame.isMainFrame() };
        let place = self.password_place(web_view);
        let tab_shown = self.web_view_is_shown(web_view);
        let form_action = FormAction::from_report(action);
        let key = page_key(web_view);
        let (tainted, already_tried) = {
            let state = self.ivars().passwords.borrow();
            let navigation = state.navigation.get(&key);
            (
                navigation.map_or(auto_fill::NEW_TAB_TAINTED, |navigation| navigation.tainted),
                navigation.is_some_and(|navigation| navigation.auto_fill_tried),
            )
        };
        let (logins, unlocked) =
            passwords::with(|manager| (manager.logins(), manager.is_unlocked()));
        let decision = auto_fill::decide(&auto_fill::Facts {
            place: place.as_ref(),
            is_main_frame,
            page: Some(origin),
            tab_shown,
            already_tried,
            tainted,
            form_action: &form_action,
            logins: &logins,
            unlocked,
        });
        // Debug builds say why nothing was filled (a reason, never a site,
        // a name or a password), so a test run can tell the rules apart.
        #[cfg(debug_assertions)]
        if let auto_fill::Decision::Skip(reason) = &decision {
            eprintln!("wong auto-fill skipped: {reason:?}");
        }
        if is_main_frame {
            // One try per navigation, whatever came of it.
            self.ivars()
                .passwords
                .borrow_mut()
                .navigation
                .entry(key)
                .or_default()
                .auto_fill_tried = true;
        }
        let auto_fill::Decision::Fill(id) = decision else {
            return;
        };
        let Some(login) = logins.into_iter().find(|login| login.id == id) else {
            return;
        };
        // Read only when already unlocked: never a prompt on page load.
        let Some(password) = passwords::with(|manager| manager.password_if_unlocked(&login.id))
        else {
            return;
        };
        self.send_auto_fill(web_view, origin, &login, &password, place.as_ref());
    }

    /// Calls the script's auto-fill in the main frame of `web_view`, with
    /// the values as arguments.
    fn send_auto_fill(
        &self,
        web_view: &WKWebView,
        origin: &Origin,
        login: &LoginMetadata,
        password: &Secret,
        place: Option<&Place>,
    ) {
        let id = login.id.clone();
        let records_use = place.is_some_and(Place::records_use);
        call_form_script(
            web_view,
            "return wongPasswordsAutoFill(expectedOrigin, username, password);",
            &script_arguments(&[
                ("expectedOrigin", &origin.serialized()),
                ("username", &login.username),
                ("password", password.expose()),
            ]),
            None,
            move |answer| {
                if answered_filled(answer) {
                    crate::services::crash_journal::note("password auto-filled");
                    if records_use {
                        passwords::with(|manager| manager.mark_used(&id));
                    }
                }
            },
        );
    }
}

/// The address `web_view` shows now (during a provisional navigation, the
/// one it is loading).
fn current_address(web_view: &WKWebView) -> Option<String> {
    unsafe { web_view.URL() }
        .and_then(|url| url.absoluteString())
        .map(|address| address.to_string())
}

/// A frame's origin from WebKit's facts, when it has a real one (an
/// opaque or blank document has none).
fn frame_origin(frame: &WKFrameInfo) -> Option<Origin> {
    let security = unsafe { frame.securityOrigin() };
    let host = unsafe { security.host() }.to_string();
    if host.is_empty() {
        return None;
    }
    let port = u16::try_from(unsafe { security.port() }).unwrap_or(u16::MAX);
    Origin::from_parts(
        &unsafe { security.protocol() }.to_string(),
        &host,
        Some(port),
    )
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

/// The arguments of a call into the form script. The values travel as
/// arguments, never as script text, so no escaping mistake can turn a
/// password into code (ADR 0048, "Not chosen").
pub(super) fn script_arguments(
    pairs: &[(&str, &str)],
) -> Retained<NSDictionary<NSString, AnyObject>> {
    let keys: Vec<Retained<NSString>> = pairs
        .iter()
        .map(|(key, _)| NSString::from_str(key))
        .collect();
    let values: Vec<Retained<NSString>> = pairs
        .iter()
        .map(|(_, value)| NSString::from_str(value))
        .collect();
    let key_refs: Vec<&NSString> = keys.iter().map(|key| &**key).collect();
    let value_refs: Vec<&AnyObject> = values.iter().map(|value| value.as_ref()).collect();
    NSDictionary::from_slices(&key_refs, &value_refs)
}

/// Runs `body` in `frame` of `web_view` (the main frame for `None`), in
/// wong's content world only, with `arguments` (`script_arguments`), and
/// hands the script's answer to `answered` on the main thread.
pub(super) fn call_form_script(
    web_view: &WKWebView,
    body: &str,
    arguments: &NSDictionary<NSString, AnyObject>,
    frame: Option<&WKFrameInfo>,
    answered: impl Fn(Option<&AnyObject>) + 'static,
) {
    let completion = block2::RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
        // SAFETY: WebKit passes a valid object or null.
        answered(unsafe { result.as_ref() });
    });
    let world = content_world(MainThreadMarker::from(web_view));
    // SAFETY: the script is wong's own text; the values are arguments.
    unsafe {
        web_view.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
            &NSString::from_str(body),
            Some(arguments),
            frame,
            &world,
            Some(&completion),
        );
    }
}

/// Whether a fill's answer from the script says it filled.
pub(super) fn answered_filled(answer: Option<&AnyObject>) -> bool {
    answer
        .and_then(|object| object.downcast_ref::<NSString>())
        .is_some_and(|answer| answer.to_string() == FILLED)
}

/// The origin of the address `web_view` shows, if it has one.
pub(super) fn top_origin(web_view: &WKWebView) -> Option<Origin> {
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
    if request.passkey {
        items.push(disabled_item(text(Text::PasskeyMenuNote), mtm));
        items.push(NSMenuItem::separatorItem(mtm));
    }
    if let Some(codes) = &request.codes {
        items.extend(super::code_fill::code_items(request, codes, target, mtm));
        items.push(NSMenuItem::separatorItem(mtm));
        items.push(manage_item(target, mtm));
        return items;
    }
    if let Some(generator) = &request.generator {
        items.extend(generator_items(request.generation, generator, target, mtm));
        if !request.logins.is_empty() {
            items.push(NSMenuItem::separatorItem(mtm));
        }
    }
    if request.logins.is_empty() && request.generator.is_none() {
        items.push(disabled_item(
            &text(Text::PasswordMenuNone).replace("{host}", &request.origin.display_host()),
            mtm,
        ));
    }
    for login in &request.logins {
        let name = shown_username(&login.username);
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

/// The generator's items: the password to use, with its strength, what
/// the user should know about it, and Generate Another.
fn generator_items(
    generation: u64,
    offer: &GeneratorOffer,
    target: &BrowserWindowController,
    mtm: MainThreadMarker,
) -> Vec<Retained<NSMenuItem>> {
    let Some(generated) = &offer.generated else {
        return vec![disabled_item(text(Text::PasswordGeneratorUnavailable), mtm)];
    };
    let item = |title: &str, action: GeneratorAction, symbol: &str| {
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(title),
                Some(sel!(generatorItemChosen:)),
                &NSString::new(),
            )
        };
        unsafe { item.setTarget(Some(target)) };
        let choice = GeneratorChoice { generation, action };
        unsafe { item.setRepresentedObject(Some(&NSString::from_str(&choice.encode()))) };
        item.setImage(Some(&controls::symbol_image(
            symbol,
            design::symbol_size::SMALL,
            Weight::Regular,
            None,
        )));
        item
    };
    let use_item = item(
        text(Text::PasswordGeneratorUse),
        GeneratorAction::Use,
        "key.viewfinder",
    );
    // The password itself, and how strong it is, under the title.
    let subtitle = text(Text::PasswordGeneratorStrength)
        .replace("{password}", generated.password.expose())
        .replace("{bits}", &format!("{:.0}", generated.bits.floor()));
    use_item.setSubtitle(Some(&NSString::from_str(&subtitle)));
    let mut items = vec![use_item];
    match generated.note {
        Some(PlanNote::Weak(length)) => items.push(disabled_item(
            &text(Text::PasswordGeneratorShortened).replace("{count}", &length.to_string()),
            mtm,
        )),
        Some(PlanNote::RulesIgnored) => items.push(disabled_item(
            text(Text::PasswordGeneratorRulesIgnored),
            mtm,
        )),
        None => {}
    }
    if !offer.saves {
        items.push(disabled_item(text(Text::PasswordGeneratorPrivate), mtm));
    }
    items.push(item(
        text(Text::PasswordGeneratorAnother),
        GeneratorAction::Another,
        "arrow.clockwise",
    ));
    items
}

/// The generator's part of a menu for a field with `site` rules in
/// `place`: a password made now (no unlock, it reveals nothing).
fn generator_offer(site: SiteRules, place: &Place) -> GeneratorOffer {
    let generated = passwords::with(|manager| manager.generate(&site));
    GeneratorOffer {
        site,
        generated,
        saves: *place != Place::Private,
    }
}

/// A menu line that says something and cannot be chosen.
pub(super) fn disabled_item(title: &str, mtm: MainThreadMarker) -> Retained<NSMenuItem> {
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

/// Manage Passwords…, at the end of every field menu: opens Settings'
/// passwords pane.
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
    fn the_script_reads_forms_through_prototype_getters_only() {
        // A page can clobber a form's properties with named fields
        // (security review L3); the script never reads them on the form.
        for clobberable in [
            "form.action",
            "form.elements",
            "form.getAttribute",
            "form.addEventListener",
        ] {
            assert!(!PASSWORDS_SCRIPT.contains(clobberable), "{clobberable}");
        }
        assert!(PASSWORDS_SCRIPT.contains("HTMLFormElement.prototype, \"action\")"));
        assert!(PASSWORDS_SCRIPT.contains("HTMLFormElement.prototype, \"elements\")"));
    }

    #[test]
    fn the_visibility_walk_reads_ancestors_through_prototype_getters_only() {
        // Every ancestor may be a form, whose named controls shadow these
        // properties, so the walk never reads them on the node itself.
        for clobberable in [
            "node.getAttribute",
            "node.hidden",
            "node.inert",
            "node.parentElement",
            "node.nodeType",
        ] {
            assert!(!PASSWORDS_SCRIPT.contains(clobberable), "{clobberable}");
        }
        for captured in [
            "prototypeGetter(Node.prototype, \"parentElement\")",
            "prototypeGetter(HTMLElement.prototype, \"hidden\")",
            "prototypeGetter(HTMLElement.prototype, \"inert\")",
        ] {
            assert!(PASSWORDS_SCRIPT.contains(captured), "{captured}");
        }
    }

    #[test]
    fn the_scale_check_has_its_own_minimum() {
        assert!(PASSWORDS_SCRIPT.contains("const MINIMUM_SCALE = 0.1;"));
        assert!(PASSWORDS_SCRIPT.contains("element.offsetWidth * MINIMUM_SCALE"));
        assert!(!PASSWORDS_SCRIPT.contains("offsetWidth * MINIMUM_OPACITY"));
    }

    #[test]
    fn the_script_posts_only_to_its_own_channel_and_never_names_an_origin() {
        assert!(PASSWORDS_SCRIPT.contains("messageHandlers.wongPasswords"));
        assert!(!PASSWORDS_SCRIPT.contains("origin:"));
        assert!(!PASSWORDS_SCRIPT.contains("console."));
    }
}
