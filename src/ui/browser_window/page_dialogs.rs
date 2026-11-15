//! JavaScript `alert()`, `confirm()` and `prompt()` as native sheets.
//!
//! WebKit asks the UI delegate to show these; without an answer `confirm()`
//! returns false and `prompt()` null at once, which silently breaks pages
//! (including wong's own bookmarks page). Each dialog names the site that
//! opened it, so a page cannot pretend to be wong or another site.

use block2::RcBlock;
use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2::runtime::Bool;
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSModalResponse, NSSecureTextField, NSStackView,
    NSTextField, NSUserInterfaceLayoutOrientation, NSWindow,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize, NSString};
use objc2_web_kit::WKFrameInfo;

use crate::localization::{Text, text};
use crate::ui::design::space;

const PROMPT_FIELD_WIDTH: f64 = 300.0;

/// `alert(message)`: one OK button.
pub fn show_alert(
    window: &NSWindow,
    frame: &WKFrameInfo,
    message: &NSString,
    done: RcBlock<dyn Fn()>,
    mtm: MainThreadMarker,
) {
    let alert = page_alert(frame, message, mtm);
    alert.addButtonWithTitle(&NSString::from_str(text(Text::DialogOK)));
    let completion = RcBlock::new(move |_response: NSModalResponse| done.call(()));
    alert.beginSheetModalForWindow_completionHandler(window, Some(&completion));
}

/// `confirm(message)`: OK answers true, Cancel false.
pub fn show_confirm(
    window: &NSWindow,
    frame: &WKFrameInfo,
    message: &NSString,
    done: RcBlock<dyn Fn(Bool)>,
    mtm: MainThreadMarker,
) {
    let alert = page_alert(frame, message, mtm);
    alert.addButtonWithTitle(&NSString::from_str(text(Text::DialogOK)));
    alert.addButtonWithTitle(&NSString::from_str(text(Text::DialogCancel)));
    let completion = RcBlock::new(move |response: NSModalResponse| {
        done.call((Bool::new(response == NSAlertFirstButtonReturn),))
    });
    alert.beginSheetModalForWindow_completionHandler(window, Some(&completion));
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
    let alert = page_alert(frame, message, mtm);
    alert.addButtonWithTitle(&NSString::from_str(text(Text::DialogOK)));
    alert.addButtonWithTitle(&NSString::from_str(text(Text::DialogCancel)));
    let field = NSTextField::initWithFrame(
        NSTextField::alloc(mtm),
        NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(PROMPT_FIELD_WIDTH, 24.0),
        ),
    );
    if let Some(default_text) = default_text {
        field.setStringValue(default_text);
    }
    alert.setAccessoryView(Some(&field));
    alert.window().setInitialFirstResponder(Some(&field));

    let completion = RcBlock::new(move |response: NSModalResponse| {
        if response == NSAlertFirstButtonReturn {
            let answer: Retained<NSString> = field.stringValue();
            done.call((Retained::as_ptr(&answer).cast_mut(),));
        } else {
            done.call((std::ptr::null_mut(),));
        }
    });
    alert.beginSheetModalForWindow_completionHandler(window, Some(&completion));
}

/// An alert whose title is the page's message and whose detail names the
/// site, e.g. "From example.com".
fn page_alert(frame: &WKFrameInfo, message: &NSString, mtm: MainThreadMarker) -> Retained<NSAlert> {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(message);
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
    alert.setInformativeText(&NSString::from_str(
        &text(Text::PageDialogFrom).replace("{site}", &origin),
    ));
    alert
}

/// The "Remember my decision for this site" box of a permission question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RememberChoice {
    /// Not offered: private windows and pages without a web origin.
    Unavailable,
    /// Offered, unticked (camera, microphone, location).
    Offered,
    /// Offered and already ticked (downloads: asked once per site unless
    /// the user unticks it).
    Ticked,
}

/// Asks whether a site may use the camera and/or microphone. `done`
/// receives the answer and whether to remember it; `can_remember` is false
/// in private windows, which never store answers.
pub fn show_permission_request(
    window: &NSWindow,
    question: &str,
    remember: RememberChoice,
    done: impl Fn(bool, bool) + 'static,
    mtm: MainThreadMarker,
) {
    let can_remember = remember != RememberChoice::Unavailable;
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(question));
    alert.addButtonWithTitle(&NSString::from_str(text(Text::PermissionAllow)));
    alert.addButtonWithTitle(&NSString::from_str(text(Text::PermissionDeny)));
    alert.setShowsSuppressionButton(can_remember);
    let suppression = alert.suppressionButton();
    if let Some(button) = &suppression {
        button.setTitle(&NSString::from_str(text(Text::PermissionRemember)));
        if remember == RememberChoice::Ticked {
            button.setState(objc2_app_kit::NSControlStateValueOn);
        }
    }
    let completion = RcBlock::new(move |response: NSModalResponse| {
        let remember = can_remember
            && suppression
                .as_ref()
                .is_some_and(|button| button.state() == objc2_app_kit::NSControlStateValueOn);
        done(response == NSAlertFirstButtonReturn, remember);
    });
    alert.beginSheetModalForWindow_completionHandler(window, Some(&completion));
}

/// What the login sheet shows.
pub struct LoginRequest {
    pub site: String,
    pub realm: Option<String>,
    pub failed_before: bool,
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
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(
        &text(Text::AuthTitle).replace("{site}", &request.site),
    ));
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
    alert.setInformativeText(&NSString::from_str(&details.join("\n")));
    alert.addButtonWithTitle(&NSString::from_str(text(Text::AuthLogIn)));
    alert.addButtonWithTitle(&NSString::from_str(text(Text::DialogCancel)));

    let frame = NSRect::new(
        NSPoint::new(0.0, 0.0),
        NSSize::new(PROMPT_FIELD_WIDTH, 24.0),
    );
    let user = NSTextField::initWithFrame(NSTextField::alloc(mtm), frame);
    user.setPlaceholderString(Some(&NSString::from_str(text(Text::AuthUser))));
    let password: Retained<NSSecureTextField> =
        NSSecureTextField::initWithFrame(NSSecureTextField::alloc(mtm), frame);
    password.setPlaceholderString(Some(&NSString::from_str(text(Text::AuthPassword))));
    let fields = NSStackView::new(mtm);
    fields.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    fields.setSpacing(space::SMALL);
    fields.addArrangedSubview(&user);
    fields.addArrangedSubview(&password);
    fields.setFrameSize(NSSize::new(PROMPT_FIELD_WIDTH, 56.0));
    alert.setAccessoryView(Some(&fields));
    alert.window().setInitialFirstResponder(Some(&user));

    let completion = RcBlock::new(move |response: NSModalResponse| {
        if response == NSAlertFirstButtonReturn {
            done(Some((
                user.stringValue().to_string(),
                password.stringValue().to_string(),
            )));
        } else {
            done(None);
        }
    });
    alert.beginSheetModalForWindow_completionHandler(window, Some(&completion));
}
