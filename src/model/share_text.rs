//! Text for sharing a page (project decision 39): the Markdown link that
//! Edit > Copy Address as Markdown puts on the clipboard.
//!
//! Pure Rust and tested.

/// `[title](url)`, with brackets in the title escaped and characters that
/// would end the link (spaces, parentheses) percent-encoded in the address.
/// An empty title uses the address as the link text.
pub fn markdown_link(title: &str, url: &str) -> String {
    let text = if title.trim().is_empty() {
        url
    } else {
        title.trim()
    };
    let escaped_text = text
        .replace('\\', "\\\\")
        .replace('[', "\\[")
        .replace(']', "\\]");
    let safe_url = url
        .replace(' ', "%20")
        .replace('(', "%28")
        .replace(')', "%29");
    format!("[{escaped_text}]({safe_url})")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_and_addresses_are_made_safe() {
        assert_eq!(
            markdown_link("Rust [book]", "https://a.org/x (1)"),
            "[Rust \\[book\\]](https://a.org/x%20%281%29)"
        );
        assert_eq!(
            markdown_link("  ", "https://a.org/"),
            "[https://a.org/](https://a.org/)"
        );
    }
}
