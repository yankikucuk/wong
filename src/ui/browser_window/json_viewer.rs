//! The JSON viewer (decision 48): JSON pages and files are shown as a
//! readable tree, with a switch back to the raw text. Settings > Websites
//! turns it off.
//!
//! The work is done by `assets/json_viewer.js`, which runs in its own
//! content world after each main-frame document loads. When the document
//! is JSON it asks wong (through the `wongJson` message) whether the viewer
//! is on and for its labels in the interface language, so a change in
//! Settings applies from the next page load without touching open tabs.

use block2::DynBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{MainThreadOnly, define_class, msg_send};
use objc2_foundation::{MainThreadMarker, NSDictionary, NSNumber, NSString};
use objc2_web_kit::{
    WKContentWorld, WKScriptMessage, WKScriptMessageHandlerWithReply, WKUserContentController,
    WKUserScript, WKUserScriptInjectionTime, WKWebViewConfiguration,
};

use crate::localization::{Text, text};
use crate::services::settings;

const JSON_VIEWER_SCRIPT: &str = include_str!("assets/json_viewer.js");
/// The message the script sends to learn whether to run.
const MESSAGE_HANDLER_NAME: &str = "wongJson";
/// Separate from the page and from wong's other scripts.
const CONTENT_WORLD_NAME: &str = "wong-json-viewer";

define_class!(
    /// Answers the viewer script: whether it is on, and its labels. One
    /// instance for the whole app.
    // SAFETY: NSObject has no subclassing requirements; no Drop impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongJsonViewerMessages"]
    struct JsonViewerMessages;

    unsafe impl NSObjectProtocol for JsonViewerMessages {}

    unsafe impl WKScriptMessageHandlerWithReply for JsonViewerMessages {
        #[unsafe(method(userContentController:didReceiveScriptMessage:replyHandler:))]
        fn did_receive_message(
            &self,
            _controller: &WKUserContentController,
            _message: &WKScriptMessage,
            reply: &DynBlock<dyn Fn(*mut AnyObject, *mut NSString)>,
        ) {
            let answer = viewer_settings();
            reply.call((
                Retained::as_ptr(&answer).cast::<AnyObject>().cast_mut(),
                std::ptr::null_mut(),
            ));
        }
    }
);

thread_local! {
    static MESSAGES: std::cell::OnceCell<Retained<JsonViewerMessages>> = const { std::cell::OnceCell::new() };
}

/// `{ enabled, formatted, raw, filter, copied, invalid }` for the script.
fn viewer_settings() -> Retained<NSDictionary<NSString, AnyObject>> {
    let keys = [
        NSString::from_str("enabled"),
        NSString::from_str("formatted"),
        NSString::from_str("raw"),
        NSString::from_str("filter"),
        NSString::from_str("copied"),
        NSString::from_str("invalid"),
    ];
    let values: [Retained<AnyObject>; 6] = [
        NSNumber::new_bool(settings::format_json()).into(),
        NSString::from_str(text(Text::JsonFormatted)).into(),
        NSString::from_str(text(Text::JsonRaw)).into(),
        NSString::from_str(text(Text::JsonFilter)).into(),
        NSString::from_str(text(Text::JsonCopiedPath)).into(),
        NSString::from_str(text(Text::JsonInvalid)).into(),
    ];
    let key_references: Vec<&NSString> = keys.iter().map(|key| &**key).collect();
    NSDictionary::from_retained_objects(&key_references, &values)
}

/// Adds the viewer script and its message channel to a new tab's
/// configuration.
pub fn install(configuration: &WKWebViewConfiguration, mtm: MainThreadMarker) {
    let handler = MESSAGES.with(|cell| {
        cell.get_or_init(|| unsafe { msg_send![JsonViewerMessages::alloc(mtm), init] })
            .clone()
    });
    let world =
        unsafe { WKContentWorld::worldWithName(&NSString::from_str(CONTENT_WORLD_NAME), mtm) };
    let script = unsafe {
        WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
            WKUserScript::alloc(mtm),
            &NSString::from_str(JSON_VIEWER_SCRIPT),
            WKUserScriptInjectionTime::AtDocumentEnd,
            true,
            &world,
        )
    };
    unsafe {
        let content = configuration.userContentController();
        content.addUserScript(&script);
        content.addScriptMessageHandlerWithReply_contentWorld_name(
            ProtocolObject::from_ref(&*handler),
            &world,
            &NSString::from_str(MESSAGE_HANDLER_NAME),
        );
    }
}
