//! What the context menu of a web page offers (project decision 57, ADR
//! 0036 "Page context menu").
//!
//! WebKit builds a menu of its own for a right click on a page. wong
//! keeps the items that belong to the system (Look Up, Translate, Speech,
//! Services, spelling, the media controls), takes out the ones that would
//! act outside wong's tabs and rules (open a new window, download without
//! the download question, search in another app) and puts its own in
//! front: for a link, an image, a selection, or the page itself.
//!
//! Two things are known when the menu opens: what WebKit offers (its
//! items, told apart by their identifiers) and what was under the pointer
//! ([`Click`], reported by a small script in wong's own content world).
//! [`menu_entries`] decides the list from both. It is pure and tested;
//! `ui::browser_window::page_menu` builds the menu from it.

use serde::Deserialize;

use crate::localization::Text;

/// Longest address of a link or an image the menu acts on. Longer ones
/// (`data:` pictures, mostly) are treated as absent.
const MAXIMUM_ADDRESS_LENGTH: usize = 8192;

/// Longest selection that is searched for, in characters. A search for
/// more than a few lines is not what the menu item is for.
const MAXIMUM_SEARCH_LENGTH: usize = 300;

/// Longest link text kept as the name of a new bookmark, in characters.
const MAXIMUM_LINK_TEXT_LENGTH: usize = 120;

/// What was under the pointer when the menu was asked for, as the page
/// menu script reports it. The addresses are absolute.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Click {
    /// The address of the link under the pointer.
    #[serde(default)]
    pub link: Option<String>,
    /// The words of that link, for naming a bookmark.
    #[serde(default, rename = "linkText")]
    pub link_text: String,
    /// The address of the picture under the pointer.
    #[serde(default)]
    pub image: Option<String>,
    /// The text selected in the page.
    #[serde(default)]
    pub selection: String,
    /// Whether the pointer was over something the user types into.
    #[serde(default)]
    pub editable: bool,
}

impl Click {
    /// Reads the JSON the script posts. Anything else is no report. Empty
    /// and overlong addresses count as absent, and the texts are tidied,
    /// so nothing a page controls reaches a menu or a dialog unchecked.
    pub fn parse(json: &str) -> Option<Click> {
        let reported: Click = serde_json::from_str(json).ok()?;
        Some(Click {
            link: usable_address(reported.link),
            link_text: one_line(&reported.link_text, MAXIMUM_LINK_TEXT_LENGTH),
            image: usable_address(reported.image),
            selection: one_line(&reported.selection, MAXIMUM_SEARCH_LENGTH),
            editable: reported.editable,
        })
    }

    /// The link under the pointer when it is a web address: the only
    /// kind of link the menu opens, downloads or bookmarks.
    pub fn web_link(&self) -> Option<&str> {
        self.link.as_deref().filter(|link| is_web_address(link))
    }

    /// The picture under the pointer when it has a web address.
    pub fn web_image(&self) -> Option<&str> {
        self.image.as_deref().filter(|image| is_web_address(image))
    }
}

/// `address` when it is something to act on: not empty, not overlong and
/// free of control characters.
fn usable_address(address: Option<String>) -> Option<String> {
    address.filter(|address| {
        !address.is_empty()
            && address.len() <= MAXIMUM_ADDRESS_LENGTH
            && !address.chars().any(char::is_control)
    })
}

/// `text` on one line: runs of white space and control characters become
/// one space, the ends are trimmed and at most `limit` characters stay.
/// Also tidies the subject Share hands over (`page_share`).
pub fn one_line(text: &str, limit: usize) -> String {
    let words: Vec<&str> = text
        .split(|character: char| character.is_whitespace() || character.is_control())
        .filter(|word| !word.is_empty())
        .collect();
    words.join(" ").chars().take(limit).collect()
}

/// What is known about the tab the menu was opened in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PageState {
    /// The tab shows a website (http or https), which can be bookmarked.
    pub is_web_page: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    /// The menu is opened in a private window.
    pub is_private: bool,
    /// The page's source can be shown (`page_source::can_view_source`).
    pub can_view_source: bool,
    /// The page is inspectable (`developer_tools::pages_are_inspectable`):
    /// an item of WebKit's that opens developer tools may stay.
    pub is_inspectable: bool,
}

/// One of wong's own menu commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    OpenLinkInNewTab,
    OpenLinkInBackgroundTab,
    OpenLinkInPrivateWindow,
    DownloadLinkedFile,
    BookmarkLink,
    CopyLink,
    OpenImageInNewTab,
    SaveImage,
    /// WebKit's own item, kept for what it does and given wong's words.
    CopyImage,
    SearchSelection,
    /// WebKit's own item, kept for what it does and given wong's words.
    Copy,
    Back,
    Forward,
    Reload,
    BookmarkPage,
    SaveScreenshot,
    /// The macOS share picker, for the link under the pointer or else
    /// for the page (`model::page_share`).
    Share,
    /// The page's source as text in a new tab (`model::page_source`).
    ViewSource,
}

impl Command {
    /// Every command, for telling a chosen menu item's tag apart.
    pub const ALL: [Command; 18] = [
        Command::OpenLinkInNewTab,
        Command::OpenLinkInBackgroundTab,
        Command::OpenLinkInPrivateWindow,
        Command::DownloadLinkedFile,
        Command::BookmarkLink,
        Command::CopyLink,
        Command::OpenImageInNewTab,
        Command::SaveImage,
        Command::CopyImage,
        Command::SearchSelection,
        Command::Copy,
        Command::Back,
        Command::Forward,
        Command::Reload,
        Command::BookmarkPage,
        Command::SaveScreenshot,
        Command::Share,
        Command::ViewSource,
    ];

    /// The words on the menu item. [`Command::SearchSelection`]'s contain
    /// `{engine}`, the name of the default search engine.
    pub fn title(self) -> Text {
        match self {
            Command::OpenLinkInNewTab => Text::PageMenuOpenLinkInNewTab,
            Command::OpenLinkInBackgroundTab => Text::PageMenuOpenLinkInBackgroundTab,
            Command::OpenLinkInPrivateWindow => Text::PageMenuOpenLinkInPrivateWindow,
            Command::DownloadLinkedFile => Text::PageMenuDownloadLinkedFile,
            Command::BookmarkLink => Text::PageMenuBookmarkLink,
            Command::CopyLink => Text::PageMenuCopyLink,
            Command::OpenImageInNewTab => Text::PageMenuOpenImageInNewTab,
            Command::SaveImage => Text::PageMenuSaveImage,
            Command::CopyImage => Text::PageMenuCopyImage,
            Command::SearchSelection => Text::PageMenuSearchWith,
            Command::Copy => Text::MenuCopy,
            Command::Back => Text::MenuBack,
            Command::Forward => Text::MenuForward,
            Command::Reload => Text::ToolbarReload,
            Command::BookmarkPage => Text::PageMenuBookmarkPage,
            Command::SaveScreenshot => Text::MenuScreenshot,
            Command::Share => Text::MenuShare,
            Command::ViewSource => Text::MenuViewPageSource,
        }
    }

    /// The number a menu item carries as its tag.
    pub fn code(self) -> isize {
        Command::ALL
            .iter()
            .position(|command| *command == self)
            .unwrap_or(0) as isize
    }

    /// The command a menu item's tag names ([`Command::code`]); `None` for
    /// a tag that is not one, such as WebKit's own items.
    pub fn from_code(code: isize) -> Option<Command> {
        usize::try_from(code)
            .ok()
            .and_then(|index| Command::ALL.get(index).copied())
    }
}

/// One line of the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    /// An item wong adds and carries out itself.
    Own {
        command: Command,
        enabled: bool,
    },
    /// WebKit's item at `position` of its menu, which WebKit carries
    /// out. With `renamed`, it shows that command's words instead of
    /// WebKit's, so the menu speaks wong's language throughout.
    WebKit {
        position: usize,
        renamed: Option<Command>,
    },
    Separator,
}

/// One item of the menu WebKit built, as far as the decision needs it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WebKitItem {
    /// WebKit's name for what the item does (`WKMenuItemIdentifierCopy`);
    /// `None` for items without one (Services, a separator).
    pub identifier: Option<String>,
    pub is_separator: bool,
}

/// Items of WebKit's that act outside wong: they open a window that is
/// not one of wong's tabs, save a file without the download question,
/// search in another app or share what the pointer was over. Never shown.
const OUTSIDE_WONG: [&str; 9] = [
    "WKMenuItemIdentifierOpenLinkInNewWindow",
    "WKMenuItemIdentifierOpenImageInNewWindow",
    "WKMenuItemIdentifierOpenFrameInNewWindow",
    "WKMenuItemIdentifierOpenMediaInNewWindow",
    "WKMenuItemIdentifierDownloadLinkedFile",
    "WKMenuItemIdentifierDownloadImage",
    "WKMenuItemIdentifierDownloadMedia",
    "WKMenuItemIdentifierSearchWeb",
    "WKMenuItemIdentifierShareMenu",
];

/// Items of WebKit's that wong's own items stand in for, once wong knows
/// what was clicked.
const REPLACED_BY_OWN: [&str; 5] = [
    "WKMenuItemIdentifierOpenLink",
    "WKMenuItemIdentifierCopyLink",
    "WKMenuItemIdentifierGoBack",
    "WKMenuItemIdentifierGoForward",
    "WKMenuItemIdentifierReload",
];

/// Opens WebKit's developer tools on the page. Kept only on a page that
/// is inspectable. WebKit's public interface does not make it offer the
/// item, so it shows only where the system is set up to.
const INSPECT_ELEMENT: &str = "WKMenuItemIdentifierInspectElement";

/// Adds the page, with its address, to a note in the Notes app.
const QUICK_NOTE: [&str; 2] = [
    "WKMenuItemIdentifierAddHighlightToCurrentQuickNote",
    "WKMenuItemIdentifierAddHighlightToNewQuickNote",
];

/// WebKit's Copy, placed among the selection's items and given wong's
/// words ([`Command::Copy`]).
const COPY: &str = "WKMenuItemIdentifierCopy";
/// WebKit's Copy Image, placed among the picture's items and given
/// wong's words ([`Command::CopyImage`]).
const COPY_IMAGE: &str = "WKMenuItemIdentifierCopyImage";

/// Whether `address` is a web address (http or https): the only kind a
/// menu item opens, downloads or bookmarks. `wong://` pages, local files,
/// `javascript:`, `data:` and mail links are not.
pub fn is_web_address(address: &str) -> bool {
    let Some((scheme, rest)) = address.split_once(':') else {
        return false;
    };
    (scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
        && rest.starts_with("//")
}

/// The menu for a right click: `click` is what was under the pointer
/// (`None` when the script did not say, as on a PDF), `page` the tab,
/// `webkit` the menu WebKit built.
///
/// The order is: the link's items, the image's, the selection's, then
/// (only for a click on the page itself) the page's, then what is left of
/// WebKit's menu in WebKit's order. Without a report nothing is known
/// about the click, so wong adds nothing and only takes out what acts
/// outside it.
pub fn menu_entries(click: Option<&Click>, page: PageState, webkit: &[WebKitItem]) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    // Positions of WebKit items placed among wong's own.
    let mut placed: Vec<usize> = Vec::new();
    if let Some(click) = click {
        let position_of = |identifier: &str| {
            webkit
                .iter()
                .position(|item| item.identifier.as_deref() == Some(identifier))
        };
        add_group(&mut entries, link_entries(click));
        add_group(
            &mut entries,
            image_entries(click, position_of(COPY_IMAGE), &mut placed),
        );
        add_group(
            &mut entries,
            selection_entries(click, position_of(COPY), &mut placed),
        );
        let on_page_itself = click.link.is_none()
            && click.image.is_none()
            && click.selection.is_empty()
            && !click.editable;
        if on_page_itself {
            add_group(&mut entries, navigation_entries(page));
            add_group(&mut entries, page_entries(page));
        }
    }
    let kept: Vec<Entry> = webkit
        .iter()
        .enumerate()
        .filter(|(position, _)| !placed.contains(position))
        .filter(|(_, item)| item.is_separator || is_kept(item, click.is_some(), page))
        .map(|(position, item)| {
            if item.is_separator {
                Entry::Separator
            } else {
                Entry::WebKit {
                    position,
                    renamed: None,
                }
            }
        })
        .collect();
    add_group(&mut entries, kept);
    tidy_separators(entries)
}

/// Whether WebKit's `item` stays in the menu. `click_known` says whether
/// wong's own items are there to stand in for the ones they replace.
fn is_kept(item: &WebKitItem, click_known: bool, page: PageState) -> bool {
    let Some(identifier) = item.identifier.as_deref() else {
        return true;
    };
    if OUTSIDE_WONG.contains(&identifier) {
        return false;
    }
    // Developer tools only where the page may be inspected: with the
    // Developer switch on, outside private windows.
    if identifier == INSPECT_ELEMENT {
        return page.is_inspectable;
    }
    // A note in another app would keep the address of a page seen in a
    // private window.
    if page.is_private && QUICK_NOTE.contains(&identifier) {
        return false;
    }
    !(click_known && REPLACED_BY_OWN.contains(&identifier))
}

/// Appends `group` to `entries`, set apart by a separator.
fn add_group(entries: &mut Vec<Entry>, group: Vec<Entry>) {
    if group.is_empty() {
        return;
    }
    entries.push(Entry::Separator);
    entries.extend(group);
}

/// One of wong's own items, enabled.
fn own(command: Command) -> Entry {
    Entry::Own {
        command,
        enabled: true,
    }
}

/// The items for a link. Only a web link can be opened, downloaded or
/// bookmarked; any other link (`wong://`, `javascript:`, `mailto:`, a
/// local file) can only be copied.
fn link_entries(click: &Click) -> Vec<Entry> {
    let Some(link) = click.link.as_deref() else {
        return Vec::new();
    };
    if !is_web_address(link) {
        return vec![own(Command::CopyLink)];
    }
    vec![
        own(Command::OpenLinkInNewTab),
        own(Command::OpenLinkInBackgroundTab),
        own(Command::OpenLinkInPrivateWindow),
        Entry::Separator,
        own(Command::DownloadLinkedFile),
        own(Command::BookmarkLink),
        own(Command::CopyLink),
        own(Command::Share),
    ]
}

/// The items for a picture: opened and saved by wong when it has a web
/// address, copied by WebKit when WebKit offers that.
fn image_entries(click: &Click, copy_image: Option<usize>, placed: &mut Vec<usize>) -> Vec<Entry> {
    let Some(image) = click.image.as_deref() else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    if is_web_address(image) {
        entries.push(own(Command::OpenImageInNewTab));
        entries.push(own(Command::SaveImage));
    }
    if let Some(position) = copy_image {
        placed.push(position);
        entries.push(Entry::WebKit {
            position,
            renamed: Some(Command::CopyImage),
        });
    }
    entries
}

/// The items for selected text: a search with the default engine, and
/// WebKit's Copy when WebKit offers it.
fn selection_entries(click: &Click, copy: Option<usize>, placed: &mut Vec<usize>) -> Vec<Entry> {
    if click.selection.is_empty() {
        return Vec::new();
    }
    let mut entries = vec![own(Command::SearchSelection)];
    if let Some(position) = copy {
        placed.push(position);
        entries.push(Entry::WebKit {
            position,
            renamed: Some(Command::Copy),
        });
    }
    entries
}

/// Back, Forward and Reload, for a click on the page itself. Back and
/// Forward stay in the menu when there is nowhere to go, disabled, so the
/// menu keeps its shape.
fn navigation_entries(page: PageState) -> Vec<Entry> {
    vec![
        Entry::Own {
            command: Command::Back,
            enabled: page.can_go_back,
        },
        Entry::Own {
            command: Command::Forward,
            enabled: page.can_go_forward,
        },
        own(Command::Reload),
    ]
}

/// The items for the page itself: bookmark, screenshot, share and view
/// source, each where the page allows it.
fn page_entries(page: PageState) -> Vec<Entry> {
    let mut entries = Vec::new();
    if page.is_web_page {
        entries.push(own(Command::BookmarkPage));
    }
    entries.push(own(Command::SaveScreenshot));
    // Only a website has an address to share.
    if page.is_web_page {
        entries.push(own(Command::Share));
    }
    if page.can_view_source {
        entries.push(Entry::Separator);
        entries.push(own(Command::ViewSource));
    }
    entries
}

/// `entries` without separators at the ends or one after another.
fn tidy_separators(entries: Vec<Entry>) -> Vec<Entry> {
    let mut tidy: Vec<Entry> = Vec::new();
    for entry in entries {
        let repeats =
            entry == Entry::Separator && tidy.last().is_none_or(|last| *last == Entry::Separator);
        if !repeats {
            tidy.push(entry);
        }
    }
    if tidy.last() == Some(&Entry::Separator) {
        tidy.pop();
    }
    tidy
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOK_UP: &str = "WKMenuItemIdentifierLookUp";
    const TRANSLATE: &str = "WKMenuItemIdentifierTranslate";
    const SPEECH: &str = "WKMenuItemIdentifierSpeechMenu";

    /// An item WebKit calls `identifier`.
    fn named(identifier: &str) -> WebKitItem {
        WebKitItem {
            identifier: Some(identifier.to_string()),
            is_separator: false,
        }
    }

    /// A separator line of WebKit's menu.
    fn separator() -> WebKitItem {
        WebKitItem {
            identifier: None,
            is_separator: true,
        }
    }

    fn page() -> PageState {
        PageState {
            is_web_page: true,
            can_go_back: true,
            can_go_forward: false,
            is_private: false,
            can_view_source: true,
            is_inspectable: false,
        }
    }

    fn click_on_link(link: &str) -> Click {
        Click {
            link: Some(link.to_string()),
            ..Click::default()
        }
    }

    /// The commands of wong's own items, in order.
    fn own_commands(entries: &[Entry]) -> Vec<Command> {
        entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::Own { command, .. } => Some(*command),
                _ => None,
            })
            .collect()
    }

    /// The identifiers of the WebKit items that stay, in order.
    fn kept_identifiers<'a>(entries: &[Entry], webkit: &'a [WebKitItem]) -> Vec<&'a str> {
        entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::WebKit { position, .. } => webkit[*position].identifier.as_deref(),
                _ => None,
            })
            .collect()
    }

    /// What WebKit offers for a link, roughly.
    fn webkit_link_menu() -> Vec<WebKitItem> {
        vec![
            named("WKMenuItemIdentifierOpenLink"),
            named("WKMenuItemIdentifierOpenLinkInNewWindow"),
            named("WKMenuItemIdentifierDownloadLinkedFile"),
            named("WKMenuItemIdentifierCopyLink"),
            separator(),
            named("WKMenuItemIdentifierShareMenu"),
            separator(),
            named(INSPECT_ELEMENT),
            separator(),
            WebKitItem {
                identifier: None,
                is_separator: false,
            },
        ]
    }

    #[test]
    fn a_web_link_gets_the_open_items_and_webkits_window_items_go() {
        let webkit = webkit_link_menu();
        let entries = menu_entries(
            Some(&click_on_link("https://example.com/a")),
            page(),
            &webkit,
        );
        assert_eq!(
            own_commands(&entries),
            [
                Command::OpenLinkInNewTab,
                Command::OpenLinkInBackgroundTab,
                Command::OpenLinkInPrivateWindow,
                Command::DownloadLinkedFile,
                Command::BookmarkLink,
                Command::CopyLink,
                Command::Share,
            ]
        );
        // Only the item without an identifier (Services) is left of
        // WebKit's, after one separator.
        assert_eq!(
            entries[entries.len() - 2..],
            [
                Entry::Separator,
                Entry::WebKit {
                    position: 9,
                    renamed: None
                }
            ]
        );
        assert!(kept_identifiers(&entries, &webkit).is_empty());
        // No page items on a link.
        assert!(!own_commands(&entries).contains(&Command::Reload));
    }

    #[test]
    fn links_that_are_not_web_addresses_can_only_be_copied() {
        for link in [
            "wong://history/",
            "WONG://start/",
            "javascript:alert(1)",
            "mailto:a@example.com",
            "file:///Users/a/notes.html",
            "data:text/html,<p>hi",
            "blob:https://example.com/1",
            "https:example.com",
            "ftp://example.com/file",
            "example.com",
        ] {
            let entries = menu_entries(Some(&click_on_link(link)), page(), &[]);
            assert_eq!(own_commands(&entries), [Command::CopyLink], "{link}");
        }
        // What a command acts on is checked again, whatever the menu
        // showed.
        assert_eq!(click_on_link("wong://history/").web_link(), None);
        assert_eq!(
            click_on_link("https://example.com/a").web_link(),
            Some("https://example.com/a")
        );
        let picture = Click {
            image: Some("data:image/png;base64,AAAA".to_string()),
            ..Click::default()
        };
        assert_eq!(picture.web_image(), None);
        assert!(is_web_address("HTTPS://example.com/"));
        assert!(is_web_address("http://127.0.0.1:8080/"));
    }

    #[test]
    fn an_image_can_be_opened_saved_and_copied() {
        let webkit = [
            named("WKMenuItemIdentifierOpenImageInNewWindow"),
            named("WKMenuItemIdentifierDownloadImage"),
            named(COPY_IMAGE),
            separator(),
            named(LOOK_UP),
        ];
        let click = Click {
            image: Some("https://example.com/cat.png".to_string()),
            ..Click::default()
        };
        let entries = menu_entries(Some(&click), page(), &webkit);
        assert_eq!(
            entries,
            [
                own(Command::OpenImageInNewTab),
                own(Command::SaveImage),
                Entry::WebKit {
                    position: 2,
                    renamed: Some(Command::CopyImage)
                },
                Entry::Separator,
                Entry::WebKit {
                    position: 4,
                    renamed: None
                },
            ]
        );

        // A picture inside a link gets both groups, the link's first.
        let linked = Click {
            link: Some("https://example.com/".to_string()),
            ..click.clone()
        };
        let commands = own_commands(&menu_entries(Some(&linked), page(), &webkit));
        assert_eq!(commands[0], Command::OpenLinkInNewTab);
        assert!(commands.contains(&Command::SaveImage));

        // A picture written into the page (`data:`) can only be copied.
        let inline = Click {
            image: Some("data:image/png;base64,AAAA".to_string()),
            ..Click::default()
        };
        let entries = menu_entries(Some(&inline), page(), &webkit);
        assert!(own_commands(&entries).is_empty());
        assert_eq!(kept_identifiers(&entries, &webkit), [COPY_IMAGE, LOOK_UP]);
    }

    #[test]
    fn a_selection_is_searched_with_wongs_engine_not_webkits() {
        let webkit = [
            named(LOOK_UP),
            named(TRANSLATE),
            separator(),
            named("WKMenuItemIdentifierSearchWeb"),
            separator(),
            named(COPY),
            separator(),
            named(SPEECH),
        ];
        let click = Click {
            selection: "tab sleeping".to_string(),
            ..Click::default()
        };
        let entries = menu_entries(Some(&click), page(), &webkit);
        assert_eq!(
            entries,
            [
                own(Command::SearchSelection),
                Entry::WebKit {
                    position: 5,
                    renamed: Some(Command::Copy)
                },
                Entry::Separator,
                Entry::WebKit {
                    position: 0,
                    renamed: None
                },
                Entry::WebKit {
                    position: 1,
                    renamed: None
                },
                Entry::Separator,
                Entry::WebKit {
                    position: 7,
                    renamed: None
                },
            ]
        );
    }

    #[test]
    fn the_page_itself_gets_navigation_and_page_items() {
        let webkit = [
            named("WKMenuItemIdentifierGoBack"),
            named("WKMenuItemIdentifierGoForward"),
            named("WKMenuItemIdentifierReload"),
            separator(),
            named(INSPECT_ELEMENT),
        ];
        let entries = menu_entries(Some(&Click::default()), page(), &webkit);
        assert_eq!(
            entries,
            [
                Entry::Own {
                    command: Command::Back,
                    enabled: true
                },
                Entry::Own {
                    command: Command::Forward,
                    enabled: false
                },
                own(Command::Reload),
                Entry::Separator,
                own(Command::BookmarkPage),
                own(Command::SaveScreenshot),
                own(Command::Share),
                Entry::Separator,
                own(Command::ViewSource),
            ]
        );

        // With the Developer switch on, WebKit's Inspect Element stays
        // where WebKit put it; a private window never has it.
        let inspectable = PageState {
            is_inspectable: true,
            ..page()
        };
        let entries = menu_entries(Some(&Click::default()), inspectable, &webkit);
        assert_eq!(kept_identifiers(&entries, &webkit), [INSPECT_ELEMENT]);
        assert_eq!(
            entries.last(),
            Some(&Entry::WebKit {
                position: 4,
                renamed: None
            })
        );

        // A page that is not a website (a local file, one of wong's own
        // pages) cannot be bookmarked.
        let local = PageState {
            is_web_page: false,
            can_view_source: false,
            ..page()
        };
        let commands = own_commands(&menu_entries(Some(&Click::default()), local, &webkit));
        assert!(!commands.contains(&Command::BookmarkPage));
        assert!(!commands.contains(&Command::Share));
        assert!(!commands.contains(&Command::ViewSource));
        assert!(commands.contains(&Command::SaveScreenshot));
    }

    #[test]
    fn a_text_field_keeps_webkits_editing_items_and_gets_no_page_items() {
        let webkit = [
            named("WKMenuItemIdentifierSpellingMenu"),
            separator(),
            named("WKMenuItemIdentifierCut"),
            named(COPY),
            named("WKMenuItemIdentifierPaste"),
        ];
        let click = Click {
            editable: true,
            ..Click::default()
        };
        let entries = menu_entries(Some(&click), page(), &webkit);
        assert!(own_commands(&entries).is_empty());
        assert_eq!(
            kept_identifiers(&entries, &webkit),
            [
                "WKMenuItemIdentifierSpellingMenu",
                "WKMenuItemIdentifierCut",
                COPY,
                "WKMenuItemIdentifierPaste"
            ]
        );
    }

    #[test]
    fn without_a_report_only_what_acts_outside_wong_is_taken_out() {
        let webkit = webkit_link_menu();
        let entries = menu_entries(None, page(), &webkit);
        assert!(own_commands(&entries).is_empty());
        assert_eq!(
            kept_identifiers(&entries, &webkit),
            [
                "WKMenuItemIdentifierOpenLink",
                "WKMenuItemIdentifierCopyLink"
            ]
        );
        // The separators around the removed items do not pile up.
        assert_eq!(
            entries
                .iter()
                .filter(|entry| **entry == Entry::Separator)
                .count(),
            1
        );
        assert_ne!(entries.first(), Some(&Entry::Separator));
    }

    #[test]
    fn a_private_window_keeps_notes_out_of_the_menu() {
        let webkit = [named(QUICK_NOTE[0]), named(QUICK_NOTE[1]), named(LOOK_UP)];
        let click = Click {
            selection: "words".to_string(),
            ..Click::default()
        };
        let standard = menu_entries(Some(&click), page(), &webkit);
        assert_eq!(kept_identifiers(&standard, &webkit).len(), 3);
        let private = PageState {
            is_private: true,
            ..page()
        };
        let entries = menu_entries(Some(&click), private, &webkit);
        assert_eq!(kept_identifiers(&entries, &webkit), [LOOK_UP]);
        // The link items are the same in a private window; the window
        // decides where "Open Link in Private Window" opens.
        let link = menu_entries(Some(&click_on_link("https://a.example/")), private, &[]);
        assert!(own_commands(&link).contains(&Command::OpenLinkInPrivateWindow));
    }

    #[test]
    fn reports_are_read_from_the_script_json_and_tidied() {
        let click = Click::parse(
            r#"{"link":"https://example.com/a","linkText":"  Read\n more \t here ","image":null,"selection":" two\nlines ","editable":false}"#,
        )
        .expect("a report");
        assert_eq!(click.link.as_deref(), Some("https://example.com/a"));
        assert_eq!(click.link_text, "Read more here");
        assert_eq!(click.image, None);
        assert_eq!(click.selection, "two lines");
        assert!(!click.editable);

        assert_eq!(Click::parse("{}"), Some(Click::default()));
        assert_eq!(Click::parse("not json"), None);
        assert_eq!(Click::parse(r#"{"link":5}"#), None);

        // Empty, overlong and odd addresses count as absent; a long
        // selection is cut.
        let long = "a".repeat(MAXIMUM_ADDRESS_LENGTH + 1);
        let odd = Click::parse(&format!(
            r#"{{"link":"","image":"https://e.example/{long}","selection":"{}"}}"#,
            "word ".repeat(200)
        ))
        .expect("a report");
        assert_eq!(odd.link, None);
        assert_eq!(odd.image, None);
        assert_eq!(odd.selection.chars().count(), MAXIMUM_SEARCH_LENGTH);
        let control = Click::parse(r#"{"link":"https://e.example/\u0000x"}"#).expect("a report");
        assert_eq!(control.link, None);
    }

    #[test]
    fn command_codes_round_trip_and_every_command_has_words() {
        use crate::localization::{Language, text_in};
        for command in Command::ALL {
            assert_eq!(Command::from_code(command.code()), Some(command));
            for language in Language::ALL {
                assert!(!text_in(language, command.title()).is_empty());
            }
        }
        assert_eq!(Command::from_code(-1), None);
        assert_eq!(Command::from_code(Command::ALL.len() as isize), None);
        assert!(text_in(Language::English, Text::PageMenuSearchWith).contains("{engine}"));
        assert!(text_in(Language::Turkish, Text::PageMenuSearchWith).contains("{engine}"));
    }
}
