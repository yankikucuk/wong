//! Reading and writing bookmarks in the "Netscape bookmark file" HTML
//! format, which Safari, Chrome, Firefox and Edge all export and import
//! (project decision 32, 8g).
//!
//! The format is loose HTML: folders are `<DT><H3>name</H3>` followed by a
//! `<DL>` list, bookmarks are `<DT><A HREF="...">name</A>`. The reader is a
//! small tolerant scanner rather than a full HTML parser: it only looks for
//! those tags, in any letter case, and ignores everything else. Only web
//! and wong:// addresses are imported; `javascript:` bookmarklets and other
//! schemes are dropped so an imported file can never run script.
//!
//! Pure Rust and tested.

use super::{BookmarkNode, NodeKind};

/// A bookmark or folder read from a file, before it gets library ids.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportedNode {
    /// Entities decoded; a bookmark without a name gets its address.
    pub title: String,
    /// `None` for folders.
    pub url: Option<String>,
    /// A folder's contents in file order; empty for bookmarks.
    pub children: Vec<ImportedNode>,
}

impl ImportedNode {
    /// Bookmarks in this node and below.
    pub fn bookmark_count(&self) -> usize {
        match self.url {
            Some(_) => 1,
            None => self.children.iter().map(ImportedNode::bookmark_count).sum(),
        }
    }
}

/// Deepest folder nesting kept on import. Folders below it are merged into
/// the folder at this depth, so their bookmarks survive but a hostile or
/// damaged file cannot make the recursive import, rendering and dropping
/// of the tree exhaust the main thread's stack.
pub const MAXIMUM_FOLDER_DEPTH: usize = 64;

/// Reads a bookmark file. Unknown markup is skipped, never an error.
pub fn parse(html: &str) -> Vec<ImportedNode> {
    let mut root: Vec<ImportedNode> = Vec::new();
    // Folders currently open (by `<DL>`), innermost last.
    let mut open_folders: Vec<ImportedNode> = Vec::new();
    // A folder whose `<H3>` was read and whose `<DL>` has not started yet.
    let mut pending_folder: Option<ImportedNode> = None;
    // `<DL>` lists opened below MAXIMUM_FOLDER_DEPTH and not yet closed.
    let mut flattened_lists = 0usize;
    let lower = html.to_ascii_lowercase();
    let mut position = 0;

    while let Some(offset) = lower[position..].find('<') {
        let start = position + offset;
        let Some(tag_end) = lower[start..].find('>').map(|end| start + end) else {
            break;
        };
        let tag = &lower[start + 1..tag_end];
        let tag_name: String = tag
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '/')
            .collect();
        position = tag_end + 1;

        match tag_name.as_str() {
            "h3" => {
                let Some(close) = lower[position..].find("</h3").map(|close| position + close)
                else {
                    break;
                };
                place_pending_folder(&mut pending_folder, &mut root, &mut open_folders);
                pending_folder = Some(ImportedNode {
                    title: decode_entities(html[position..close].trim()),
                    url: None,
                    children: Vec::new(),
                });
                position = close;
            }
            "dl" => {
                // The root list has no folder of its own.
                if let Some(folder) = pending_folder.take() {
                    if open_folders.len() < MAXIMUM_FOLDER_DEPTH {
                        open_folders.push(folder);
                    } else {
                        // Too deep: its contents join the current folder.
                        flattened_lists += 1;
                    }
                }
            }
            "/dl" if flattened_lists > 0 => {
                place_pending_folder(&mut pending_folder, &mut root, &mut open_folders);
                flattened_lists -= 1;
            }
            "/dl" => {
                place_pending_folder(&mut pending_folder, &mut root, &mut open_folders);
                if let Some(folder) = open_folders.pop() {
                    current_list(&mut root, &mut open_folders).push(folder);
                }
            }
            "a" => {
                let Some(close) = lower[position..].find("</a").map(|close| position + close)
                else {
                    break;
                };
                let original_tag = &html[start + 1..tag_end];
                let title = decode_entities(html[position..close].trim());
                position = close;
                let Some(url) = attribute(original_tag, "href").map(|url| decode_entities(&url))
                else {
                    continue;
                };
                if !is_importable(&url) {
                    continue;
                }
                place_pending_folder(&mut pending_folder, &mut root, &mut open_folders);
                let title = if title.is_empty() { url.clone() } else { title };
                current_list(&mut root, &mut open_folders).push(ImportedNode {
                    title,
                    url: Some(url),
                    children: Vec::new(),
                });
            }
            _ => {}
        }
    }
    // Files cut off before their closing tags keep what was read.
    place_pending_folder(&mut pending_folder, &mut root, &mut open_folders);
    while let Some(folder) = open_folders.pop() {
        current_list(&mut root, &mut open_folders).push(folder);
    }
    root
}

/// Writes `nodes` as a bookmark file other browsers can import.
pub fn render(nodes: &[BookmarkNode]) -> String {
    let mut html = String::from(
        "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n\
         <!-- This is an automatically generated file. It will be read and overwritten. -->\n\
         <META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n\
         <TITLE>Bookmarks</TITLE>\n\
         <H1>Bookmarks</H1>\n\
         <DL><p>\n",
    );
    render_list(nodes, 1, &mut html);
    html.push_str("</DL><p>\n");
    html
}

/// Writes the `<DT>` lines of `nodes`, indented for `depth`.
fn render_list(nodes: &[BookmarkNode], depth: usize, html: &mut String) {
    let indent = "    ".repeat(depth);
    for node in nodes {
        match (node.kind, &node.url) {
            (NodeKind::Folder, _) => {
                html.push_str(&format!(
                    "{indent}<DT><H3>{}</H3>\n{indent}<DL><p>\n",
                    escape(&node.title)
                ));
                render_list(&node.children, depth + 1, html);
                html.push_str(&format!("{indent}</DL><p>\n"));
            }
            (NodeKind::Bookmark, Some(url)) => {
                html.push_str(&format!(
                    "{indent}<DT><A HREF=\"{}\">{}</A>\n",
                    escape(url),
                    escape(&node.title)
                ));
            }
            (NodeKind::Bookmark, None) => {}
        }
    }
}

/// Puts the folder whose `<H3>` was read into the current list, when its
/// `<DL>` never came: an empty folder written without a list, or a file
/// cut short.
fn place_pending_folder(
    pending_folder: &mut Option<ImportedNode>,
    root: &mut Vec<ImportedNode>,
    open_folders: &mut [ImportedNode],
) {
    if let Some(folder) = pending_folder.take() {
        current_list(root, open_folders).push(folder);
    }
}

/// The list new nodes go into: the innermost open folder, or the root.
fn current_list<'a>(
    root: &'a mut Vec<ImportedNode>,
    open_folders: &'a mut [ImportedNode],
) -> &'a mut Vec<ImportedNode> {
    match open_folders.last_mut() {
        Some(folder) => &mut folder.children,
        None => root,
    }
}

/// The value of `name="..."` (or single quotes) inside a tag, any case.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut search_from = 0;
    while let Some(found) = lower[search_from..].find(name) {
        let start = search_from + found;
        search_from = start + name.len();
        // Must be a whole attribute name followed by `=`.
        let before_ok = start == 0 || lower.as_bytes()[start - 1].is_ascii_whitespace();
        let rest = lower[search_from..].trim_start();
        if !before_ok || !rest.starts_with('=') {
            continue;
        }
        let value_start = tag.len() - rest.len() + 1;
        let value = tag[value_start..].trim_start();
        let quote = value.chars().next()?;
        return if quote == '"' || quote == '\'' {
            value[1..]
                .find(quote)
                .map(|end| value[1..1 + end].to_string())
        } else {
            Some(value.split_whitespace().next().unwrap_or("").to_string())
        };
    }
    None
}

/// Whether an imported address is one wong keeps: web and wong://
/// addresses only, so no bookmark can run script (`javascript:`) or open
/// a local file.
fn is_importable(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    ["https://", "http://", "wong://"]
        .iter()
        .any(|scheme| lower.starts_with(scheme))
}

/// How far after an `&` the closing `;` of an entity is looked for:
/// enough for the named entities wong knows and for numeric ones.
const LONGEST_ENTITY_BYTES: usize = 10;

/// Decodes the entities bookmark files use (`&amp;`, `&lt;`, `&gt;`,
/// `&quot;`, `&apos;`, numeric ones); anything else stays as written.
fn decode_entities(text: &str) -> String {
    let mut decoded = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        decoded.push_str(&rest[..amp]);
        rest = &rest[amp..];
        // Looked for byte by byte, not in a slice of the text: a slice
        // that ends at a fixed byte can cut a character in half, which
        // panics (a title such as "Bahçe &amp; Çiçekçilik" did).
        let semicolon = rest
            .bytes()
            .take(LONGEST_ENTITY_BYTES)
            .position(|byte| byte == b';');
        let Some(semicolon) = semicolon else {
            decoded.push('&');
            rest = &rest[1..];
            continue;
        };
        let entity = &rest[1..semicolon];
        let character = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                u32::from_str_radix(&entity[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            _ if entity.starts_with('#') => entity[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match character {
            Some(character) => {
                decoded.push(character);
                rest = &rest[semicolon + 1..];
            }
            None => {
                decoded.push('&');
                rest = &rest[1..];
            }
        }
    }
    decoded.push_str(rest);
    decoded
}

/// Escapes text for an attribute value or element content.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entities_next_to_text_outside_ascii_are_decoded_without_a_panic() {
        // Byte 10 after the `&` falls inside `ç`, a Cyrillic and a CJK
        // character in turn.
        assert_eq!(
            decode_entities("Bahçe &amp; Çiçekçilik"),
            "Bahçe & Çiçekçilik"
        );
        assert_eq!(decode_entities("A & Б привет мир"), "A & Б привет мир");
        assert_eq!(
            decode_entities("&amp;日本語のブックマーク"),
            "&日本語のブックマーク"
        );
        assert_eq!(
            decode_entities("&日本語のブックマーク;"),
            "&日本語のブックマーク;"
        );
        assert_eq!(decode_entities("&#x130;stanbul &#39;"), "İstanbul '");
    }

    const SAFARI_STYLE: &str = r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
<HTML><META HTTP-EQUIV="Content-Type" CONTENT="text/html; charset=UTF-8">
<Title>Bookmarks</Title><H1>Bookmarks</H1>
<DT><H3 FOLDED>Favorites</H3>
<DL><p>
    <DT><A HREF="https://www.apple.com/" ADD_DATE="1">Apple</A>
    <DT><H3>Haberler &amp; Blog</H3>
    <DL><p>
        <DT><A href='https://bbc.com/'>BBC</A>
    </DL><p>
</DL><p>
<DT><A HREF="javascript:alert(1)">Bookmarklet</A>
<DT><A HREF="https://example.org/?a=1&amp;b=2"></A>
"#;

    #[test]
    fn folders_and_bookmarks_are_read() {
        let nodes = parse(SAFARI_STYLE);
        assert_eq!(nodes.len(), 2);
        assert_eq!(nodes[0].title, "Favorites");
        assert_eq!(
            nodes[0].children[0].url.as_deref(),
            Some("https://www.apple.com/")
        );
        assert_eq!(nodes[0].children[1].title, "Haberler & Blog");
        assert_eq!(nodes[0].children[1].children[0].title, "BBC");
        assert_eq!(nodes[0].bookmark_count(), 2);
    }

    #[test]
    fn scripts_are_dropped_and_empty_titles_use_the_address() {
        let nodes = parse(SAFARI_STYLE);
        assert!(
            nodes
                .iter()
                .all(|node| node.url.as_deref() != Some("javascript:alert(1)"))
        );
        assert_eq!(nodes[1].title, "https://example.org/?a=1&b=2");
    }

    #[test]
    fn export_then_import_round_trips() {
        let tree = vec![
            BookmarkNode {
                id: 1,
                kind: NodeKind::Folder,
                title: "İş <önemli>".into(),
                url: None,
                children: vec![BookmarkNode {
                    id: 2,
                    kind: NodeKind::Bookmark,
                    title: "Rust & Co".into(),
                    url: Some("https://rust-lang.org/?x=\"1\"".into()),
                    children: vec![],
                }],
            },
            BookmarkNode {
                id: 3,
                kind: NodeKind::Bookmark,
                title: "Wikipedia".into(),
                url: Some("https://www.wikipedia.org/".into()),
                children: vec![],
            },
        ];
        let imported = parse(&render(&tree));
        assert_eq!(imported[0].title, "İş <önemli>");
        assert_eq!(imported[0].children[0].title, "Rust & Co");
        assert_eq!(
            imported[0].children[0].url.as_deref(),
            Some("https://rust-lang.org/?x=\"1\"")
        );
        assert_eq!(
            imported[1].url.as_deref(),
            Some("https://www.wikipedia.org/")
        );
    }

    #[test]
    fn truncated_files_keep_what_was_read() {
        let nodes = parse("<DL><p><DT><H3>A</H3><DL><p><DT><A HREF=\"https://a.com/\">a</A>");
        assert_eq!(nodes[0].title, "A");
        assert_eq!(nodes[0].children.len(), 1);
    }

    #[test]
    fn very_deep_nesting_is_flattened_and_keeps_bookmarks() {
        let depth = 10_000;
        let mut html = String::from("<DL><p>");
        for level in 0..depth {
            html.push_str(&format!("<DT><H3>F{level}</H3><DL><p>"));
        }
        html.push_str("<DT><A HREF=\"https://deep.example/\">deep</A>");
        for _ in 0..depth {
            html.push_str("</DL><p>");
        }
        html.push_str("<DT><A HREF=\"https://after.example/\">after</A></DL>");

        let nodes = parse(&html);
        let mut node = &nodes[0];
        let mut levels = 1;
        while let Some(child) = node.children.iter().find(|child| child.url.is_none()) {
            node = child;
            levels += 1;
        }
        assert_eq!(levels, MAXIMUM_FOLDER_DEPTH);
        assert_eq!(nodes[0].bookmark_count(), 1);
        assert_eq!(nodes[1].url.as_deref(), Some("https://after.example/"));
    }

    #[test]
    fn numeric_entities_decode() {
        assert_eq!(
            decode_entities("&#305;&#x11F; &unknown; &"),
            "ığ &unknown; &"
        );
    }
}
