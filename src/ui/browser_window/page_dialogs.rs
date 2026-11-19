//! JavaScript `alert()`, `confirm()` and `prompt()` as sheets of wong's own
//! dialog window (`design::dialog_window`).
//!
//! WebKit asks the UI delegate to show these; without an answer `confirm()`
//! returns false and `prompt()` null at once, which silently breaks pages
//! (including wong's own bookmarks page). Each dialog names the site that
//! opened it, so a page cannot pretend to be wong or another site.

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::Bool;
use objc2_app_kit::{NSSecureTextField, NSStackView, NSUserInterfaceLayoutOrientation, NSWindow};
use objc2_foundation::{MainThreadMarker, NSSize, NSString};
use objc2_web_kit::WKFrameInfo;

use crate::localization::{Text, text};
use crate::ui::design::dialog_window::{Answer, Dialog, DialogIcon};
use crate::ui::design::{dialog, space};

/// Width of the text fields in `prompt()` and the login sheet.
const PROMPT_FIELD_WIDTH: f64 = 300.0;

/// `alert(message)`: one OK button.
pub fn show_alert(
    window: &NSWindow,
    frame: &WKFrameInfo,
    message: &NSString,
    done: RcBlock<dyn Fn()>,
    mtm: MainThreadMarker,
) {
    page_dialog(frame, message)
        .confirm(text(Text::DialogOK))
        .begin_sheet(window, move |_answer| done.call(()), mtm);
}

/// `confirm(message)`: OK answers true, Cancel false.
pub fn show_confirm(
    window: &NSWindow,
    frame: &WKFrameInfo,
    message: &NSString,
    done: RcBlock<dyn Fn(Bool)>,
    mtm: MainThreadMarker,
) {
    page_dialog(frame, message)
        .confirm(text(Text::DialogOK))
        .cancel()
        .begin_sheet(
            window,
            move |answer| done.call((Bool::new(answer.is_confirmed()),)),
            mtm,
        );
}

/// `prompt(message, default)`: OK answers the typed text, Cancel null.
pub fn show_prompt(
    window: &NSWindow,
    frame: &WKFrameInfo,
    message: &NSString,
    default_text: Option<&NSString>,
    done: RcBlock<dyn Fn(*mut NSString)>,
    mtm: MainThreadMarker,
) {
    let answer = dialog::text_field(
        &default_text
            .map(|text| text.to_string())
            .unwrap_or_default(),
        None,
        PROMPT_FIELD_WIDTH,
        mtm,
    );
    let field = answer.input;
    let reply = field.clone();
    let completion = move |answer: Answer| {
        if answer.is_confirmed() {
            let typed: Retained<NSString> = reply.stringValue();
            done.call((Retained::as_ptr(&typed).cast_mut(),));
        } else {
            done.call((std::ptr::null_mut(),));
        }
    };
    page_dialog(frame, message)
        .accessory(&answer.surface)
        .focus(&field)
        .confirm(text(Text::DialogOK))
        .cancel()
        .begin_sheet(window, completion, mtm);
}

/// A dialog whose title is the page's message and whose message names the
/// site, e.g. "From example.com", under a globe rather than wong's own
/// icon, so a page cannot pass its words off as wong's.
fn page_dialog(frame: &WKFrameInfo, message: &NSString) -> Dialog {
    let origin = unsafe { frame.request() }
        .URL()
        .map(|url| {
            let scheme = url
                .scheme()
                .map(|scheme| scheme.to_string())
                .unwrap_or_default();
            let host = url.host().map(|host| host.to_string()).unwrap_or_default();
            if scheme == crate::services::internal_pages::SCHEME {
                format!("{scheme}://{host}")
            } else {
                host
            }
        })
        .unwrap_or_default();
    Dialog::new(&message.to_string())
        .icon(DialogIcon::Symbol("globe"))
        .message(&text(Text::PageDialogFrom).replace("{site}", &origin))
}

/// The "Remember my decision for this site" switch of a permission
/// question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RememberChoice {
    /// Not offered: private windows and pages without a web origin.
    Unavailable,
    /// Offered, off (camera, microphone, location).
    Offered,
    /// Offered and already on (downloads: asked once per site unless the
    /// user switches it off).
    Ticked,
}

/// Asks whether a site may use something (camera, microphone, location,
/// downloads). `done` receives the answer and whether to remember it,
/// which is never true when `remember` is `Unavailable`.
///
/// "Remember" is the redesign's switch in the dialog's accessory view,
/// like the choices of the other dialogs.
pub fn show_permission_request(
    window: &NSWindow,
    question: &str,
    remember: RememberChoice,
    done: impl Fn(bool, bool) + 'static,
    mtm: MainThreadMarker,
) {
    let mut dialog = Dialog::new(question)
        .icon(DialogIcon::Symbol("hand.raised.fill"))
        .confirm(text(Text::PermissionAllow))
        .dismiss(text(Text::PermissionDeny));
    let remember_switch = if remember == RememberChoice::Unavailable {
        None
    } else {
        let (row, switch) = dialog::switch_row(
            text(Text::PermissionRemember),
            remember == RememberChoice::Ticked,
            mtm,
        );
        row.setFrameSize(row.fittingSize());
        dialog = dialog.accessory(&row);
        Some(switch)
    };
    let completion = move |answer: Answer| {
        let remember = remember_switch
            .as_ref()
            .is_some_and(|switch| switch.state() == objc2_app_kit::NSControlStateValueOn);
        done(answer.is_confirmed(), remember);
    };
    dialog.begin_sheet(window, completion, mtm);
}

/// What the login sheet shows.
pub struct LoginRequest {
    /// The host asking, named in the title.
    pub site: String,
    /// The protection space's realm, as the server named it.
    pub realm: Option<String>,
    /// Whether a password for this challenge was refused already.
    pub failed_before: bool,
    /// Whether the password would be sent without encryption.
    pub insecure: bool,
}

/// Asks for a user name and password for a site that requires HTTP
/// authentication. `done` gets `Some((user, password))`, or `None` when
/// the user cancels.
pub fn show_login(
    window: &NSWindow,
    request: &LoginRequest,
    done: impl Fn(Option<(String, String)>) + 'static,
    mtm: MainThreadMarker,
) {
    let mut details = Vec::new();
    if let Some(realm) = request
        .realm
        .as_deref()
        .filter(|realm| !realm.trim().is_empty())
    {
        details.push(text(Text::AuthRealm).replace("{realm}", realm));
    }
    if request.failed_before {
        details.push(text(Text::AuthRetry).to_string());
    }
    if request.insecure {
        details.push(text(Text::AuthInsecure).to_string());
    }

    let user_field = dialog::text_field("", Some(text(Text::AuthUser)), PROMPT_FIELD_WIDTH, mtm);
    let user = user_field.input;
    let password_field =
        dialog::secure_field(Some(text(Text::AuthPassword)), PROMPT_FIELD_WIDTH, mtm);
    let password: Retained<NSSecureTextField> = password_field.input;
    let fields = NSStackView::new(mtm);
    fields.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    fields.setSpacing(space::SMALL);
    fields.addArrangedSubview(&user_field.surface);
    fields.addArrangedSubview(&password_field.surface);
    fields.setFrameSize(NSSize::new(
        PROMPT_FIELD_WIDTH,
        2.0 * dialog::FIELD_HEIGHT + space::SMALL,
    ));
    let dialog = Dialog::new(&text(Text::AuthTitle).replace("{site}", &request.site))
        .icon(DialogIcon::Symbol("person.badge.key.fill"))
        .message(&details.join("\n"))
        .accessory(&fields)
        .focus(&user)
        .confirm(text(Text::AuthLogIn))
        .cancel();

    let completion = move |answer: Answer| {
        if answer.is_confirmed() {
            done(Some((
                user.stringValue().to_string(),
                password.stringValue().to_string(),
            )));
        } else {
            done(None);
        }
    };
    dialog.begin_sheet(window, completion, mtm);
}
