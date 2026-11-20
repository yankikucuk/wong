//! Built-in pages under the `wong://` scheme: `wong://history`,
//! `wong://bookmarks`, the new tab page `wong://start` and
//! `wong://source`, which shows a page's source as text.
//!
//! The pages are HTML, CSS and JavaScript compiled into the binary
//! (`assets/`), served by a `WKURLSchemeHandler`. Their data and actions go
//! through `fetch` calls to `api/` routes on the same page (see `routes.rs`),
//! which only answer requests made by a `wong://` page.
//!
//! Web pages cannot navigate to `wong://` either; the window controller only
//! lets internal pages open when the user asked for them (menu, address
//! field, back/forward). See `BrowserWindowController::may_open_internal_page`.

mod routes;

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;

use crate::model::page_source::PageSource;
use crate::services::change_notices::{self, Change};
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AllocAnyThread, MainThreadOnly, define_class, msg_send};
use objc2_foundation::{
    MainThreadMarker, NSData, NSDictionary, NSError, NSHTTPURLResponse, NSInteger, NSString, NSURL,
    NSURLErrorBadServerResponse, NSURLErrorBadURL, NSURLErrorDomain,
};
use objc2_web_kit::{WKURLSchemeHandler, WKURLSchemeTask, WKWebView, WKWebViewConfiguration};

/// `wong-pages.css` as written: everything but the colour tokens, which
/// take the place of its `@colour-tokens` line (ADR 0045).
const PAGE_STYLE_SHEET_WITHOUT_COLOURS: &str = include_str!("assets/wong-pages.css");

/// The one style sheet of every page wong draws in a tab (decision 65,
/// ADR 0041): wong:// pages link it as `wong-pages.css`, and the pages
/// wong builds for a site's address (error pages, the reader) and the
/// JSON viewer carry it inline, since they run with the site's origin
/// and cannot load a `wong://` file.
///
/// Its colour tokens are the ones handed over by [`install_colour_tokens`]
/// (written from `ui/design/theme/dark.rs` and `light.rs`, ADR 0045); they
/// take the place of the sheet's [`COLOUR_TOKENS_MARKER`] line the first
/// time the sheet is asked for, and the sheet is then kept for the life
/// of the app.
pub fn page_style_sheet() -> &'static str {
    static SHEET: OnceLock<String> = OnceLock::new();
    SHEET.get_or_init(|| with_colour_tokens(PAGE_STYLE_SHEET_WITHOUT_COLOURS, colour_tokens()))
}

/// The line of `wong-pages.css` the colour tokens replace.
pub const COLOUR_TOKENS_MARKER: &str =
    "/* @colour-tokens: written here by ui::design::theme::page_tokens */";

/// The colour custom properties of the pages, as the interface layer
/// wrote them from its theme files.
static COLOUR_TOKENS: OnceLock<String> = OnceLock::new();

/// Hands over the pages' colour custom properties (`css`, the blocks
/// `ui::design::theme::page_tokens::css` writes). `main` calls this once
/// at launch, before any page is drawn: the colours belong to the
/// interface layer, and a service never reaches up into it (ADR 0030),
/// so they are passed down instead. A second call is ignored, since the
/// sheet may already have been built with the first.
pub fn install_colour_tokens(css: String) {
    if COLOUR_TOKENS.set(css).is_err() {
        eprintln!("wong: the page colour tokens were installed twice; the first are kept");
    }
}

/// The installed colour tokens. Unit tests run without `main`, so a test
/// build installs the theme's own on first use; that one test-only
/// reach into `ui` keeps every test that renders a page in colour.
fn colour_tokens() -> &'static str {
    #[cfg(test)]
    COLOUR_TOKENS.get_or_init(crate::ui::design::theme::page_tokens::css);
    match COLOUR_TOKENS.get() {
        Some(css) => css,
        None => {
            debug_assert!(
                false,
                "page_style_sheet was asked for before main installed the colour tokens"
            );
            ""
        }
    }
}

/// `sheet` with `colour_tokens` in place of its [`COLOUR_TOKENS_MARKER`]
/// line, or in front of it when it has none.
fn with_colour_tokens(sheet: &str, colour_tokens: &str) -> String {
    match sheet.split_once(COLOUR_TOKENS_MARKER) {
        Some((before, after)) => format!("{before}{}{after}", colour_tokens.trim_end()),
        None => format!("{colour_tokens}\n{sheet}"),
    }
}

/// The URL scheme of internal pages.
pub const SCHEME: &str = "wong";
/// The history page (History > Show All History).
pub const HISTORY_URL: &str = "wong://history/";
/// The bookmarks page.
pub const BOOKMARKS_URL: &str = "wong://bookmarks/";
/// The new tab page; private windows add `?private=1` (no history shown).
pub const START_URL: &str = "wong://start/";
/// [`START_URL`] for a private window.
pub const PRIVATE_START_URL: &str = "wong://start/?private=1";
/// The page that shows the source of another page as text (decision 57,
/// `model::page_source`); a private window's adds `?private=1`. The
/// source is the one kept for the tab that asks ([`keep_page_source`]).
pub const SOURCE_URL: &str = "wong://source/";
/// [`SOURCE_URL`] for a private window.
pub const PRIVATE_SOURCE_URL: &str = "wong://source/?private=1";

/// A link on the new tab page that focuses the address field (decision
/// 43); never loaded, the window answers it.
pub const FOCUS_ADDRESS_URL: &str = "wong://action/focus-address";

/// A link on the empty new tab page that opens Import Bookmarks (decision
/// 45); never loaded, the window answers it.
pub const IMPORT_BOOKMARKS_URL: &str = "wong://action/import-bookmarks";

/// A link on the "can't show this file" page (decision 48): opens the
/// tab's local file in the app macOS uses for it. Never loaded.
pub const OPEN_IN_DEFAULT_APP_URL: &str = "wong://action/open-in-default-app";

/// The "Open Anyway" link on the page that explains a refused plain http
/// site (decision 57, ADR 0036). Never loaded: the window answers it, and
/// only for a click on that page in its own tab.
pub const OPEN_ANYWAY_URL: &str = "wong://action/open-anyway";

/// Whether `url` asks to open the refused http site of its tab anyway.
pub fn is_open_anyway(url: &NSURL) -> bool {
    is_action(url, OPEN_ANYWAY_URL)
}

/// The "Show Certificate" link on the "Can't connect securely" page
/// (decision 57). Never loaded: the window opens the certificate panel.
pub const SHOW_CERTIFICATE_URL: &str = "wong://action/show-certificate";

/// Whether `url` asks to show the failed connection's certificates.
pub fn is_show_certificate(url: &NSURL) -> bool {
    is_action(url, SHOW_CERTIFICATE_URL)
}

/// Whether `url` asks to open the tab's file in its default app.
pub fn is_open_in_default_app(url: &NSURL) -> bool {
    is_action(url, OPEN_IN_DEFAULT_APP_URL)
}

/// Whether `url` asks to import bookmarks.
pub fn is_import_bookmarks(url: &NSURL) -> bool {
    is_action(url, IMPORT_BOOKMARKS_URL)
}

/// Whether `url` asks to focus the address field.
pub fn is_focus_address(url: &NSURL) -> bool {
    is_action(url, FOCUS_ADDRESS_URL)
}

/// Whether `url` is exactly the action link `action` (one of the
/// `wong://action/…` constants). Exact text, so no query or fragment
/// can ride along.
fn is_action(url: &NSURL, action: &str) -> bool {
    url.absoluteString()
        .is_some_and(|address| address.to_string() == action)
}

define_class!(
    /// Serves `wong://` requests. Answers synchronously, so stopping a task
    /// has nothing to cancel.
    // SAFETY: NSObject has no subclassing requirements; no Drop impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongInternalPageHandler"]
    pub struct InternalPageHandler;

    unsafe impl NSObjectProtocol for InternalPageHandler {}

    unsafe impl WKURLSchemeHandler for InternalPageHandler {
        #[unsafe(method(webView:startURLSchemeTask:))]
        fn start_task(&self, web_view: &WKWebView, task: &ProtocolObject<dyn WKURLSchemeTask>) {
            answer(web_view, task);
        }

        #[unsafe(method(webView:stopURLSchemeTask:))]
        fn stop_task(&self, _web_view: &WKWebView, _task: &ProtocolObject<dyn WKURLSchemeTask>) {}
    }
);

thread_local! {
    static HANDLER: std::cell::OnceCell<Retained<InternalPageHandler>> = const { std::cell::OnceCell::new() };
}

/// Registers the `wong://` handler on a configuration. Every tab's
/// configuration gets the same handler object.
pub fn register(configuration: &WKWebViewConfiguration, mtm: MainThreadMarker) {
    let handler = HANDLER.with(|cell| {
        cell.get_or_init(|| unsafe { msg_send![InternalPageHandler::alloc(mtm), init] })
            .clone()
    });
    unsafe {
        configuration.setURLSchemeHandler_forURLScheme(
            Some(ProtocolObject::from_ref(&*handler)),
            &NSString::from_str(SCHEME),
        );
    }
}

/// Whether `url` is the new tab page, which counts as an empty tab: the
/// address field stays empty and nothing about it is kept.
pub fn is_start_page(url: &NSURL) -> bool {
    is_internal_url(url) && url.host().is_some_and(|host| host.to_string() == "start")
}

/// Whether `url` is the page that shows another page's source. Like the
/// new tab page it is nothing to come back to: the source is kept in
/// memory only, so the page is neither saved with the session nor
/// reopened as a closed tab.
pub fn is_source_page(url: &NSURL) -> bool {
    is_internal_url(url) && url.host().is_some_and(|host| host.to_string() == "source")
}

thread_local! {
    /// The source each source tab shows, by the tab's web view (its
    /// address as a number, as the window identifies its tabs). In
    /// memory only; an entry goes when its tab closes.
    static PAGE_SOURCES: RefCell<HashMap<usize, PageSource>> = RefCell::new(HashMap::new());
}

/// The number a tab's web view is known by here.
fn tab_key(web_view: &WKWebView) -> usize {
    web_view as *const WKWebView as usize
}

/// Keeps `source` for the tab `web_view`, which is about to load
/// [`SOURCE_URL`]. Nothing is written to disk.
pub fn keep_page_source(web_view: &WKWebView, source: PageSource) {
    PAGE_SOURCES.with_borrow_mut(|sources| {
        sources.insert(tab_key(web_view), source);
    });
}

/// Forgets the source kept for the tab `web_view`; call when it closes.
pub fn forget_page_source(web_view: &WKWebView) {
    PAGE_SOURCES.with_borrow_mut(|sources| {
        sources.remove(&tab_key(web_view));
    });
}

/// Hands the source kept for `old` to `new`, the web view that takes
/// its tab's place (a tab that goes to sleep gets a new web view).
pub fn move_page_source(old: &WKWebView, new: &WKWebView) {
    PAGE_SOURCES.with_borrow_mut(|sources| {
        if let Some(source) = sources.remove(&tab_key(old)) {
            sources.insert(tab_key(new), source);
        }
    });
}

/// Whether `url` is an internal page.
pub fn is_internal_url(url: &NSURL) -> bool {
    url.scheme()
        .is_some_and(|scheme| scheme.to_string() == SCHEME)
}

/// Whether the address text names an internal page. For addresses that
/// come from outside wong (web extensions), which must never open one.
pub fn is_internal_address(address: &str) -> bool {
    let scheme_length = SCHEME.len();
    let address = address.trim_start();
    address
        .get(..scheme_length)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case(SCHEME))
        && address[scheme_length..].starts_with(':')
}

/// The full text of `url`, for comparing two addresses.
pub fn absolute_address(url: &NSURL) -> String {
    url.absoluteString()
        .map(|address| address.to_string())
        .unwrap_or_default()
}

/// Internal page loads that wong itself started and WebKit has not asked
/// about yet. Each one holds for the tab it was started in and the address
/// it was started with, nothing else (decision 53d): a page in another tab
/// cannot use it, and neither can the same tab for another address.
#[derive(Debug, Default)]
pub struct TrustedInternalLoads {
    /// The address wong last asked each tab (its web view, by identity) to
    /// load.
    address_by_tab: std::collections::HashMap<usize, String>,
}

impl TrustedInternalLoads {
    /// wong starts loading `address` in `tab`. A tab has one pending load
    /// at most: a newer one replaces the older.
    pub fn trust(&mut self, tab: usize, address: String) {
        self.address_by_tab.insert(tab, address);
    }

    /// `tab` is loading something that is not an internal page, or closed.
    pub fn forget(&mut self, tab: usize) {
        self.address_by_tab.remove(&tab);
    }

    /// Whether a navigation of `tab` to `address` is the load wong
    /// started. A match is used up; anything else leaves the pending load
    /// in place for the navigation it was meant for.
    pub fn allow_once(&mut self, tab: usize, address: &str) -> bool {
        let matches = self
            .address_by_tab
            .get(&tab)
            .is_some_and(|trusted| trusted == address);
        if matches {
            self.address_by_tab.remove(&tab);
        }
        matches
    }
}

/// Answers one `wong://` request of `web_view` at once: works out
/// whether an internal page asked, lets `routes` build the answer and
/// hands it to WebKit with the page's security policy and `no-store`.
fn answer(web_view: &WKWebView, task: &ProtocolObject<dyn WKURLSchemeTask>) {
    let request = unsafe { task.request() };
    let Some(url) = request.URL() else {
        fail(task, NSURLErrorBadURL);
        return;
    };
    let method = request
        .HTTPMethod()
        .map(|method| method.to_string())
        .unwrap_or_else(|| "GET".into());
    let page = url.host().map(|host| host.to_string()).unwrap_or_default();
    let path = url.path().map(|path| path.to_string()).unwrap_or_default();
    let query = url
        .query()
        .map(|query| routes::parse_query(&query.to_string()))
        .unwrap_or_default();
    // The page that started the request: the page itself for a navigation,
    // the requesting page for fetch(). The web view asking must also be
    // showing an internal page, so the answer depends on this one tab and
    // its address rather than on what the request says about itself.
    let from_internal_page = request
        .mainDocumentURL()
        .is_some_and(|document| is_internal_url(&document))
        && unsafe { web_view.URL() }.is_some_and(|shown| is_internal_url(&shown));

    // The source this tab shows, when it is a source tab. Only the tab
    // the source was kept for gets it, lent rather than copied: a page's
    // source can be megabytes, and the page and its style sheet are two
    // requests. `routes` never changes the kept sources.
    let response = PAGE_SOURCES.with_borrow(|sources| {
        routes::respond(&routes::Request {
            method: &method,
            page: &page,
            path: &path,
            query,
            from_internal_page,
            page_source: sources.get(&tab_key(web_view)),
        })
    });

    let headers = NSDictionary::from_retained_objects(
        &[
            &*NSString::from_str("Content-Type"),
            &*NSString::from_str("Content-Security-Policy"),
            &*NSString::from_str("Cache-Control"),
        ],
        &[
            NSString::from_str(response.content_type),
            NSString::from_str(routes::content_security_policy(&page)),
            NSString::from_str("no-store"),
        ],
    );
    let Some(http_response) = NSHTTPURLResponse::initWithURL_statusCode_HTTPVersion_headerFields(
        NSHTTPURLResponse::alloc(),
        &url,
        response.status,
        Some(&NSString::from_str("HTTP/1.1")),
        Some(&headers),
    ) else {
        fail(task, NSURLErrorBadServerResponse);
        return;
    };
    if method == "POST" && response.status == 200 {
        change_notices::post(Change::Library);
    }
    unsafe {
        task.didReceiveResponse(&http_response);
        task.didReceiveData(&NSData::with_bytes(&response.body));
        task.didFinish();
    }
}

/// Ends `task` with an `NSURLErrorDomain` error of `code`. WebKit
/// requires every task it starts to be finished or failed: one left open
/// keeps its load (or the page's `fetch`) waiting for good.
fn fail(task: &ProtocolObject<dyn WKURLSchemeTask>, code: NSInteger) {
    // SAFETY: `NSURLErrorDomain` is an immutable string constant of
    // Foundation, valid for the life of the process.
    let domain = unsafe { NSURLErrorDomain };
    let error = NSError::new(code, domain);
    // SAFETY: WebKit handed the task to `answer`, which has neither
    // finished nor failed it; every path of `answer` ends it once.
    unsafe { task.didFailWithError(&error) };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The redesign's token table (decision 65, 2A): the shared style
    /// sheet declares each value of the theme files for its appearance.
    /// Light shades are in `:root`, dark ones in the first dark block.
    #[test]
    fn the_shared_style_sheet_declares_the_redesign_tokens() {
        use crate::ui::design::theme::{dark, light};
        let (light_block, rest) = page_style_sheet()
            .split_once("@media (prefers-color-scheme: dark)")
            .expect("the sheet has a dark block");
        let dark_block = rest.split_once("\n}\n").map_or(rest, |(block, _)| block);
        for (property, light_shade, dark_shade) in [
            ("--page", light::WINDOW, dark::WINDOW),
            ("--card", light::CARD, dark::CARD),
            ("--control", light::CONTROL, dark::CONTROL),
            ("--separator", light::SEPARATOR, dark::SEPARATOR),
            ("--text", light::TEXT_PRIMARY, dark::TEXT_PRIMARY),
            (
                "--text-secondary",
                light::PAGE_TEXT_SECONDARY,
                dark::PAGE_TEXT_SECONDARY,
            ),
            ("--accent", light::ACCENT, dark::ACCENT),
            // The ramp is LookAway's first, middle and last tile colour.
            ("--ramp-orchid", light::RAMP[0], dark::RAMP[0]),
            ("--ramp-gold", light::RAMP[10], dark::RAMP[10]),
        ] {
            let declaration = format!("{property}: {};", light_shade.css());
            assert!(light_block.contains(&declaration), "light: {declaration}");
            let declaration = format!("{property}: {};", dark_shade.css());
            assert!(dark_block.contains(&declaration), "dark: {declaration}");
        }
    }

    /// ADR 0045: the written sheet holds no colour value, only `var(--…)`
    /// references and the line the generated colour tokens replace.
    #[test]
    fn the_written_sheet_holds_no_colour_of_its_own() {
        let marker = COLOUR_TOKENS_MARKER;
        assert_eq!(PAGE_STYLE_SHEET_WITHOUT_COLOURS.matches(marker).count(), 1);
        assert!(!page_style_sheet().contains(marker));
        for marker in ["rgb(", "rgba(", "hsl(", "hsla("] {
            assert!(
                !PAGE_STYLE_SHEET_WITHOUT_COLOURS.contains(marker),
                "wong-pages.css writes a colour with {marker}"
            );
        }
        for part in PAGE_STYLE_SHEET_WITHOUT_COLOURS.split('#').skip(1) {
            let digits = part
                .chars()
                .take_while(|character| character.is_ascii_hexdigit())
                .count();
            assert!(digits < 3, "wong-pages.css writes a colour: #{part:.8}");
        }
    }

    /// Decision 67c: the pages' dark greys are neutral, like the browser
    /// window's chrome (`colors::WINDOW`, `colors::CARD`: channels at most
    /// five apart). Every opaque colour of the dark token block except the
    /// accents, the danger red and the ramp is checked; the violet clock
    /// glow and the private accent live in their own rules, outside this
    /// block.
    #[test]
    fn the_dark_page_tokens_are_neutral_greys() {
        let (_, rest) = page_style_sheet()
            .split_once("@media (prefers-color-scheme: dark)")
            .expect("the sheet has a dark block");
        let dark = rest.split_once("\n}\n").map_or(rest, |(block, _)| block);
        let mut checked = 0;
        for line in dark.lines().map(str::trim) {
            let Some((name, value)) = line.split_once(": #") else {
                continue;
            };
            if ["accent", "danger", "ramp"]
                .iter()
                .any(|colour| name.contains(colour))
            {
                continue;
            }
            let hex = value.trim_end_matches(';');
            let channels: Vec<u8> = (0..3)
                .map(|index| u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16).unwrap())
                .collect();
            let spread = channels.iter().max().unwrap() - channels.iter().min().unwrap();
            assert!(spread <= 5, "{name} #{hex} should be a neutral grey");
            checked += 1;
        }
        assert!(checked >= 8, "only {checked} dark greys found");
    }

    /// The opaque `--name: #rrggbb;` declarations of `block`, leaving out
    /// the accents, the danger red and the ramp, which are colours on
    /// purpose.
    fn opaque_greys(block: &str) -> Vec<(&str, [u8; 3])> {
        block
            .lines()
            .map(str::trim)
            .filter_map(|line| line.split_once(": #"))
            .filter(|(name, _)| {
                !["accent", "danger", "ramp"]
                    .iter()
                    .any(|colour| name.contains(colour))
            })
            .map(|(name, value)| {
                let hex = value.trim_end_matches(';');
                let channel =
                    |index: usize| u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16).unwrap();
                (name, [channel(0), channel(1), channel(2)])
            })
            .collect()
    }

    /// The light counterpart of decision 67c: the pages' light greys are
    /// as neutral as the browser window's light chrome (`colors::WINDOW`:
    /// channels at most two apart, red <= green <= blue), in the default
    /// tokens and in the Increase Contrast block alike.
    #[test]
    fn the_light_page_tokens_are_neutral_greys() {
        let (light, _) = page_style_sheet()
            .split_once("@media (prefers-color-scheme: dark)")
            .expect("the sheet has a dark block");
        let (_, contrast) = page_style_sheet()
            .split_once("@media (prefers-contrast: more) {")
            .expect("the sheet has an Increase Contrast block");
        let contrast = contrast
            .split_once("\n}\n")
            .map_or(contrast, |(block, _)| block);
        let greys: Vec<_> = opaque_greys(light)
            .into_iter()
            .chain(opaque_greys(contrast))
            .collect();
        for (name, [red, green, blue]) in &greys {
            assert!(
                red <= green && green <= blue && blue - red <= 2,
                "{name} #{red:02x}{green:02x}{blue:02x} should be a neutral grey"
            );
        }
        assert!(greys.len() >= 10, "only {} light greys found", greys.len());
    }

    /// Pages set long runs of small secondary text, so it keeps at least
    /// 4.5:1 on the light card, the WCAG AA level (ADR 0041).
    #[test]
    fn light_secondary_page_text_reads_at_aa_contrast_on_the_card() {
        fn luminance(hex: &str) -> f64 {
            let linear = |index: usize| {
                let channel =
                    f64::from(u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16).unwrap())
                        / 255.0;
                if channel <= 0.04045 {
                    channel / 12.92
                } else {
                    ((channel + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * linear(0) + 0.7152 * linear(1) + 0.0722 * linear(2)
        }
        let token = |name: &str| {
            let (_, rest) = page_style_sheet()
                .split_once(&format!("{name}: #"))
                .expect("the token is declared");
            rest[..6].to_owned()
        };
        let text = luminance(&token("--text-secondary"));
        let card = luminance(&token("--card"));
        let contrast = (card + 0.05) / (text + 0.05);
        assert!(contrast >= 4.5, "contrast {contrast:.2}:1");
    }

    /// Pages load nothing from outside wong (no web fonts, no CDN, no
    /// `@import`), and cards stand out by their fill, not a shadow.
    #[test]
    fn the_shared_style_sheet_is_self_contained() {
        for forbidden in ["@import", "url(", "http:", "https:", "@font-face"] {
            assert!(
                !page_style_sheet().contains(forbidden),
                "the sheet must not use {forbidden}"
            );
        }
        let card_rule = page_style_sheet()
            .split("\n.card {")
            .nth(1)
            .and_then(|rule| rule.split('}').next())
            .expect("a card rule");
        assert!(!card_rule.contains("shadow"));
        assert!(card_rule.contains("var(--radius-card)"));
        assert!(page_style_sheet().contains("--radius-card: 12px;"));
    }

    #[test]
    fn the_colour_tokens_go_where_the_marker_is() {
        // A stand-in for the blocks; colour values live in the theme files.
        let tokens = "/* Colour tokens */\n:root {\n  --page: var(--x);\n}\n";
        let sheet = with_colour_tokens(
            &format!("/* head */\n{COLOUR_TOKENS_MARKER}\n.card {{}}\n"),
            tokens,
        );
        assert_eq!(
            sheet,
            "/* head */\n/* Colour tokens */\n:root {\n  --page: var(--x);\n}\n.card {}\n"
        );
        // A sheet without the marker gets them in front.
        assert_eq!(
            with_colour_tokens(".card {}\n", tokens),
            format!("{tokens}\n.card {{}}\n")
        );
    }

    #[test]
    fn internal_addresses_are_recognised_whatever_their_case() {
        assert!(is_internal_address("wong://history/"));
        assert!(is_internal_address("  WONG://start/"));
        assert!(is_internal_address("wong:history"));
        assert!(!is_internal_address("https://wong.example/"));
        assert!(!is_internal_address("wongs://history/"));
        assert!(!is_internal_address("wo"));
    }

    #[test]
    fn trust_holds_for_one_tab_and_one_address_and_is_used_once() {
        let mut loads = TrustedInternalLoads::default();
        loads.trust(7, HISTORY_URL.to_string());
        assert!(!loads.allow_once(8, HISTORY_URL));
        assert!(!loads.allow_once(7, BOOKMARKS_URL));
        assert!(loads.allow_once(7, HISTORY_URL));
        assert!(!loads.allow_once(7, HISTORY_URL));
    }

    #[test]
    fn a_newer_load_replaces_the_older_and_tabs_do_not_disturb_each_other() {
        let mut loads = TrustedInternalLoads::default();
        loads.trust(1, START_URL.to_string());
        loads.trust(2, START_URL.to_string());
        loads.trust(1, HISTORY_URL.to_string());
        assert!(!loads.allow_once(1, START_URL));
        assert!(loads.allow_once(1, HISTORY_URL));
        assert!(loads.allow_once(2, START_URL));
        loads.trust(3, BOOKMARKS_URL.to_string());
        loads.forget(3);
        assert!(!loads.allow_once(3, BOOKMARKS_URL));
    }
}
