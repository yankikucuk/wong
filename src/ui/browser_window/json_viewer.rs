//! The JSON viewer (decision 48): JSON pages and files are shown as a
//! readable tree, with a switch back to the raw text. Settings > Websites
//! turns it off.
//!
//! The work is done by `assets/json_viewer.js`, which runs in its own
//! content world after each main-frame document loads. When the document
//! is JSON it asks wong (through the `wongJson` message) whether the viewer
//! is on, for its labels in the interface language and for its colours,
//! so a change in Settings applies from the next page load without
//! touching open tabs. The colours are the design tokens, sent as CSS
//! custom properties (`theme_css`); the script holds none itself.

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
use crate::ui::design::colors::{self, Shade, Surfaces, Token};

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
            message: &WKScriptMessage,
            reply: &DynBlock<dyn Fn(*mut AnyObject, *mut NSString)>,
        ) {
            // A private window's tabs keep their data in memory only;
            // that is how the page's window is recognised here, where
            // there is one handler for every window.
            let is_private = unsafe { message.webView() }.is_some_and(|web_view| unsafe {
                !web_view.configuration().websiteDataStore().isPersistent()
            });
            let answer = viewer_settings(Surfaces::for_window(is_private));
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

/// What the script is told: whether the viewer is on, its labels in the
/// interface language, and `theme`, the colours as CSS (see
/// [`theme_css`]).
fn viewer_settings(surfaces: Surfaces) -> Retained<NSDictionary<NSString, AnyObject>> {
    let labels = [
        ("formatted", Text::JsonFormatted),
        ("raw", Text::JsonRaw),
        ("filter", Text::JsonFilter),
        ("filterHint", Text::JsonFilterHint),
        ("oneKey", Text::JsonOneKey),
        ("keys", Text::JsonKeys),
        ("oneItem", Text::JsonOneItem),
        ("items", Text::JsonItems),
        ("copied", Text::JsonCopiedPath),
        ("invalid", Text::JsonInvalid),
    ];
    let mut keys = vec![NSString::from_str("enabled"), NSString::from_str("theme")];
    let mut values: Vec<Retained<AnyObject>> = vec![
        NSNumber::new_bool(settings::format_json()).into(),
        NSString::from_str(&theme_css(surfaces)).into(),
    ];
    for (key, label) in labels {
        keys.push(NSString::from_str(key));
        values.push(NSString::from_str(text(label)).into());
    }
    let key_references: Vec<&NSString> = keys.iter().map(|key| &**key).collect();
    NSDictionary::from_retained_objects(&key_references, &values)
}

/// The viewer's colours as CSS custom properties, from the design tokens
/// (decision 55, step S7): the light shades on `:root`, the dark ones
/// under `prefers-color-scheme: dark`, which a web view answers from the
/// window's appearance. `surfaces` is the window's set, so a private
/// window's JSON is on the private card with the private accent. The
/// script's rules use only these properties; no colour is written there.
fn theme_css(surfaces: Surfaces) -> String {
    let tokens = [
        ("--json-card", surfaces.card),
        ("--json-floating", surfaces.floating),
        ("--json-text", colors::TEXT_PRIMARY),
        ("--json-secondary", colors::TEXT_SECONDARY),
        ("--json-hairline", colors::HAIRLINE),
        ("--json-selected", colors::SELECTED_ROW),
        ("--json-field", colors::FIELD),
        ("--json-accent", surfaces.accent),
        ("--json-shadow", colors::FLOATING_SHADOW),
    ];
    let declarations = |shade_of: fn(&Token) -> Shade| -> String {
        tokens
            .iter()
            .map(|(property, token)| format!("{property}: {};", shade_of(token).css()))
            .collect::<Vec<_>>()
            .join(" ")
    };
    format!(
        ":root {{ color-scheme: light dark; {} }}\n\
         @media (prefers-color-scheme: dark) {{ :root {{ {} }} }}",
        declarations(|token| token.light),
        declarations(|token| token.dark),
    )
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The viewer script must not hold colours of its own: everything it
    /// draws with is a `--json-…` property that `theme_css` declares.
    #[test]
    fn the_script_draws_with_the_sent_colours_only() {
        let theme = theme_css(Surfaces::STANDARD);
        let mut used = 0;
        for part in JSON_VIEWER_SCRIPT.split("var(").skip(1) {
            let property = part.split(')').next().expect("var( is closed");
            assert!(
                theme.contains(&format!("{property}:")),
                "the script uses {property}, which wong does not send"
            );
            used += 1;
        }
        assert!(
            used > 10,
            "the script styles the viewer with the properties"
        );
        for literal in ["#", "rgb(", "rgba(", "hsl("] {
            let colour_literals = JSON_VIEWER_SCRIPT
                .lines()
                .filter(|line| line.contains("color") || line.contains("background"))
                .filter(|line| line.contains(literal))
                .count();
            assert_eq!(colour_literals, 0, "a colour is written with `{literal}`");
        }
    }

    #[test]
    fn the_theme_carries_the_tokens_for_both_appearances() {
        let theme = theme_css(Surfaces::STANDARD);
        let (light, dark) = theme
            .split_once("@media (prefers-color-scheme: dark)")
            .expect("the theme has a dark block");
        assert!(light.contains("--json-card: #ffffff;"));
        assert!(dark.contains("--json-card: #232427;"));
        assert!(light.contains(&format!("--json-accent: {};", colors::ACCENT.light.css())));
        assert!(dark.contains(&format!("--json-accent: {};", colors::ACCENT.dark.css())));
        assert!(dark.contains(&format!(
            "--json-hairline: {};",
            colors::HAIRLINE.dark.css()
        )));
    }

    #[test]
    fn a_private_window_gets_the_private_card_and_accent() {
        let theme = theme_css(Surfaces::PRIVATE);
        assert!(theme.contains(&format!(
            "--json-card: {};",
            colors::private::CARD.dark.css()
        )));
        assert!(theme.contains(&format!(
            "--json-accent: {};",
            colors::private::ACCENT.light.css()
        )));
        assert!(!theme.contains(&format!("--json-card: {};", colors::CARD.dark.css())));
    }

    /// Nothing from the page may become markup (decision 48).
    #[test]
    fn the_script_never_writes_markup() {
        for forbidden in [
            "innerHTML",
            "outerHTML",
            "insertAdjacentHTML",
            "document.write",
        ] {
            assert!(
                !JSON_VIEWER_SCRIPT.contains(forbidden),
                "the viewer must not use {forbidden}"
            );
        }
    }
}
