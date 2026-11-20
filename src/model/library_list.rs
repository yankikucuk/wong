//! What the library lists (decision 55, ADR 0034 step S6): its sections,
//! and how the history section is laid out under day headings.
//!
//! The library is a mode of the sidebar with three sections. Pure and
//! tested; `ui::browser_window::library_panel` reads the downloads, the
//! history and the bookmarks and draws the rows.

use super::history_days;

/// The library's sections, in the order its picker shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Downloads,
    History,
    Bookmarks,
}

impl Section {
    /// Every section, in picker order: a section's position is its index.
    pub const ALL: [Section; 3] = [Section::Downloads, Section::History, Section::Bookmarks];

    /// The section at `position` in the picker. A position that is out of
    /// range (a stored value from another version, a stray tag) is the
    /// first section.
    pub fn at(position: usize) -> Section {
        Section::ALL
            .get(position)
            .copied()
            .unwrap_or(Section::Downloads)
    }

    /// Where the section stands in the picker.
    pub fn position(self) -> usize {
        Section::ALL
            .iter()
            .position(|section| *section == self)
            .unwrap_or(0)
    }

    /// Whether the section has a search field above its list.
    pub fn is_searchable(self) -> bool {
        self == Section::History
    }
}

/// One line of the history section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryLine {
    /// A heading for the visits of one day: how many days ago it was (0
    /// is today), and the time of the day's first listed visit, for a
    /// date to be made from.
    Day { days_ago: i64, visited_at: i64 },
    /// The visit at this position in the list that was passed in.
    Visit(usize),
}

/// The lines of the history section for visits at `visit_times` (Unix
/// seconds, newest first): every visit in its order, with a heading
/// before the first visit of each day. `utc_offset` is the local time
/// zone's offset in seconds.
pub fn history_lines(visit_times: &[i64], now: i64, utc_offset: i64) -> Vec<HistoryLine> {
    let mut lines = Vec::with_capacity(visit_times.len() + 1);
    let mut shown_day = None;
    for (position, visited_at) in visit_times.iter().copied().enumerate() {
        let days_ago = history_days::days_ago(visited_at, now, utc_offset);
        if shown_day != Some(days_ago) {
            lines.push(HistoryLine::Day {
                days_ago,
                visited_at,
            });
            shown_day = Some(days_ago);
        }
        lines.push(HistoryLine::Visit(position));
    }
    lines
}

/// What a row calls a page: its title, or its address when the page has
/// no title.
pub fn row_title<'a>(title: &'a str, address: &'a str) -> &'a str {
    if title.trim().is_empty() {
        address
    } else {
        title
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 24 * 60 * 60;
    /// Noon on some day, in UTC.
    const NOON: i64 = 1_800_000_000 - 1_800_000_000 % DAY + DAY / 2;

    #[test]
    fn sections_keep_their_place_in_the_picker() {
        for (position, section) in Section::ALL.into_iter().enumerate() {
            assert_eq!(Section::at(position), section);
            assert_eq!(section.position(), position);
        }
        // Anything else is the first section.
        assert_eq!(Section::at(3), Section::Downloads);
        assert_eq!(Section::at(usize::MAX), Section::Downloads);
    }

    #[test]
    fn only_history_is_searched() {
        assert!(Section::History.is_searchable());
        assert!(!Section::Downloads.is_searchable());
        assert!(!Section::Bookmarks.is_searchable());
    }

    #[test]
    fn visits_are_listed_under_one_heading_per_day() {
        let visits = [NOON - 60, NOON - 3600, NOON - DAY, NOON - 3 * DAY];
        assert_eq!(
            history_lines(&visits, NOON, 0),
            [
                HistoryLine::Day {
                    days_ago: 0,
                    visited_at: NOON - 60
                },
                HistoryLine::Visit(0),
                HistoryLine::Visit(1),
                HistoryLine::Day {
                    days_ago: 1,
                    visited_at: NOON - DAY
                },
                HistoryLine::Visit(2),
                HistoryLine::Day {
                    days_ago: 3,
                    visited_at: NOON - 3 * DAY
                },
                HistoryLine::Visit(3),
            ]
        );
    }

    #[test]
    fn the_local_day_decides_the_heading() {
        // One hour before midnight UTC is already tomorrow two hours east.
        let late = NOON + 11 * 3600;
        let now = NOON + DAY;
        assert_eq!(
            history_lines(&[late], now, 0).first(),
            Some(&HistoryLine::Day {
                days_ago: 1,
                visited_at: late
            })
        );
        assert_eq!(
            history_lines(&[late], now, 2 * 3600).first(),
            Some(&HistoryLine::Day {
                days_ago: 0,
                visited_at: late
            })
        );
    }

    #[test]
    fn no_visits_make_no_lines() {
        assert!(history_lines(&[], NOON, 0).is_empty());
    }

    #[test]
    fn a_page_without_a_title_is_called_by_its_address() {
        assert_eq!(row_title("Example", "https://example.org/"), "Example");
        assert_eq!(
            row_title("", "https://example.org/"),
            "https://example.org/"
        );
        assert_eq!(
            row_title("  ", "https://example.org/"),
            "https://example.org/"
        );
    }
}
