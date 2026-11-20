//! The soft top edge of the page card (decision 43, item 6), like Apple's
//! scroll edge effect: once the page is scrolled away from its top, a faint
//! shade along the card's top edge shows that content continues above.
//!
//! WKWebView on macOS does not expose its scroll view, so a tiny script in
//! wong's own content world (out of the page's reach) reports only the
//! change between "at the top" and "scrolled", through a message handler.
//! Pages that scroll a large inner element instead of the document (web
//! apps) are covered by listening in the capture phase.

use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AllocAnyThread, DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSAppearanceCustomization, NSGradient, NSView};
use objc2_foundation::{MainThreadMarker, NSNumber, NSRect, NSString};
use objc2_web_kit::{
    WKContentWorld, WKScriptMessage, WKScriptMessageHandler, WKUserContentController, WKUserScript,
    WKUserScriptInjectionTime, WKWebView, WKWebViewConfiguration,
};

use super::{BrowserWindowController, page_key};
use crate::ui::design::colors;

/// wong's own content world for the script, out of the page's reach.
const CONTENT_WORLD_NAME: &str = "wong-page-scroll";
/// The channel the script reports on; the script names it too.
const MESSAGE_HANDLER_NAME: &str = "wongScroll";
/// Height of the shade (points).
pub const EDGE_HEIGHT: f64 = 12.0;

/// Reports "scrolled" or "at the top" each time that changes, and checks
/// again when the page is shown (also from the back-forward cache).
const SCRIPT: &str = r#"(() => {
  let scrolled = false;
  // Pages that scroll a large inner element (web apps) count too: scroll
  // events do not bubble, but a capturing listener on the document sees
  // every element's. Small boxes (code blocks, menus) are left out.
  const isMainScroller = (element) =>
    element instanceof Element && element.clientHeight > window.innerHeight * 0.5;
  const report = (event) => {
    const target = event && event.target;
    // A small box scrolling says nothing about the page: answering for
    // it took the shade away while a web app's main scroller was down.
    if (target instanceof Element && !isMainScroller(target)) return;
    const inner = target instanceof Element && target.scrollTop > 0;
    const now = window.scrollY > 0 || inner;
    if (now === scrolled) return;
    scrolled = now;
    window.webkit.messageHandlers.wongScroll.postMessage(now);
  };
  document.addEventListener("scroll", report, { passive: true, capture: true });
  window.addEventListener("pageshow", report);
})();"#;

define_class!(
    /// Receives every tab's "scrolled or not" reports.
    // SAFETY: NSObject has no subclassing requirements; no Drop impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongPageScrollMessages"]
    struct PageScrollMessages;

    unsafe impl NSObjectProtocol for PageScrollMessages {}

    unsafe impl WKScriptMessageHandler for PageScrollMessages {
        /// One tab's report: `true` when its page is scrolled.
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn did_receive_message(
            &self,
            _controller: &WKUserContentController,
            message: &WKScriptMessage,
        ) {
            let body = unsafe { message.body() };
            let scrolled = body
                .downcast_ref::<NSNumber>()
                .is_some_and(|number| number.boolValue());
            if let Some(web_view) = unsafe { message.webView() } {
                BrowserWindowController::page_scrolled(&web_view, scrolled);
            }
        }
    }
);

thread_local! {
    /// The one message handler every tab's configuration shares.
    static MESSAGES: std::cell::OnceCell<Retained<PageScrollMessages>> = const { std::cell::OnceCell::new() };
}

/// Adds the script and its message channel to a new tab's configuration.
pub fn install(configuration: &WKWebViewConfiguration, mtm: MainThreadMarker) {
    let handler = MESSAGES.with(|cell| {
        cell.get_or_init(|| unsafe { msg_send![PageScrollMessages::alloc(mtm), init] })
            .clone()
    });
    let world =
        unsafe { WKContentWorld::worldWithName(&NSString::from_str(CONTENT_WORLD_NAME), mtm) };
    let script = unsafe {
        WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
            WKUserScript::alloc(mtm),
            &NSString::from_str(SCRIPT),
            WKUserScriptInjectionTime::AtDocumentEnd,
            true,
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

define_class!(
    /// The shade itself: a faint gradient from the top edge downwards.
    /// Clicks pass through.
    // SAFETY: NSView has no subclassing requirements; no Drop impl.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongScrollEdge"]
    pub struct ScrollEdge;

    impl ScrollEdge {
        /// Draws the shade in the colour of the view's appearance, so it
        /// follows light and dark mode without being rebuilt.
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            let shade = colors::SCROLL_EDGE.resolved(&self.effectiveAppearance());
            // Fully clear at the bottom: the fade's end, not a colour.
            let gradient = NSGradient::initWithStartingColor_endingColor(
                NSGradient::alloc(),
                &shade,
                &shade.colorWithAlphaComponent(0.0),
            );
            if let Some(gradient) = gradient {
                // The view is not flipped: 270° runs from top to bottom.
                gradient.drawInRect_angle(self.bounds(), 270.0);
            }
        }

        /// Never the target of a click: the page under the shade gets it.
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, _point: objc2_foundation::NSPoint) -> *mut NSView {
            std::ptr::null_mut()
        }
    }
);

impl ScrollEdge {
    /// The shade, hidden until a page is scrolled; the window places it
    /// along the top of the page card.
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let edge: Retained<Self> = unsafe { msg_send![Self::alloc(mtm), init] };
        edge.setTranslatesAutoresizingMaskIntoConstraints(false);
        edge.setHidden(true);
        edge
    }
}

impl BrowserWindowController {
    /// A tab's page left its top or came back to it. Only the window
    /// whose shown tabs hold the page keeps the answer.
    fn page_scrolled(web_view: &WKWebView, scrolled: bool) {
        let key = page_key(web_view);
        let owner = super::OPEN_WINDOWS.with_borrow(|windows| {
            windows
                .iter()
                .find(|controller| {
                    controller
                        .ivars()
                        .tabs
                        .borrow()
                        .position(|tab| page_key(tab) == key)
                        .is_some()
                })
                .cloned()
        });
        let Some(controller) = owner else {
            return;
        };
        {
            let mut pages = controller.ivars().scrolled_pages.borrow_mut();
            if scrolled {
                pages.insert(key);
            } else {
                pages.remove(&key);
            }
        }
        controller.refresh_scroll_edge();
    }

    /// Shows the shade when the shown tab's page is scrolled, and keeps it
    /// above the web views.
    pub(super) fn refresh_scroll_edge(&self) {
        let Some(edge) = self.ivars().scroll_edge.get() else {
            return;
        };
        let scrolled = self.selected_web_view().is_some_and(|web_view| {
            self.ivars()
                .scrolled_pages
                .borrow()
                .contains(&page_key(&web_view))
        });
        if scrolled && let Some(container) = unsafe { edge.superview() } {
            // Web views are added to the card later; stay on top of them.
            container.addSubview_positioned_relativeTo(
                edge,
                objc2_app_kit::NSWindowOrderingMode::Above,
                None,
            );
        }
        edge.setHidden(!scrolled);
    }
}
