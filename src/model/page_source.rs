//! View Page Source (project decision 57, ADR 0036 "Developer tools and
//! View Source"): a page's source as text, in a tab of its own.
//!
//! The source is read from the document the tab already shows
//! ([`SERIALIZE_DOCUMENT_SCRIPT`]); wong makes no second request for it.
//! It is shown by one of wong's own pages, `wong://source/`, which this
//! module renders: the text escaped, in the system's monospaced font,
//! with line numbers, and nothing in it that runs or loads.
//!
//! Pure and tested; `services::internal_pages` keeps the source of each
//! source tab in memory and serves the page.

use crate::localization::{Text, text};

/// Returns the shown document as text: its doctype and its root element
/// as they are now. Run in a content world of wong's, out of the page's
/// reach.
pub const SERIALIZE_DOCUMENT_SCRIPT: &str = r#"(() => {
  const doctype = document.doctype
    ? new XMLSerializer().serializeToString(document.doctype) + "\n"
    : "";
  const root = document.documentElement;
  return doctype + (root ? root.outerHTML : "");
})()"#;

/// Most source text one tab shows, in bytes. A page beyond it is cut at
/// a line end and says so; the tab would otherwise hold, escape and lay
/// out a text nobody reads to its end.
pub const MAXIMUM_SOURCE_BYTES: usize = 4 * 1024 * 1024;

/// The source of one page, as a source tab keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageSource {
    /// The address of the page the source was read from.
    pub address: String,
    /// The document as text.
    pub text: String,
}

/// Whether the source of a page can be shown: websites and local files,
/// as loaded. Not wong's own pages (`wong://`), not an empty tab, and
/// not a page wong made in a site's place (an error explanation, the
/// reader), whose source would be wong's and not the site's.
pub fn can_view_source(scheme: Option<&str>, is_generated_page: bool) -> bool {
    let is_viewable_scheme = scheme.is_some_and(|scheme| {
        ["http", "https", "file"]
            .iter()
            .any(|viewable| scheme.eq_ignore_ascii_case(viewable))
    });
    is_viewable_scheme && !is_generated_page
}

/// The complete HTML of the source page: `source` when the tab still
/// has it, else a note that it is gone (a source tab reloaded after
/// wong was restarted, or `wong://source/` opened by hand). `is_private`
/// gives the page a private window's colours.
///
/// The page has no script and loads nothing but wong's shared style
/// sheet (`wong-pages.css`, ADR 0041); the source appears only as
/// escaped text.
pub fn render(source: Option<&PageSource>, is_private: bool) -> String {
    // On the root element, so the overscroll area is private too.
    let root_class = if is_private {
        r#" class="private""#
    } else {
        ""
    };
    let (title, content) = match source {
        Some(source) => (
            text(Text::SourcePageTitle).replace("{address}", &source.address),
            source_content(source),
        ),
        None => (
            text(Text::MenuViewPageSource).to_string(),
            format!(
                r#"<main class="page-column"><p class="source-gone">{}</p></main>"#,
                escape_html(text(Text::SourcePageGone))
            ),
        ),
    };
    format!(
        r#"<!doctype html>
<html{root_class}>
<head>
<meta charset="utf-8">
<title>{title}</title>
<link rel="stylesheet" href="wong-pages.css">
</head>
<body class="wong-page source">
{content}
</body>
</html>"#,
        title = escape_html(&title),
    )
}

/// The page's icon tile: angle brackets, the mark of code.
const SOURCE_TILE: &str = r#"<span class="icon-tile" aria-hidden="true"><svg class="glyph" viewBox="0 0 24 24"><path d="M9 7l-5 5 5 5M15 7l5 5-5 5"/></svg></span>"#;

/// The bar above the source (what it is the source of, how many lines)
/// and the source itself beside its line numbers.
fn source_content(source: &PageSource) -> String {
    let (shown, was_cut) = within_limit(&source.text);
    let line_count = shown.lines().count().max(1);
    let numbers: String = (1..=line_count)
        .map(|number| number.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    let lines_label = text(Text::SourcePageLines).replace("{count}", &line_count.to_string());
    let cut_note = if was_cut {
        format!(
            r#"<span class="source-note">{}</span>"#,
            escape_html(text(Text::SourcePageCut))
        )
    } else {
        String::new()
    };
    format!(
        r#"<header class="source-bar">{SOURCE_TILE}<div class="source-heading"><span class="source-label">{label}</span><span class="source-address">{address}</span></div>{cut_note}<span class="source-count">{lines}</span></header>
<div class="card source-card"><div class="source-code"><pre class="source-numbers" aria-hidden="true">{numbers}</pre><pre class="source-text">{text}</pre></div></div>"#,
        label = escape_html(text(Text::SourcePageLabel)),
        address = escape_html(&source.address),
        lines = escape_html(&lines_label),
        text = escape_html(shown),
    )
}

/// `text` when it is within [`MAXIMUM_SOURCE_BYTES`], else its start up
/// to the last line end inside the limit; and whether it was cut.
fn within_limit(text: &str) -> (&str, bool) {
    if text.len() <= MAXIMUM_SOURCE_BYTES {
        return (text, false);
    }
    let start = &text[..text.floor_char_boundary(MAXIMUM_SOURCE_BYTES)];
    let cut = start
        .rfind('\n')
        .map_or(start, |line_end| &start[..line_end]);
    (cut, true)
}

/// `text` with the five characters HTML gives meaning to escaped, so a
/// page's source shows as text and never becomes markup of wong's page.
fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(text: &str) -> PageSource {
        PageSource {
            address: "https://example.com/a?b=1&c=2".to_string(),
            text: text.to_string(),
        }
    }

    #[test]
    fn websites_and_local_files_have_a_source_to_show() {
        for scheme in ["http", "https", "HTTPS", "file"] {
            assert!(can_view_source(Some(scheme), false), "{scheme}");
        }
        for scheme in ["wong", "about", "data", "blob", "javascript"] {
            assert!(!can_view_source(Some(scheme), false), "{scheme}");
        }
        assert!(!can_view_source(None, false));
        // An error explanation or the reader is wong's page, not the
        // site's.
        assert!(!can_view_source(Some("https"), true));
    }

    #[test]
    fn the_source_is_shown_as_text_and_nothing_in_it_runs() {
        let html = render(
            Some(&source(
                "<!DOCTYPE html>\n<script>alert('x')</script>\n<img src=x onerror=\"y()\">",
            )),
            false,
        );
        // No element of the page's survives: every `<` of it is escaped.
        assert!(!html.contains("<script"));
        assert!(!html.contains("<img"));
        assert!(html.contains("&lt;script&gt;alert(&#39;x&#39;)&lt;/script&gt;"));
        assert!(html.contains("onerror=&quot;y()&quot;"));
        // The page itself has no script and loads only the style sheet.
        assert_eq!(html.matches("<link ").count(), 1);
        assert!(html.contains(r#"<link rel="stylesheet" href="wong-pages.css">"#));
        // The address is escaped where it is shown and in the title.
        assert!(html.contains("https://example.com/a?b=1&amp;c=2"));
        assert!(!html.contains("b=1&c=2"));
        assert!(html.contains(r#"<body class="wong-page source">"#));
        assert!(html.contains("<html>"));
    }

    #[test]
    fn every_line_gets_a_number() {
        let html = render(Some(&source("one\ntwo\nthree")), false);
        assert!(html.contains(">1\n2\n3</pre>"));
        assert!(html.contains(&text(Text::SourcePageLines).replace("{count}", "3")));
        // An empty document still shows one line.
        let empty = render(Some(&source("")), false);
        assert!(empty.contains(">1</pre>"));
    }

    #[test]
    fn a_private_window_gets_its_colours_and_a_lost_source_is_explained() {
        let private = render(Some(&source("x")), true);
        assert!(private.contains(r#"<html class="private">"#));
        let gone = render(None, false);
        assert!(gone.contains(r#"<p class="source-gone">"#));
        assert!(!gone.contains("source-code"));
    }

    #[test]
    fn a_very_long_source_is_cut_at_a_line_end_and_says_so() {
        let line = "ö".repeat(99) + "\n";
        let long = line.repeat(MAXIMUM_SOURCE_BYTES / line.len() + 10);
        let (shown, was_cut) = within_limit(&long);
        assert!(was_cut);
        assert!(shown.len() <= MAXIMUM_SOURCE_BYTES);
        assert!(shown.ends_with('ö'));
        assert!(render(Some(&source(&long)), false).contains(text(Text::SourcePageCut)));
        let (short, was_cut) = within_limit("short");
        assert_eq!((short, was_cut), ("short", false));
    }

    #[test]
    fn the_words_exist_in_both_languages() {
        use crate::localization::{Language, text_in};
        for language in Language::ALL {
            assert!(text_in(language, Text::SourcePageTitle).contains("{address}"));
            assert!(text_in(language, Text::SourcePageLines).contains("{count}"));
            assert!(!text_in(language, Text::SourcePageGone).is_empty());
            assert!(!text_in(language, Text::SourcePageCut).is_empty());
        }
    }
}
