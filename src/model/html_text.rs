//! Text placed into HTML that wong builds itself: the source page, the
//! error pages and the reader.
//!
//! Each of those pages shows text that comes from outside wong (a site's
//! source, a failed address, the system's error message, an article's
//! title), so every such piece goes through [`escape_html`] and can never
//! become markup of wong's page. One function, kept here, so the three
//! pages cannot drift apart in what they escape.

/// `text` with the five characters HTML gives meaning to (`&`, `<`, `>`,
/// `"` and `'`) replaced by character references, so it is safe both as
/// element content and inside a quoted attribute value.
///
/// `&` is replaced first, so the references the later replacements add
/// are not escaped a second time.
pub fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_five_markup_characters_are_escaped() {
        assert_eq!(
            escape_html(r#"<a href="x" title='y'>Tom & Jerry</a>"#),
            "&lt;a href=&quot;x&quot; title=&#39;y&#39;&gt;Tom &amp; Jerry&lt;/a&gt;"
        );
    }

    #[test]
    fn existing_references_are_escaped_once_and_shown_as_written() {
        assert_eq!(escape_html("&lt;"), "&amp;lt;");
        assert_eq!(escape_html("&amp;"), "&amp;amp;");
    }

    #[test]
    fn plain_text_is_left_alone() {
        assert_eq!(escape_html(""), "");
        assert_eq!(
            escape_html("Çalışma alanı · 42 % done"),
            "Çalışma alanı · 42 % done"
        );
    }
}
