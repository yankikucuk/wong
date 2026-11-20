//! Sharing setups as files (project decision 42), like Zen Share: a
//! workspace, a tab folder, a split view or a site's Boost can be exported
//! to a small JSON file and imported into another wong.
//!
//! The file holds only what the user chose to share: addresses, names and
//! looks. Never cookies, history or anything from the session beyond the
//! listed tabs. Imports are checked before anything is opened: only web
//! addresses (http/https) are kept, lists are capped, and a Boost's hidden
//! elements go through the same rules as when made in wong. A Boost's own
//! CSS is never shared: on someone else's site it could read form values
//! or draw a fake overlay (decision 46 audit), so exports leave it out and
//! imports drop it.
//! Pure and tested; `browser_window::share_actions` reads and writes files.

use serde::{Deserialize, Serialize};

use crate::model::site_styles::{
    ADJUSTMENT_RANGE, Boost, MAXIMUM_ZAPS, SiteStyle, is_safe_selector,
};
use crate::model::workspace_themes::Theme;

/// What a site's Boost looks like in a shared file: everything but the
/// user's own CSS (see the module documentation).
pub fn shareable_style(mut style: SiteStyle) -> SiteStyle {
    style.boost.css.clear();
    style
}

/// The format version written; files from newer versions are refused.
pub const VERSION: u32 = 1;
/// Most tabs one shared item may carry.
pub const MAXIMUM_TABS: usize = 100;
/// The file name extension (shown in the save panel).
pub const EXTENSION: &str = "wong";

/// One shared tab.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedTab {
    /// An http or https address; anything else is dropped on import.
    pub address: String,
    /// The user's own name for it, if any.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    /// Pinned in the window it was shared from.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
    /// The folder it is in, by name, inside a shared workspace.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub folder: String,
}

/// What a file shares.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Shared {
    /// A workspace with its look and its tabs.
    Workspace {
        name: String,
        #[serde(default)]
        symbol: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        color: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        theme: Option<Theme>,
        tabs: Vec<SharedTab>,
    },
    /// A tab folder and its tabs.
    Folder { name: String, tabs: Vec<SharedTab> },
    /// The tabs of a split view, two to four.
    SplitView { tabs: Vec<SharedTab> },
    /// One site's Boost and Zaps, without its own CSS.
    Boost { site: String, style: SiteStyle },
}

/// The whole file: the format [`VERSION`] it was written in, and what
/// it shares.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct ShareFile {
    version: u32,
    shared: Shared,
}

/// Why a file cannot be imported.
#[derive(Debug, PartialEq, Eq)]
pub enum ImportError {
    /// Not JSON, or not the shape of a shared file.
    NotAShareFile,
    /// Written by a newer wong, in a format this one does not know.
    TooNew,
    /// Nothing usable was left once the file was cleaned.
    Empty,
}

/// Writes `shared` as the file's text.
pub fn write(shared: Shared) -> String {
    serde_json::to_string_pretty(&ShareFile {
        version: VERSION,
        shared,
    })
    .unwrap_or_default()
}

/// Reads a file's text and cleans what it shares (see the module notes).
pub fn read(text: &str) -> Result<Shared, ImportError> {
    let file: ShareFile = serde_json::from_str(text).map_err(|_| ImportError::NotAShareFile)?;
    if file.version > VERSION {
        return Err(ImportError::TooNew);
    }
    let shared = match file.shared {
        Shared::Workspace {
            name,
            symbol,
            color,
            theme,
            tabs,
        } => Shared::Workspace {
            name: clean_text(&name),
            symbol,
            color,
            theme: theme.and_then(Theme::sanitized),
            tabs: clean_tabs(tabs),
        },
        Shared::Folder { name, tabs } => Shared::Folder {
            name: clean_text(&name),
            tabs: clean_tabs(tabs),
        },
        Shared::SplitView { tabs } => Shared::SplitView {
            tabs: clean_tabs(tabs).into_iter().take(4).collect(),
        },
        Shared::Boost { site, style } => Shared::Boost {
            site: site.trim().to_ascii_lowercase(),
            style: SiteStyle {
                boost: Boost {
                    brightness: style
                        .boost
                        .brightness
                        .clamp(-ADJUSTMENT_RANGE, ADJUSTMENT_RANGE),
                    contrast: style
                        .boost
                        .contrast
                        .clamp(-ADJUSTMENT_RANGE, ADJUSTMENT_RANGE),
                    saturation: style
                        .boost
                        .saturation
                        .clamp(-ADJUSTMENT_RANGE, ADJUSTMENT_RANGE),
                    css: String::new(),
                    ..style.boost
                },
                zaps: style
                    .zaps
                    .into_iter()
                    .filter(|selector| is_safe_selector(selector))
                    .take(MAXIMUM_ZAPS)
                    .collect(),
            },
        },
    };
    if is_empty(&shared) {
        return Err(ImportError::Empty);
    }
    Ok(shared)
}

/// Whether nothing worth importing is left: a workspace needs a name
/// (it may start without tabs), a folder a tab, a split view two tabs and
/// a Boost a site and a look.
fn is_empty(shared: &Shared) -> bool {
    match shared {
        Shared::Workspace { name, .. } => name.is_empty(),
        Shared::Folder { tabs, .. } => tabs.is_empty(),
        Shared::SplitView { tabs } => tabs.len() < 2,
        Shared::Boost { site, style } => site.is_empty() || style.is_empty(),
    }
}

/// Only web addresses, at most [`MAXIMUM_TABS`].
fn clean_tabs(tabs: Vec<SharedTab>) -> Vec<SharedTab> {
    tabs.into_iter()
        .filter(|tab| tab.address.starts_with("https://") || tab.address.starts_with("http://"))
        .map(|tab| SharedTab {
            title: clean_text(&tab.title),
            folder: clean_text(&tab.folder),
            ..tab
        })
        .take(MAXIMUM_TABS)
        .collect()
}

/// Names on one line, at most 100 characters.
fn clean_text(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(100)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(address: &str) -> SharedTab {
        SharedTab {
            address: address.into(),
            title: String::new(),
            pinned: false,
            folder: String::new(),
        }
    }

    #[test]
    fn files_round_trip() {
        let shared = Shared::Folder {
            name: "Reading".into(),
            tabs: vec![tab("https://a.example/"), tab("https://b.example/")],
        };
        let text = write(shared.clone());
        assert!(text.contains("\"type\": \"folder\""));
        assert_eq!(read(&text), Ok(shared));
    }

    #[test]
    fn only_web_addresses_are_imported() {
        let text = write(Shared::SplitView {
            tabs: vec![
                tab("https://a.example/"),
                tab("file:///etc/passwd"),
                tab("javascript:alert(1)"),
                tab("http://b.example/"),
            ],
        });
        let Ok(Shared::SplitView { tabs }) = read(&text) else {
            panic!("split view expected");
        };
        assert_eq!(tabs.len(), 2);
    }

    #[test]
    fn boosts_are_cleaned_and_empty_ones_refused() {
        let mut style = SiteStyle::default();
        style.boost.brightness = 400;
        style.boost.css = "input[value^=a] { background: url(https://x.example/a) }".into();
        style.zaps = vec!["#ad".into(), "x { } body {".into()];
        let text = write(Shared::Boost {
            site: " News.Example ".into(),
            style,
        });
        let Ok(Shared::Boost { site, style }) = read(&text) else {
            panic!("boost expected");
        };
        assert_eq!(site, "news.example");
        assert_eq!(style.boost.brightness, 50);
        assert_eq!(style.zaps, vec!["#ad".to_string()]);
        assert!(style.boost.css.is_empty(), "imported CSS must be dropped");
        let empty = write(Shared::Boost {
            site: "a.example".into(),
            style: SiteStyle::default(),
        });
        assert_eq!(read(&empty), Err(ImportError::Empty));
    }

    #[test]
    fn other_files_and_newer_versions_are_refused() {
        assert_eq!(read("{}"), Err(ImportError::NotAShareFile));
        let newer = write(Shared::Folder {
            name: "x".into(),
            tabs: vec![tab("https://a.example/")],
        })
        .replace("\"version\": 1", "\"version\": 99");
        assert_eq!(read(&newer), Err(ImportError::TooNew));
    }

    #[test]
    fn exports_leave_the_own_css_out() {
        let mut style = SiteStyle::default();
        style.boost.css = "body { color: red }".into();
        style.boost.contrast = 10;
        let shared = shareable_style(style);
        assert!(shared.boost.css.is_empty());
        assert_eq!(shared.boost.contrast, 10);
    }
}
