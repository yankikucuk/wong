//! What a tab's page or a navigation is, read off WebKit's objects: the
//! tab's title, its site and origin, whether a response is a download,
//! which kind of click started a navigation. Free functions with no window
//! state, shared by the delegate methods in `mod.rs` and the topic files.

use super::*;

/// The page title, the address while the title is empty, or "New Tab".
pub(super) fn tab_title(web_view: &WKWebView) -> String {
    let title = unsafe { web_view.title() }
        .map(|title| title.to_string())
        .filter(|title| !title.trim().is_empty());
    // A site's host, or a local file's name (JSON and images have no
    // title of their own).
    let address = || {
        let url = unsafe { web_view.URL() }?;
        if url.isFileURL() {
            return url
                .absoluteString()
                .map(|address| address_input::display_form(&address.to_string()));
        }
        url.host().map(|host| host.to_string())
    };
    // A tab waiting for protection is named after the site it will open.
    let waiting_for = || {
        BrowserWindowController::held_address(web_view)
            .and_then(|address| NSURL::URLWithString(&NSString::from_str(&address)))
            .and_then(|url| url.host())
            .map(|host| host.to_string())
    };
    title
        .or_else(address)
        .or_else(waiting_for)
        .unwrap_or_else(|| text(Text::NewTabTitle).to_string())
}

/// A response becomes a download when the tab cannot display its type or
/// the server asks for it to be saved (`Content-Disposition: attachment`).
pub(super) fn should_download(
    response: &WKNavigationResponse,
    url_response: &objc2_foundation::NSURLResponse,
) -> bool {
    if !unsafe { response.canShowMIMEType() } {
        return true;
    }
    url_response
        .downcast_ref::<objc2_foundation::NSHTTPURLResponse>()
        .and_then(|http| http.valueForHTTPHeaderField(&NSString::from_str("Content-Disposition")))
        .is_some_and(|value| {
            value
                .to_string()
                .trim_start()
                .to_ascii_lowercase()
                .starts_with("attachment")
        })
}

/// The URL response inside a navigation response, or `None` when WebKit
/// passes none. Apple's header and the objc2 binding declare it never nil,
/// so the generated getter panics on nil; WebKit did pass nil once and the
/// panic aborted the app (crash of build 212, 2026-11-18). Asking through
/// `msg_send!` with an optional result turns that case into `None`.
pub(super) fn url_response_of(
    response: &WKNavigationResponse,
) -> Option<Retained<objc2_foundation::NSURLResponse>> {
    unsafe { msg_send![response, response] }
}

/// Identifies a tab's web view in per-tab sets; valid while the tab is open.
pub(super) fn page_key(web_view: &WKWebView) -> usize {
    web_view as *const WKWebView as usize
}

/// WebKit passes `WKNSURLAuthenticationChallenge`, an `NSProxy`-based
/// wrapper that forwards every message to a real challenge. objc2's debug
/// message checks only see methods the receiving class itself implements,
/// so they reject the forwarded ones. Asking the wrapper for its forwarding
/// target (a method it does implement) gives the real object, on which
/// typed calls work in every build.
pub(super) fn unwrap_forwarding_proxy(
    challenge: &NSURLAuthenticationChallenge,
) -> Retained<NSURLAuthenticationChallenge> {
    let implements_directly = challenge
        .class()
        .instance_method(sel!(protectionSpace))
        .is_some();
    let forwarding_target = sel!(forwardingTargetForSelector:);
    if !implements_directly
        && challenge
            .class()
            .instance_method(forwarding_target)
            .is_some()
    {
        let target: Option<Retained<NSURLAuthenticationChallenge>> =
            unsafe { msg_send![challenge, forwardingTargetForSelector: sel!(protectionSpace)] };
        if let Some(target) = target {
            return target;
        }
    }
    challenge.retain()
}

/// The page's address when it is a website (http or https); `None` for
/// empty tabs and internal pages.
pub(super) fn web_page_url(web_view: &WKWebView) -> Option<String> {
    let url = unsafe { web_view.URL() }?;
    let scheme = url.scheme()?.to_string().to_ascii_lowercase();
    if !matches!(scheme.as_str(), "http" | "https") {
        return None;
    }
    url.absoluteString().map(|url| url.to_string())
}

/// The protection settings key of the page a tab shows.
pub(super) fn site_of(web_view: &WKWebView) -> Option<String> {
    let host = unsafe { web_view.URL() }?.host()?.to_string();
    Some(content_blocking::site_key(&host))
}

/// The origin of the tab's page as permission answers are kept for it
/// (`site_permissions::origin`); `None` for local files and wong's pages.
pub(super) fn origin_of(web_view: &WKWebView) -> Option<String> {
    let url = unsafe { web_view.URL() }?;
    origin_of_url(&url)
}

/// The origin of `url` as permission answers are kept for it.
pub(super) fn origin_of_url(url: &NSURL) -> Option<String> {
    let port = url
        .port()
        .and_then(|port| u16::try_from(port.integerValue()).ok());
    site_permissions::origin(&url.scheme()?.to_string(), &url.host()?.to_string(), port)
}

/// Whether `web_view`'s page is on www.youtube.com or m.youtube.com, the
/// hosts of the "YouTube ads" script.
pub(super) fn shows_youtube(web_view: &WKWebView) -> bool {
    unsafe { web_view.URL() }
        .and_then(|url| url.host())
        .is_some_and(|host| content_blocking::youtube_ads::is_youtube_host(&host.to_string()))
}

/// A navigation of the tab's top-level page (not an iframe).
pub(super) fn is_main_frame_navigation(action: &WKNavigationAction) -> bool {
    unsafe { action.targetFrame() }.is_some_and(|frame| unsafe { frame.isMainFrame() })
}

/// ⌥-click on a link (Zen's Glance trigger; see `glance`).
pub(super) fn opens_glance(action: &WKNavigationAction) -> bool {
    let is_link = unsafe { action.navigationType() } == WKNavigationType::LinkActivated;
    let flags = unsafe { action.modifierFlags() };
    is_link
        && flags.contains(objc2_app_kit::NSEventModifierFlags::Option)
        && !flags.contains(objc2_app_kit::NSEventModifierFlags::Command)
}

/// ⌘-click or middle-click on a link.
pub(super) fn opens_in_background_tab(action: &WKNavigationAction) -> bool {
    let is_link = unsafe { action.navigationType() } == WKNavigationType::LinkActivated;
    let command_held =
        unsafe { action.modifierFlags() }.contains(objc2_app_kit::NSEventModifierFlags::Command);
    let middle_button = unsafe { action.buttonNumber() } == MIDDLE_MOUSE_BUTTON;
    is_link && (command_held || middle_button)
}
