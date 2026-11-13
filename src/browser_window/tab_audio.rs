//! Per-tab mute and the "playing sound" indicator (project decision 35,
//! 10c; ADR 0010).
//!
//! WebKit offers no public API to mute a `WKWebView` or to ask whether it
//! is audible (`requestMediaPlaybackState` also reports silent, muted
//! videos as playing). So a small script, `assets/tab_audio.js`, runs in
//! every frame in wong's own content world, out of the page's reach. It
//! reports when its frame starts or stops being audible and mutes the
//! frame's media elements while the tab is muted.
//!
//! This module holds the bookkeeping, generic over the frame handle so it
//! is unit tested without WebKit, plus the one message handler shared by
//! all tabs. The handler keeps no state and refers to no window, so web
//! views sharing a content controller (pop-ups share their opener's) never
//! keep a window alive.

use std::collections::HashMap;

use block2::DynBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{MainThreadOnly, define_class, msg_send};
use objc2_foundation::{MainThreadMarker, NSNumber, NSString};
use objc2_web_kit::{
    WKContentWorld, WKScriptMessage, WKScriptMessageHandlerWithReply, WKUserContentController,
    WKUserScript, WKUserScriptInjectionTime, WKWebViewConfiguration,
};
use serde::Deserialize;

/// The script injected into every frame of a standard or private tab.
const TAB_AUDIO_SCRIPT: &str = include_str!("assets/tab_audio.js");

/// Name of the message channel the script posts to.
const MESSAGE_HANDLER_NAME: &str = "wongTabAudio";

/// wong's own content world for the script; separate from the reader's
/// and the insecure-page check's so none of them can disturb another.
const CONTENT_WORLD_NAME: &str = "wong-tab-audio";

/// What a tab shows next to its title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioIndicator {
    /// Silent and not muted: nothing.
    None,
    /// Something in the tab is playing sound; clicking mutes it.
    Playing,
    /// The tab is muted; clicking unmutes it. Shown even while silent so
    /// a muted tab can always be told apart and unmuted.
    Muted,
}

/// One message from the script: which frame, and whether it is audible.
#[derive(Debug, PartialEq, Eq, Deserialize)]
pub struct AudioReport {
    pub frame: String,
    pub audible: bool,
}

impl AudioReport {
    /// Reads the JSON the script posts. Anything else is ignored.
    pub fn parse(json: &str) -> Option<AudioReport> {
        serde_json::from_str(json).ok()
    }
}

/// Mute state and audible frames of every tab in one window, keyed by the
/// tab's page key. `Frame` is the handle used to reach a frame again
/// (`WKFrameInfo` in the app).
#[derive(Debug)]
pub struct TabAudio<Frame> {
    tabs: HashMap<usize, TabAudioState<Frame>>,
}

#[derive(Debug)]
struct TabAudioState<Frame> {
    muted: bool,
    /// Every frame that reported since the page loaded, with whether it is
    /// audible right now.
    frames: HashMap<String, (bool, Frame)>,
}

impl<Frame> Default for TabAudioState<Frame> {
    fn default() -> Self {
        TabAudioState {
            muted: false,
            frames: HashMap::new(),
        }
    }
}

impl<Frame> Default for TabAudio<Frame> {
    fn default() -> Self {
        TabAudio {
            tabs: HashMap::new(),
        }
    }
}

impl<Frame: Clone> TabAudio<Frame> {
    /// Records a frame's report and returns whether the tab is muted (the
    /// script's answer).
    pub fn report(&mut self, tab: usize, report: AudioReport, frame: Frame) -> bool {
        let state = self.tabs.entry(tab).or_default();
        state.frames.insert(report.frame, (report.audible, frame));
        state.muted
    }

    pub fn is_muted(&self, tab: usize) -> bool {
        self.tabs.get(&tab).is_some_and(|state| state.muted)
    }

    /// Mutes or unmutes a tab and returns the frames to tell.
    pub fn set_muted(&mut self, tab: usize, muted: bool) -> Vec<Frame> {
        let state = self.tabs.entry(tab).or_default();
        state.muted = muted;
        state
            .frames
            .values()
            .map(|(_, frame)| frame.clone())
            .collect()
    }

    /// Every frame of the tab that reported, to reach them all (media card).
    pub fn frames(&self, tab: usize) -> Vec<Frame> {
        self.tabs
            .get(&tab)
            .map(|state| {
                state
                    .frames
                    .values()
                    .map(|(_, frame)| frame.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// What the tab's pill shows.
    pub fn indicator(&self, tab: usize) -> AudioIndicator {
        match self.tabs.get(&tab) {
            Some(state) if state.muted => AudioIndicator::Muted,
            Some(state) if state.frames.values().any(|(audible, _)| *audible) => {
                AudioIndicator::Playing
            }
            _ => AudioIndicator::None,
        }
    }

    /// The tab loaded a new page: its old frames are gone. Muting stays,
    /// like Safari, until the user unmutes the tab.
    pub fn page_changed(&mut self, tab: usize) {
        if let Some(state) = self.tabs.get_mut(&tab) {
            state.frames.clear();
        }
    }

    /// The tab closed.
    pub fn forget(&mut self, tab: usize) {
        self.tabs.remove(&tab);
    }
}

define_class!(
    /// Receives every tab's audio reports and hands them to the window that
    /// owns the reporting web view. One instance for the whole app.
    // SAFETY: NSObject has no subclassing requirements; no Drop impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongTabAudioMessages"]
    struct TabAudioMessages;

    unsafe impl NSObjectProtocol for TabAudioMessages {}

    unsafe impl WKScriptMessageHandlerWithReply for TabAudioMessages {
        #[unsafe(method(userContentController:didReceiveScriptMessage:replyHandler:))]
        fn did_receive_message(
            &self,
            _controller: &WKUserContentController,
            message: &WKScriptMessage,
            reply: &DynBlock<dyn Fn(*mut AnyObject, *mut NSString)>,
        ) {
            let body = unsafe { message.body() };
            let report = body
                .downcast_ref::<NSString>()
                .and_then(|json| AudioReport::parse(&json.to_string()));
            let muted = match (report, unsafe { message.webView() }) {
                (Some(report), Some(web_view)) => {
                    super::BrowserWindowController::tab_audio_reported(&web_view, report, unsafe {
                        message.frameInfo()
                    })
                }
                _ => false,
            };
            let answer = NSNumber::new_bool(muted);
            reply.call((
                Retained::as_ptr(&answer).cast::<AnyObject>().cast_mut(),
                std::ptr::null_mut(),
            ));
        }
    }
);

thread_local! {
    static MESSAGES: std::cell::OnceCell<Retained<TabAudioMessages>> = const { std::cell::OnceCell::new() };
}

/// wong's content world for the script and for calls into it.
pub fn content_world(mtm: MainThreadMarker) -> Retained<WKContentWorld> {
    unsafe { WKContentWorld::worldWithName(&NSString::from_str(CONTENT_WORLD_NAME), mtm) }
}

/// Adds the script and its message channel to a new tab's configuration.
pub fn install(configuration: &WKWebViewConfiguration, mtm: MainThreadMarker) {
    let handler = MESSAGES.with(|cell| {
        cell.get_or_init(|| unsafe { msg_send![TabAudioMessages::alloc(mtm), init] })
            .clone()
    });
    let world = content_world(mtm);
    let script = unsafe {
        WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
            WKUserScript::alloc(mtm),
            &NSString::from_str(TAB_AUDIO_SCRIPT),
            WKUserScriptInjectionTime::AtDocumentStart,
            false,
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

/// The script call that mutes or unmutes one frame.
pub fn set_muted_call(muted: bool) -> String {
    format!("globalThis.wongSetTabMuted?.({muted});")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(frame: &str, audible: bool) -> AudioReport {
        AudioReport {
            frame: frame.into(),
            audible,
        }
    }

    #[test]
    fn reports_are_read_from_the_script_json() {
        assert_eq!(
            AudioReport::parse(r#"{"frame":"a1","audible":true}"#),
            Some(report("a1", true))
        );
        assert_eq!(AudioReport::parse("not json"), None);
        assert_eq!(AudioReport::parse(r#"{"frame":"a1"}"#), None);
    }

    #[test]
    fn any_audible_frame_makes_the_tab_audible() {
        let mut audio = TabAudio::default();
        assert_eq!(audio.indicator(1), AudioIndicator::None);
        audio.report(1, report("main", false), "main");
        audio.report(1, report("video-frame", true), "video-frame");
        assert_eq!(audio.indicator(1), AudioIndicator::Playing);
        audio.report(1, report("video-frame", false), "video-frame");
        assert_eq!(audio.indicator(1), AudioIndicator::None);
    }

    #[test]
    fn muting_reaches_every_known_frame_and_survives_navigation() {
        let mut audio = TabAudio::default();
        audio.report(7, report("main", true), "main");
        audio.report(7, report("child", false), "child");
        let mut told = audio.set_muted(7, true);
        told.sort();
        assert_eq!(told, ["child", "main"]);
        assert_eq!(audio.indicator(7), AudioIndicator::Muted);

        audio.page_changed(7);
        assert!(audio.is_muted(7));
        // A new page's frames learn the state from the reply.
        assert!(audio.report(7, report("new-main", false), "new-main"));
        assert_eq!(audio.set_muted(7, false), ["new-main"]);
        assert_eq!(audio.indicator(7), AudioIndicator::None);
    }

    #[test]
    fn muting_a_silent_tab_still_shows_it_and_closing_forgets_it() {
        let mut audio: TabAudio<()> = TabAudio::default();
        assert!(audio.set_muted(3, true).is_empty());
        assert_eq!(audio.indicator(3), AudioIndicator::Muted);
        audio.forget(3);
        assert!(!audio.is_muted(3));
    }

    #[test]
    fn the_script_call_names_the_state() {
        assert_eq!(set_muted_call(true), "globalThis.wongSetTabMuted?.(true);");
    }
}
