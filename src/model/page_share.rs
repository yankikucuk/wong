//! What is handed to the macOS share picker (project decision 57, ADR
//! 0036 "Share"): the address of the shown page, or of a link, and
//! sometimes the page's title beside it.
//!
//! Pure and tested; `ui::browser_window::page_sharing` shows the picker.

use super::address_input::display_form;
use super::page_menu::is_web_address;

/// Longest title that goes along as the subject, in characters.
const MAXIMUM_SUBJECT_LENGTH: usize = 200;

/// What one use of Share hands over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SharedItem {
    /// The web address that is shared.
    pub address: String,
    /// What the picker shows above its list for the shared item: the
    /// page's title where the title goes along, else the address in its
    /// short form. wong supplies it so the system has no reason to load
    /// the address itself to find one.
    pub heading: String,
    /// The page's title, for services that have a subject line (Mail,
    /// Messages). `None` when only the address may leave the window.
    pub subject: Option<String>,
}

/// What Share hands over for the page a tab shows: its address, and its
/// title as the subject in a standard window. `None` when the page is
/// not a website: wong's own pages, local files (sharing a `file:`
/// address would send the file itself) and empty tabs are not shared.
///
/// A private window shares the address alone. The title is what the
/// history would have kept of the visit; in a private window it stays
/// inside, and the person who shares decides what to write beside the
/// address.
pub fn page_item(address: Option<&str>, title: &str, is_private: bool) -> Option<SharedItem> {
    let address = address.filter(|address| is_web_address(address))?;
    let subject = if is_private {
        None
    } else {
        subject_from(title)
    };
    Some(SharedItem {
        address: address.to_string(),
        heading: subject.clone().unwrap_or_else(|| display_form(address)),
        subject,
    })
}

/// What Share hands over for a link on a page: the link's address,
/// nothing else. `None` for a link that is not a web address.
pub fn link_item(link: &str) -> Option<SharedItem> {
    is_web_address(link).then(|| SharedItem {
        address: link.to_string(),
        heading: display_form(link),
        subject: None,
    })
}

/// `title` as a subject: on one line, without control characters, cut at
/// [`MAXIMUM_SUBJECT_LENGTH`]; `None` when nothing is left.
fn subject_from(title: &str) -> Option<String> {
    let words: Vec<&str> = title
        .split(|character: char| character.is_whitespace() || character.is_control())
        .filter(|word| !word.is_empty())
        .collect();
    let subject: String = words
        .join(" ")
        .chars()
        .take(MAXIMUM_SUBJECT_LENGTH)
        .collect();
    (!subject.is_empty()).then_some(subject)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_shared_with_its_title_in_a_standard_window() {
        assert_eq!(
            page_item(Some("https://example.com/a?b=1"), " An\n article ", false),
            Some(SharedItem {
                address: "https://example.com/a?b=1".to_string(),
                heading: "An article".to_string(),
                subject: Some("An article".to_string()),
            })
        );
        // A page without a title is shared by its address alone, which
        // is then what the picker shows.
        let untitled = page_item(Some("http://example.com/"), "  ", false).expect("an item");
        assert_eq!(untitled.subject, None);
        assert_eq!(untitled.heading, display_form("http://example.com/"));
        let long = "word ".repeat(100);
        let subject = page_item(Some("https://example.com/"), &long, false)
            .and_then(|item| item.subject)
            .expect("a subject");
        assert_eq!(subject.chars().count(), MAXIMUM_SUBJECT_LENGTH);
    }

    #[test]
    fn a_private_window_shares_the_address_and_nothing_else() {
        assert_eq!(
            page_item(Some("https://example.com/secret"), "My account", true),
            Some(SharedItem {
                address: "https://example.com/secret".to_string(),
                heading: display_form("https://example.com/secret"),
                subject: None,
            })
        );
        // The title is nowhere in what is handed over.
        let item = page_item(Some("https://example.com/secret"), "My account", true);
        assert!(!format!("{item:?}").contains("My account"));
    }

    #[test]
    fn only_websites_are_shared() {
        for address in [
            "wong://history/",
            "wong://start/",
            "file:///Users/a/notes.html",
            "about:blank",
            "data:text/html,hi",
            "",
        ] {
            assert_eq!(page_item(Some(address), "Title", false), None, "{address}");
            assert_eq!(link_item(address), None, "{address}");
        }
        assert_eq!(page_item(None, "Title", false), None);
    }

    #[test]
    fn a_link_is_shared_by_its_address_alone() {
        assert_eq!(
            link_item("https://example.com/linked"),
            Some(SharedItem {
                address: "https://example.com/linked".to_string(),
                heading: display_form("https://example.com/linked"),
                subject: None,
            })
        );
    }
}
