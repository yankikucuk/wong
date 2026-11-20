//! Live folders (project decision 39), like Zen's: a sidebar folder whose
//! entries come from a source on the web, refreshed by wong.
//!
//! Two kinds of source: a news feed (RSS or Atom) and a public GitHub
//! repository's open issues or pull requests. This is the first place wong
//! makes network requests of its own, so the rules are strict: only the
//! addresses the user added are fetched, always over HTTPS, without cookies
//! or other stored credentials (`own_requests`), and Settings lists every
//! address wong contacts. GitHub is read through its REST API; when the
//! user signed in to GitHub (`github_auth`, decision 42) their token goes
//! with those requests, so private repositories show too.
//!
//! This module is the model and the parsers, apart from AppKit and tested.

use serde::{Deserialize, Serialize};

/// Most entries a live folder shows.
pub const MAXIMUM_ITEMS: usize = 25;
/// Largest response wong reads (bytes); bigger ones are dropped.
pub const MAXIMUM_RESPONSE_BYTES: usize = 2 * 1024 * 1024;

/// Where a live folder's entries come from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Source {
    /// An RSS or Atom feed at `address`.
    Feed { address: String },
    /// Open issues of a GitHub repository ("owner/name").
    GitHubIssues { repository: String },
    /// Open pull requests of a GitHub repository ("owner/name").
    GitHubPullRequests { repository: String },
}

impl Source {
    /// The address wong requests for this source.
    pub fn request_address(&self) -> String {
        match self {
            Source::Feed { address } => address.clone(),
            Source::GitHubIssues { repository } | Source::GitHubPullRequests { repository } => {
                format!("https://api.github.com/repos/{repository}/issues?state=open&per_page=50")
            }
        }
    }

    /// Reads a response body into entries.
    pub fn parse(&self, body: &[u8]) -> Result<Vec<Item>, ParseError> {
        match self {
            Source::Feed { .. } => parse_feed(body),
            Source::GitHubIssues { .. } => parse_github(body, false),
            Source::GitHubPullRequests { .. } => parse_github(body, true),
        }
    }

    /// A name for a new folder of this source when the user gives none.
    pub fn default_name(&self) -> String {
        match self {
            Source::Feed { address } => host_of(address).unwrap_or_else(|| address.clone()),
            Source::GitHubIssues { repository } | Source::GitHubPullRequests { repository } => {
                repository.clone()
            }
        }
    }
}

/// One live folder. Stored in the settings, shared by all windows; shown in
/// the sidebar of workspace `workspace`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveFolder {
    pub id: String,
    pub name: String,
    pub workspace: String,
    pub source: Source,
    #[serde(default)]
    pub collapsed: bool,
}

/// One entry: a title and the page it opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub title: String,
    pub address: String,
}

/// Why a response could not be read.
#[derive(Debug, PartialEq, Eq)]
pub enum ParseError {
    TooLarge,
    NotAFeed,
    NotGitHubIssues,
}

/// The live folders, as stored in the settings.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveFolders {
    pub list: Vec<LiveFolder>,
}

impl LiveFolders {
    /// Reads the stored list; anything unreadable gives an empty list.
    pub fn from_json(json: Option<&str>) -> LiveFolders {
        json.and_then(|json| serde_json::from_str(json).ok())
            .unwrap_or_default()
    }

    /// The list as stored in the settings.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// The live folder with `id`.
    pub fn get(&self, id: &str) -> Option<&LiveFolder> {
        self.list.iter().find(|folder| folder.id == id)
    }

    /// Adds `folder` at the end of the list.
    pub fn add(&mut self, folder: LiveFolder) {
        self.list.push(folder);
    }

    /// Removes the live folder with `id`, if there is one.
    pub fn remove(&mut self, id: &str) {
        self.list.retain(|folder| folder.id != id);
    }

    /// Renames the live folder with `id`; an unknown id changes nothing.
    pub fn rename(&mut self, id: &str, name: &str) {
        if let Some(folder) = self.list.iter_mut().find(|folder| folder.id == id) {
            folder.name = name.to_string();
        }
    }

    /// Opens or closes the live folder with `id` in the sidebar.
    pub fn toggle_collapsed(&mut self, id: &str) {
        if let Some(folder) = self.list.iter_mut().find(|folder| folder.id == id) {
            folder.collapsed = !folder.collapsed;
        }
    }

    /// A deleted workspace takes its live folders with it.
    pub fn forget_workspace(&mut self, workspace: &str) {
        self.list.retain(|folder| folder.workspace != workspace);
    }

    /// The live folders shown in `workspace`, in list order.
    pub fn in_workspace<'a>(&'a self, workspace: &'a str) -> impl Iterator<Item = &'a LiveFolder> {
        self.list
            .iter()
            .filter(move |folder| folder.workspace == workspace)
    }
}

/// Checks what the user typed for a feed: an `https` address with a host.
/// A bare host or path gets `https://` in front; `http` is refused, since a
/// feed fetched in the clear could be changed on the way.
pub fn feed_address(input: &str) -> Option<String> {
    let input = input.trim();
    let address = if input.contains("://") {
        input.to_string()
    } else {
        format!("https://{input}")
    };
    let rest = address.strip_prefix("https://")?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    (!host.is_empty() && host.contains('.') && !host.contains(char::is_whitespace))
        .then_some(address)
}

/// Checks what the user typed for a repository: "owner/name" or a
/// github.com address of one. Returns "owner/name".
pub fn github_repository(input: &str) -> Option<String> {
    let input = input.trim().trim_end_matches('/');
    let path = input
        .strip_prefix("https://github.com/")
        .or_else(|| input.strip_prefix("http://github.com/"))
        .or_else(|| input.strip_prefix("github.com/"))
        .unwrap_or(input);
    let mut parts = path.split('/');
    let (owner, name) = (parts.next()?, parts.next()?);
    let name = name.strip_suffix(".git").unwrap_or(name);
    let valid = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || "-_.".contains(character))
    };
    (valid(owner) && valid(name)).then(|| format!("{owner}/{name}"))
}

/// The host of `address` without "www.", for naming a feed's folder.
fn host_of(address: &str) -> Option<String> {
    let rest = address.split_once("://")?.1;
    let host = rest.split(['/', '?', '#']).next()?;
    let host = host.strip_prefix("www.").unwrap_or(host);
    (!host.is_empty()).then(|| host.to_string())
}

/// Reads an RSS 2.0, RSS 1.0 (RDF) or Atom feed. Entries without an
/// `https`/`http` link are skipped.
pub fn parse_feed(body: &[u8]) -> Result<Vec<Item>, ParseError> {
    if body.len() > MAXIMUM_RESPONSE_BYTES {
        return Err(ParseError::TooLarge);
    }
    let text = std::str::from_utf8(body).map_err(|_| ParseError::NotAFeed)?;
    let document = roxmltree::Document::parse(text).map_err(|_| ParseError::NotAFeed)?;
    let root = document.root_element();
    let root_name = root.tag_name().name();
    if !matches!(root_name, "rss" | "feed" | "RDF") {
        return Err(ParseError::NotAFeed);
    }
    let items = root
        .descendants()
        .filter(|node| node.is_element() && matches!(node.tag_name().name(), "item" | "entry"))
        .filter_map(|entry| {
            let title = child_text(entry, "title").unwrap_or_default();
            let address = entry_link(entry)?;
            let title = if title.trim().is_empty() {
                address.clone()
            } else {
                collapse_whitespace(&title)
            };
            Some(Item { title, address })
        })
        .take(MAXIMUM_ITEMS)
        .collect();
    Ok(items)
}

/// An entry's link: RSS `<link>text</link>`, or Atom
/// `<link href rel="alternate">` (a link without `rel` counts as
/// alternate).
fn entry_link(entry: roxmltree::Node) -> Option<String> {
    let links = entry
        .children()
        .filter(|node| node.is_element() && node.tag_name().name() == "link");
    for link in links {
        let address = match link.attribute("href") {
            Some(href) if matches!(link.attribute("rel"), None | Some("alternate")) => {
                href.to_string()
            }
            Some(_) => continue,
            None => link.text().unwrap_or_default().trim().to_string(),
        };
        if address.starts_with("https://") || address.starts_with("http://") {
            return Some(address);
        }
    }
    None
}

/// All the text inside the first child element `name` of `node`,
/// markup left out: a title may hold CDATA or inline elements.
fn child_text(node: roxmltree::Node, name: &str) -> Option<String> {
    node.children()
        .find(|child| child.is_element() && child.tag_name().name() == name)
        .map(|child| {
            child
                .descendants()
                .filter(|part| part.is_text())
                .filter_map(|part| part.text())
                .collect()
        })
}

/// `text` on one line, every run of white space made one space: an entry
/// is one row of the sidebar.
fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// One entry of GitHub's issues list; pull requests carry `pull_request`.
#[derive(Deserialize)]
struct GitHubIssue {
    title: String,
    html_url: String,
    #[serde(default)]
    pull_request: Option<serde_json::Value>,
}

/// Reads GitHub's issues list, keeping pull requests (`pulls`) or plain
/// issues.
pub fn parse_github(body: &[u8], pulls: bool) -> Result<Vec<Item>, ParseError> {
    if body.len() > MAXIMUM_RESPONSE_BYTES {
        return Err(ParseError::TooLarge);
    }
    let issues: Vec<GitHubIssue> =
        serde_json::from_slice(body).map_err(|_| ParseError::NotGitHubIssues)?;
    Ok(issues
        .into_iter()
        .filter(|issue| issue.pull_request.is_some() == pulls)
        .filter(|issue| issue.html_url.starts_with("https://github.com/"))
        .map(|issue| Item {
            title: collapse_whitespace(&issue.title),
            address: issue.html_url,
        })
        .take(MAXIMUM_ITEMS)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rss_items_are_read() {
        let rss = br#"<?xml version="1.0"?>
            <rss version="2.0"><channel><title>Blog</title>
              <item><title>  First
                post </title><link>https://blog.example/1</link></item>
              <item><title>No link</title></item>
              <item><title></title><link>https://blog.example/3</link></item>
            </channel></rss>"#;
        assert_eq!(
            parse_feed(rss).unwrap(),
            vec![
                Item {
                    title: "First post".into(),
                    address: "https://blog.example/1".into()
                },
                Item {
                    title: "https://blog.example/3".into(),
                    address: "https://blog.example/3".into()
                },
            ]
        );
    }

    #[test]
    fn atom_entries_use_the_alternate_link() {
        let atom = br#"<feed xmlns="http://www.w3.org/2005/Atom">
              <entry><title type="html">Release</title>
                <link rel="self" href="https://feed.example/self"/>
                <link rel="alternate" href="https://feed.example/release"/></entry>
              <entry><title>Plain</title><link href="https://feed.example/plain"/></entry>
            </feed>"#;
        let items = parse_feed(atom).unwrap();
        assert_eq!(items[0].address, "https://feed.example/release");
        assert_eq!(items[1].address, "https://feed.example/plain");
    }

    #[test]
    fn other_documents_are_not_feeds() {
        assert_eq!(parse_feed(b"<html></html>"), Err(ParseError::NotAFeed));
        assert_eq!(parse_feed(b"not xml"), Err(ParseError::NotAFeed));
        let huge = vec![b' '; MAXIMUM_RESPONSE_BYTES + 1];
        assert_eq!(parse_feed(&huge), Err(ParseError::TooLarge));
    }

    #[test]
    fn feeds_are_capped() {
        let mut rss = String::from("<rss><channel>");
        for number in 0..40 {
            rss.push_str(&format!(
                "<item><title>{number}</title><link>https://a.example/{number}</link></item>"
            ));
        }
        rss.push_str("</channel></rss>");
        assert_eq!(parse_feed(rss.as_bytes()).unwrap().len(), MAXIMUM_ITEMS);
    }

    #[test]
    fn github_issues_and_pull_requests_are_told_apart() {
        let json = br#"[
            {"title":"Bug","html_url":"https://github.com/o/r/issues/1"},
            {"title":"Fix","html_url":"https://github.com/o/r/pull/2","pull_request":{}},
            {"title":"Odd","html_url":"https://elsewhere.example/3"}
        ]"#;
        let issues = parse_github(json, false).unwrap();
        let pulls = parse_github(json, true).unwrap();
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].title, "Bug");
        assert_eq!(pulls[0].address, "https://github.com/o/r/pull/2");
        assert_eq!(
            parse_github(br#"{"message":"Not Found"}"#, false),
            Err(ParseError::NotGitHubIssues)
        );
    }

    #[test]
    fn user_input_is_checked() {
        assert_eq!(
            feed_address("blog.example/feed.xml").as_deref(),
            Some("https://blog.example/feed.xml")
        );
        assert_eq!(feed_address("http://blog.example/feed"), None);
        assert_eq!(feed_address("localhost"), None);
        assert_eq!(
            github_repository("rust-lang/rust").as_deref(),
            Some("rust-lang/rust")
        );
        assert_eq!(
            github_repository("https://github.com/zen-browser/desktop/").as_deref(),
            Some("zen-browser/desktop")
        );
        assert_eq!(github_repository("owner"), None);
        assert_eq!(github_repository("own er/x"), None);
    }

    #[test]
    fn sources_name_their_address() {
        let feed = Source::Feed {
            address: "https://www.blog.example/feed".into(),
        };
        assert_eq!(feed.default_name(), "blog.example");
        let pulls = Source::GitHubPullRequests {
            repository: "o/r".into(),
        };
        assert_eq!(
            pulls.request_address(),
            "https://api.github.com/repos/o/r/issues?state=open&per_page=50"
        );
    }

    #[test]
    fn the_stored_list_round_trips() {
        let mut folders = LiveFolders::default();
        folders.add(LiveFolder {
            id: "a".into(),
            name: "News".into(),
            workspace: "main".into(),
            source: Source::Feed {
                address: "https://n.example/rss".into(),
            },
            collapsed: false,
        });
        let json = folders.to_json();
        assert!(json.contains(r#""kind":"feed""#));
        assert_eq!(LiveFolders::from_json(Some(&json)), folders);
        folders.toggle_collapsed("a");
        folders.rename("a", "Daily");
        assert_eq!(
            folders.get("a").map(|f| (f.collapsed, f.name.as_str())),
            Some((true, "Daily"))
        );
        folders.forget_workspace("main");
        assert!(folders.list.is_empty());
        assert_eq!(
            LiveFolders::from_json(Some("garbage")),
            LiveFolders::default()
        );
    }
}
