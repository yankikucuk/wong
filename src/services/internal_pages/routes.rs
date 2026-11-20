//! Request routing for `wong://` pages, free of WebKit types so it can be
//! unit tested.
//!
//! URL layout (the host is the page, so each page is its own origin):
//!
//! ```text
//! wong://history/              page HTML
//! wong://history/wong-pages.css  the shared style sheet (ADR 0041)
//! wong://history/common.js     shared helpers
//! wong://history/page.js       the page's script
//! wong://history/api/data      GET  JSON for the page (q=search text)
//! wong://history/api/action    POST change something (op=..., arguments)
//! wong://start/api/icon        GET  a site's cached icon as PNG (host=...)
//! wong://source/               the source of a page, as text (decision 57)
//! ```
//!
//! `api/` routes only answer requests made by a `wong://` page; a website
//! that tries to fetch them gets 403.

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::localization::{Text, active_language, text};
use crate::model::new_tab_page;
use crate::model::page_source::{self, PageSource};
use crate::services::library::{
    BookmarkNode, HistoryEntry, Library, LibraryResult, NodeKind, with_library,
};

const COMMON_JS: &str = include_str!("assets/common.js");
const HISTORY_HTML: &str = include_str!("assets/history.html");
const HISTORY_JS: &str = include_str!("assets/history.js");
const BOOKMARKS_HTML: &str = include_str!("assets/bookmarks.html");
const BOOKMARKS_JS: &str = include_str!("assets/bookmarks.js");
const START_HTML: &str = include_str!("assets/start.html");
/// The new tab page's script: the clock, the search field, favourites,
/// recent sites and the Customise card (ADR 0041 "The new tab page").
const START_JS: &str = include_str!("assets/start.js");

/// Bookmarks and recent pages shown on the new tab page: one row of each
/// (decision 50), six favourites as in the approved mock-up (decision 65/5).
const START_PAGE_BOOKMARKS: usize = 6;
const START_PAGE_RECENT: usize = 5;

/// How many visits the history page gets per request. It asks for the
/// next part when the reader nears the end of the list (`before=`), so
/// the whole history can be reached and no request builds thousands of
/// rows.
const HISTORY_PAGE_LIMIT: usize = 200;

/// The media type of the pages themselves.
const HTML: &str = "text/html; charset=utf-8";

/// Internal pages run only their own script and styles.
pub const CONTENT_SECURITY_POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self' data:";

/// The source page shows text a website wrote, so it gets less than
/// wong's other pages: its style sheet and nothing else. No script runs
/// there, whatever the text contains.
pub const SOURCE_CONTENT_SECURITY_POLICY: &str = "default-src 'none'; style-src 'self'";

/// The security policy for the pages of `page` (the address's host).
pub fn content_security_policy(page: &str) -> &'static str {
    if Page::from_host(page) == Some(Page::Source) {
        SOURCE_CONTENT_SECURITY_POLICY
    } else {
        CONTENT_SECURITY_POLICY
    }
}

/// A parsed `wong://` request.
pub struct Request<'a> {
    /// `GET` or `POST`.
    pub method: &'a str,
    /// The address's host, which names the page (`history`, `start`, …).
    pub page: &'a str,
    /// The address's path (`/`, `/page.js`, `/api/data`).
    pub path: &'a str,
    /// The decoded query parameters.
    pub query: HashMap<String, String>,
    /// The request came from a `wong://` page (or is the page itself).
    pub from_internal_page: bool,
    /// The page source kept for the asking tab, when it is a source tab
    /// (`wong://source/`, decision 57).
    pub page_source: Option<&'a PageSource>,
}

/// What to send back.
#[derive(Debug, PartialEq, Eq)]
pub struct Response {
    /// The HTTP status code.
    pub status: isize,
    /// The `Content-Type` header.
    pub content_type: &'static str,
    /// The bytes sent as the answer's body.
    pub body: Vec<u8>,
}

impl Response {
    /// A 200 answer with `body` as text of `content_type`.
    fn text(content_type: &'static str, body: &str) -> Response {
        Response {
            status: 200,
            content_type,
            body: body.as_bytes().to_vec(),
        }
    }

    /// A 200 answer with `value` as JSON.
    fn json(value: &Value) -> Response {
        Response {
            status: 200,
            content_type: "application/json; charset=utf-8",
            body: value.to_string().into_bytes(),
        }
    }

    /// An answer with only `status`.
    fn error(status: isize) -> Response {
        Response {
            status,
            content_type: "text/plain; charset=utf-8",
            body: Vec::new(),
        }
    }
}

/// The pages wong serves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    /// `wong://history`, visits by day.
    History,
    /// `wong://bookmarks`, the bookmark tree.
    Bookmarks,
    /// The new tab page (7h).
    Start,
    /// A page's source as text (decision 57). It has no script and no
    /// `api/` routes: the text is in the page wong serves.
    Source,
}

impl Page {
    /// The page an address's host names; `None` for any other host.
    fn from_host(host: &str) -> Option<Page> {
        match host {
            "history" => Some(Page::History),
            "bookmarks" => Some(Page::Bookmarks),
            "start" => Some(Page::Start),
            "source" => Some(Page::Source),
            _ => None,
        }
    }
}

/// Answers one request.
pub fn respond(request: &Request) -> Response {
    let Some(page) = Page::from_host(request.page) else {
        return Response::error(404);
    };

    match (request.method, request.path) {
        ("GET", "/" | "") => match page {
            Page::History => Response::text(HTML, HISTORY_HTML),
            Page::Bookmarks => Response::text(HTML, BOOKMARKS_HTML),
            Page::Start if is_private(request) => Response::text(HTML, &private_start_html()),
            Page::Start => Response::text(HTML, START_HTML),
            Page::Source => Response::text(
                HTML,
                &page_source::render(request.page_source, is_private(request)),
            ),
        },
        ("GET", "/wong-pages.css") => Response::text(
            "text/css; charset=utf-8",
            crate::services::internal_pages::page_style_sheet(),
        ),
        ("GET", "/common.js") => Response::text("text/javascript; charset=utf-8", COMMON_JS),
        ("GET", "/page.js") => Response::text(
            "text/javascript; charset=utf-8",
            match page {
                Page::History => HISTORY_JS,
                Page::Bookmarks => BOOKMARKS_JS,
                Page::Start => START_JS,
                // The source page has no script.
                Page::Source => return Response::error(404),
            },
        ),
        (_, path) if path.starts_with("/api/") && !request.from_internal_page => {
            Response::error(403)
        }
        // The source page has nothing to ask for and nothing to change.
        (_, path) if page == Page::Source && path.starts_with("/api/") => Response::error(404),
        ("GET", "/api/data") => Response::json(&page_data(page, request)),
        ("GET", "/api/icon") => site_icon(request),
        ("POST", "/api/action") => match perform_action(page, &request.query) {
            Some(()) => Response::json(&json!({ "ok": true })),
            None => Response::error(400),
        },
        _ => Response::error(404),
    }
}

/// The cached icon of the site on `host=…` as PNG, or 404 when wong keeps
/// none for it (`site_icon_store`: bookmarks and saved tabs only). The
/// answer is read from disk; no site is contacted.
fn site_icon(request: &Request) -> Response {
    let icon = request
        .query
        .get("host")
        .and_then(|host| crate::services::site_icon_store::png(host));
    match icon {
        Some(body) => Response {
            status: 200,
            content_type: "image/png",
            body,
        },
        None => Response::error(404),
    }
}

/// Where a page finds the cached icon of `address`'s site, relative to
/// the page; `None` when there is no icon, so the page draws a letter
/// without asking.
fn icon_path(address: &str) -> Option<String> {
    let host = crate::model::site_icon_cache::host_of(address)?;
    crate::services::site_icon_store::has_icon(&host)
        .then(|| format!("api/icon?host={}", percent_encode(&host)))
}

/// `text` with everything but letters, digits, `-`, `.` and `_` written
/// as `%XX`, for a query value.
fn percent_encode(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' => {
                (byte as char).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect()
}

/// Whether the request is for a private window's new tab page
/// (`?private=1`).
fn is_private(request: &Request) -> bool {
    request
        .query
        .get("private")
        .is_some_and(|value| value == "1")
}

/// The new tab page for a private window: the same page with the
/// `private` class on its root element, which gives it the shared sheet's
/// private tokens from its first paint (a class set by the script would
/// come a moment late), the overscroll area included.
fn private_start_html() -> String {
    START_HTML.replacen("<html>", r#"<html class="private">"#, 1)
}

/// JSON the page script renders: its strings in the active language plus
/// the data.
fn page_data(page: Page, request: &Request) -> Value {
    let language = active_language().code();
    match page {
        // Never asked: the source page has no `api/` routes (`respond`).
        Page::Source => Value::Null,
        Page::History => {
            let query = request.query.get("q").map(String::as_str).unwrap_or("");
            let before = request
                .query
                .get("before")
                .and_then(|cursor| history_cursor(cursor));
            let entries = with_library(|library| {
                library.search_visits_before(query, before, HISTORY_PAGE_LIMIT)
            })
            .unwrap_or_default();
            json!({
                // Whether older visits may follow this part.
                "hasMore": entries.len() == HISTORY_PAGE_LIMIT,
                "language": language,
                "strings": strings(&[
                    ("title", Text::HistoryPageTitle),
                    ("search", Text::HistoryPageSearch),
                    ("empty", Text::HistoryPageEmpty),
                    ("noResults", Text::HistoryPageNoResults),
                    ("delete", Text::PageDelete),
                    ("today", Text::HistoryPageToday),
                    ("yesterday", Text::HistoryPageYesterday),
                ]),
                "entries": entries.iter().map(history_entry_json).collect::<Vec<_>>(),
            })
        }
        Page::Start => {
            // Private windows open the page with `private=1`: no history.
            let private = is_private(request);
            let bookmarks: Vec<Value> = with_library(Library::bookmark_tree)
                .unwrap_or_default()
                .iter()
                .filter(|node| node.kind == NodeKind::Bookmark)
                .take(START_PAGE_BOOKMARKS)
                .map(bookmark_json)
                .collect();
            // Recent sites are sent only when the section is switched on
            // in Customise (off by default, decision 55).
            let sections = crate::services::settings::new_tab_sections();
            let shows_recent = sections.recent;
            let recent: Vec<Value> = if private || !shows_recent {
                Vec::new()
            } else {
                // Read more than shown: several visits of one site count once.
                let visits = with_library(|library| library.recent_visits(START_PAGE_RECENT * 8))
                    .unwrap_or_default();
                // A recent site shows an icon only if one is kept for
                // another reason (a bookmark, an open tab): a visit alone
                // never puts an icon on disk.
                one_per_site(&visits, START_PAGE_RECENT)
                    .iter()
                    .map(|visit| with_icon(history_entry_json(visit), Some(&visit.url)))
                    .collect()
            };
            json!({
                "language": language,
                "strings": strings(&[
                    ("title", Text::NewTabTitle),
                    ("favourites", Text::StartFavourites),
                    ("recent", Text::StartRecentlyVisited),
                    ("search", Text::AddressPlaceholder),
                    ("emptyTitle", Text::StartEmptyTitle),
                    ("emptyBody", Text::StartEmptyBody),
                    ("importBookmarks", Text::WelcomeImportBookmarks),
                    ("privateBody", Text::StartPrivateBody),
                    ("customise", Text::StartCustomise),
                    ("clock", Text::SettingsNewTabClock),
                    ("searchShortcuts", Text::StartSearchShortcuts),
                ]),
                "clock": {
                    // The Mac's own 24-hour or 12-hour clock.
                    "hour12": crate::services::settings::system_clock_format().is_twelve_hour(),
                },
                "sections": {
                    "clock": sections.clock,
                    "favourites": sections.favourites,
                    "recent": shows_recent,
                },
                // The search field's hints: the address field's shortcut
                // as the user has it, and the first search shortcuts.
                "addressKeys": new_tab_page::address_field_keys(
                    &crate::services::settings::shortcut_overrides(),
                ),
                "searchShortcuts": new_tab_page::search_shortcut_hints(
                    &crate::services::settings::search_shortcuts(),
                ),
                "focusAddress": crate::services::internal_pages::FOCUS_ADDRESS_URL,
                "importBookmarks": crate::services::internal_pages::IMPORT_BOOKMARKS_URL,
                "bookmarks": bookmarks,
                "recent": recent,
            })
        }
        Page::Bookmarks => {
            let tree = with_library(Library::bookmark_tree).unwrap_or_default();
            json!({
                "language": language,
                "strings": strings(&[
                    ("title", Text::BookmarksPageTitle),
                    ("empty", Text::BookmarksPageEmpty),
                    ("newFolder", Text::BookmarksPageNewFolder),
                    ("untitledFolder", Text::BookmarksPageUntitledFolder),
                    ("rename", Text::BookmarksPageRename),
                    ("delete", Text::PageDelete),
                    ("deleteFolderConfirm", Text::BookmarksPageDeleteFolderConfirm),
                ]),
                // A bookmark's row shows its site's icon when one is
                // kept (bookmarks are a reason to keep one, step S5).
                "tree": tree.iter().map(bookmark_json).collect::<Vec<_>>(),
            })
        }
    }
}

/// A JSON object of `(key, text)` pairs in the active language, for a
/// page script's labels.
fn strings(entries: &[(&str, Text)]) -> Value {
    Value::Object(
        entries
            .iter()
            .map(|(key, value)| ((*key).to_string(), Value::String(text(*value).to_string())))
            .collect(),
    )
}

/// `entry` (a bookmark or a visit as JSON) with `icon`: where the page
/// finds the cached icon of `address`'s site, or null; and `plate`:
/// whether that icon is too dark for a dark surface and wants the light
/// plate under it (`model::icon_contrast`).
fn with_icon(mut entry: Value, address: Option<&str>) -> Value {
    let host = address.and_then(crate::model::site_icon_cache::host_of);
    entry["icon"] = address
        .and_then(icon_path)
        .map_or(Value::Null, Value::String);
    entry["plate"] = Value::Bool(
        host.is_some_and(|host| crate::services::site_icon_store::host_needs_light_plate(&host)),
    );
    entry
}

/// A bookmark or folder as the pages read it, with its site's icon
/// ([`with_icon`]) and a folder's contents, each built once. (The tree
/// used to be built twice per level, the second copy replacing the
/// first, which made deep folders quadratic.)
fn bookmark_json(node: &BookmarkNode) -> Value {
    let entry = json!({
        "id": node.id,
        "kind": match node.kind { NodeKind::Folder => "folder", NodeKind::Bookmark => "bookmark" },
        "title": node.title,
        "url": node.url,
        "children": node.children.iter().map(bookmark_json).collect::<Vec<_>>(),
    });
    with_icon(entry, node.url.as_deref())
}

/// Reads the history page's `before=<time>.<id>` parameter: the last
/// visit it already shows. Anything else means "from the newest".
fn history_cursor(cursor: &str) -> Option<(i64, i64)> {
    let (visited_at, id) = cursor.split_once('.')?;
    Some((visited_at.parse().ok()?, id.parse().ok()?))
}

/// A visit as the history and new tab pages read it.
fn history_entry_json(entry: &HistoryEntry) -> Value {
    json!({ "id": entry.id, "url": entry.url, "title": entry.title, "visitedAt": entry.visited_at })
}

/// A change to the library, run once the arguments are validated.
type LibraryAction = Box<dyn FnOnce(&Library) -> LibraryResult<()>>;

/// Runs `op` from the query string. Returns `None` for unknown operations or
/// missing arguments.
fn perform_action(page: Page, query: &HashMap<String, String>) -> Option<()> {
    let number = |key: &str| query.get(key).and_then(|value| value.parse::<i64>().ok());
    let optional_parent = || number("parent").filter(|parent| *parent > 0);
    let title = || query.get("title").map(|title| title.trim().to_string());

    // The new tab page's Customise choices are settings, not library
    // changes (decision 50).
    if let (Page::Start, Some("sections")) = (page, query.get("op").map(String::as_str)) {
        let shown = |key: &str| query.get(key).is_some_and(|value| value == "1");
        // The clock is sent only by a page that offers it; without it the
        // clock stays as it was.
        let clock = query.get("clock").map(|value| value == "1");
        let sections = crate::services::settings::new_tab_sections().with_page_choices(
            clock,
            shown("favourites"),
            shown("recent"),
        );
        crate::services::settings::set_new_tab_sections(sections);
        return Some(());
    }
    let action: LibraryAction = match (page, query.get("op")?.as_str()) {
        (Page::History, "delete") => {
            let id = number("id")?;
            Box::new(move |library| library.delete_visit(id))
        }
        (Page::Bookmarks, "rename") => {
            let (id, title) = (number("id")?, title()?);
            Box::new(move |library| library.rename_node(id, &title))
        }
        (Page::Bookmarks, "delete") => {
            let id = number("id")?;
            Box::new(move |library| library.delete_node(id))
        }
        (Page::Bookmarks, "add-folder") => {
            let (parent, title) = (optional_parent(), title()?);
            Box::new(move |library| library.add_folder(parent, &title).map(|_| ()))
        }
        (Page::Bookmarks, "move") => {
            let (id, parent, position) = (
                number("id")?,
                optional_parent(),
                number("position")?.max(0) as usize,
            );
            Box::new(move |library| library.move_node(id, parent, position))
        }
        _ => return None,
    };
    with_library(action)
}

/// Parses `a=1&b=two%20words` (with `+` as space, as browsers send forms).
pub fn parse_query(query: &str) -> HashMap<String, String> {
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (percent_decode(key), percent_decode(value))
        })
        .collect()
}

/// Decodes `%XX` escapes and `+` as a space; malformed escapes and
/// invalid UTF-8 are kept as best as they can be.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let escaped = (bytes[index] == b'%')
            .then(|| {
                Some((
                    hex_value(*bytes.get(index + 1)?)?,
                    hex_value(*bytes.get(index + 2)?)?,
                ))
            })
            .flatten();
        match (bytes[index], escaped) {
            (_, Some((high, low))) => {
                decoded.push(high << 4 | low);
                index += 3;
            }
            (b'+', None) => {
                decoded.push(b' ');
                index += 1;
            }
            (byte, None) => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// The value of one hexadecimal digit.
fn hex_value(digit: u8) -> Option<u8> {
    (digit as char).to_digit(16).map(|value| value as u8)
}

/// The most recent visit of each site (host without "www."), newest
/// first, at most `limit` (decision 43: the new tab page shows each site
/// once).
fn one_per_site(visits: &[HistoryEntry], limit: usize) -> Vec<HistoryEntry> {
    let mut seen = std::collections::HashSet::new();
    visits
        .iter()
        // Sites only: local files stay out of the new tab page's list.
        .filter(|visit| visit.url.starts_with("https://") || visit.url.starts_with("http://"))
        .filter(|visit| seen.insert(crate::model::address_input::display_form(&visit.url)))
        .take(limit)
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {

    #[test]
    fn the_start_page_shows_each_site_once() {
        let visit = |id: i64, url: &str| crate::services::library::HistoryEntry {
            id,
            url: url.into(),
            title: String::new(),
            visited_at: id,
        };
        let visits = vec![
            visit(1, "https://www.example.com/a"),
            visit(2, "https://example.com/b"),
            visit(3, "https://news.example/x"),
            visit(4, "https://other.example/"),
        ];
        let ids: Vec<i64> = super::one_per_site(&visits, 2)
            .iter()
            .map(|v| v.id)
            .collect();
        assert_eq!(ids, vec![1, 3]);
    }

    use super::*;

    fn request<'a>(
        method: &'a str,
        page: &'a str,
        path: &'a str,
        from_internal_page: bool,
    ) -> Request<'a> {
        Request {
            method,
            page,
            path,
            query: HashMap::new(),
            from_internal_page,
            page_source: None,
        }
    }

    #[test]
    fn the_source_page_shows_the_tabs_source_and_runs_nothing() {
        let source = PageSource {
            address: "https://example.com/".to_string(),
            text: "<script>alert(1)</script>".to_string(),
        };
        let mut asked = request("GET", "source", "/", true);
        asked.page_source = Some(&source);
        let page = respond(&asked);
        assert_eq!(page.status, 200);
        assert!(page.content_type.starts_with("text/html"));
        let html = String::from_utf8(page.body).expect("text");
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(!html.contains("<script"));

        // Its policy allows the style sheet and nothing else; the other
        // pages keep theirs.
        assert_eq!(
            content_security_policy("source"),
            "default-src 'none'; style-src 'self'"
        );
        assert_eq!(content_security_policy("history"), CONTENT_SECURITY_POLICY);
        assert_eq!(
            respond(&request("GET", "source", "/wong-pages.css", true)).status,
            200
        );
        // No script, no data, no actions.
        assert_eq!(
            respond(&request("GET", "source", "/page.js", true)).status,
            404
        );
        assert_eq!(
            respond(&request("GET", "source", "/api/data", true)).status,
            404
        );
        assert_eq!(
            respond(&request("POST", "source", "/api/action", true)).status,
            404
        );

        // A tab without a kept source says so instead of showing one,
        // and a private window's page takes the private colours.
        let gone =
            String::from_utf8(respond(&request("GET", "source", "/", true)).body).expect("text");
        assert!(gone.contains(r#"<p class="source-gone">"#));
        let mut private = request("GET", "source", "/", true);
        private.query.insert("private".to_string(), "1".to_string());
        private.page_source = Some(&source);
        let html = String::from_utf8(respond(&private).body).expect("text");
        assert!(html.contains(r#"<html class="private">"#));
    }

    #[test]
    fn the_history_cursor_is_a_time_and_an_id() {
        assert_eq!(history_cursor("1794564000.42"), Some((1_794_564_000, 42)));
        assert_eq!(history_cursor("1794564000"), None);
        assert_eq!(history_cursor("a.b"), None);
        assert_eq!(history_cursor(""), None);
    }

    #[test]
    fn pages_and_assets_are_served() {
        let page = respond(&request("GET", "history", "/", true));
        assert_eq!(page.status, 200);
        assert!(page.content_type.starts_with("text/html"));
        assert_eq!(
            respond(&request("GET", "bookmarks", "/wong-pages.css", true)).status,
            200
        );
        // Every page, the new tab page included, uses the shared sheet;
        // the old Quiet Graphite sheet is gone.
        assert_eq!(
            respond(&request("GET", "start", "/wong-pages.css", true)).status,
            200
        );
        assert_eq!(
            respond(&request("GET", "start", "/style.css", true)).status,
            404
        );
        assert_eq!(
            respond(&request("GET", "bookmarks", "/page.js", true)).body,
            BOOKMARKS_JS.as_bytes()
        );
    }

    #[test]
    fn the_start_page_is_served() {
        assert_eq!(
            respond(&request("GET", "start", "/", true)).body,
            START_HTML.as_bytes()
        );
        assert_eq!(
            respond(&request("GET", "start", "/api/data", false)).status,
            403
        );
    }

    #[test]
    fn the_start_page_is_one_page_script_on_the_shared_sheet() {
        assert!(START_HTML.contains(r#"href="wong-pages.css""#));
        assert!(START_HTML.contains(r#"src="page.js""#));
        assert!(START_HTML.contains(r#"<body class="wong-page start-page">"#));
        assert_eq!(
            respond(&request("GET", "start", "/page.js", true)).body,
            START_JS.as_bytes()
        );
        // The clock and favourites options live in the page script now.
        for path in ["/options.js", "/options.css"] {
            assert_eq!(respond(&request("GET", "start", path, true)).status, 404);
        }
        // The script reads every option it is sent, and the shared sheet
        // has the page's rules.
        for key in [
            "sections.clock",
            "sections.favourites",
            "sections.recent",
            "addressKeys",
            "searchShortcuts",
        ] {
            assert!(START_JS.contains(key), "start.js should read {key}");
        }
        let sheet = crate::services::internal_pages::page_style_sheet();
        for selector in [
            ".start-page",
            ".clock",
            ".search-card",
            ".favourite-tile",
            ".customise-card",
        ] {
            assert!(
                sheet.contains(selector),
                "wong-pages.css should style {selector}"
            );
        }
    }

    #[test]
    fn the_start_page_clock_is_rounded_bold_at_the_display_size() {
        let sheet = crate::services::internal_pages::page_style_sheet();
        let start = sheet
            .split_once("/* 5. The new tab page")
            .map(|(_, rest)| rest)
            .expect("the sheet has a new tab page section");
        assert!(start.contains("--type-display: 44px;"));
        assert!(
            start.contains("font: 700 var(--type-display)/var(--clock-line) var(--font-rounded);")
        );
    }

    #[test]
    fn a_private_window_gets_the_start_page_in_its_own_colours() {
        let mut private = request("GET", "start", "/", true);
        private.query.insert("private".into(), "1".into());
        let page = String::from_utf8(respond(&private).body).unwrap();
        assert!(page.contains(r#"<html class="private">"#));
        assert!(!START_HTML.contains(r#"class="private""#));
        // Only the new tab page has a private form.
        let mut history = request("GET", "history", "/", true);
        history.query.insert("private".into(), "1".into());
        assert_eq!(respond(&history).body, HISTORY_HTML.as_bytes());
    }

    #[test]
    fn site_icons_are_for_internal_pages_only_and_need_a_host() {
        assert_eq!(
            respond(&request("GET", "start", "/api/icon", false)).status,
            403
        );
        // No host named: nothing to look up, so no file is touched.
        assert_eq!(
            respond(&request("GET", "start", "/api/icon", true)).status,
            404
        );
        assert_eq!(
            respond(&request("POST", "start", "/api/icon", true)).status,
            404
        );
    }

    #[test]
    fn hosts_are_escaped_for_the_icon_address() {
        assert_eq!(
            percent_encode("docs.example-site.org"),
            "docs.example-site.org"
        );
        assert_eq!(percent_encode("[::1]"), "%5B%3A%3A1%5D");
        assert_eq!(percent_encode("a&b=c d"), "a%26b%3Dc%20d");
        assert_eq!(
            parse_query(&format!("host={}", percent_encode("ö&x")))["host"],
            "ö&x"
        );
    }

    #[test]
    fn unknown_pages_and_paths_are_not_found() {
        assert_eq!(respond(&request("GET", "settings", "/", true)).status, 404);
        assert_eq!(
            respond(&request("GET", "history", "/secret", true)).status,
            404
        );
    }

    #[test]
    fn websites_cannot_reach_the_api() {
        assert_eq!(
            respond(&request("GET", "history", "/api/data", false)).status,
            403
        );
        assert_eq!(
            respond(&request("POST", "history", "/api/action", false)).status,
            403
        );
    }

    #[test]
    fn actions_need_post_and_known_operations() {
        assert_eq!(
            respond(&request("GET", "history", "/api/action", true)).status,
            404
        );
        assert_eq!(
            respond(&request("POST", "history", "/api/action", true)).status,
            400
        );
    }

    #[test]
    fn query_strings_are_decoded() {
        let query = parse_query("op=rename&title=Haber%20Siteleri+%C3%A7ok&id=5&broken=%zz&end=%4");
        assert_eq!(query["title"], "Haber Siteleri çok");
        assert_eq!(query["id"], "5");
        assert_eq!(query["broken"], "%zz");
        assert_eq!(query["end"], "%4");
    }
}
