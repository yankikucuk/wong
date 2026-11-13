//! Which day a visit belongs to, for grouping history under day headings
//! ("Today", "Yesterday", then dates; decision 50). Pure and tested; the
//! caller passes the local time zone's offset from UTC.

/// Seconds in a day.
const DAY: i64 = 24 * 60 * 60;

/// How many calendar days before `now` the visit at `visited_at` was, in
/// the time zone `utc_offset` seconds ahead of UTC (0 = today).
pub fn days_ago(visited_at: i64, now: i64, utc_offset: i64) -> i64 {
    let day = |moment: i64| (moment + utc_offset).div_euclid(DAY);
    day(now) - day(visited_at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_follow_the_local_calendar() {
        // 2026-11-13 10:00 UTC; Istanbul is UTC+3.
        let now = 1_794_564_000;
        let istanbul = 3 * 60 * 60;
        assert_eq!(days_ago(now - 60, now, istanbul), 0);
        // 22:30 UTC the day before is already 01:30 today in Istanbul.
        assert_eq!(days_ago(now - 11 * 60 * 60 - 30 * 60, now, istanbul), 0);
        assert_eq!(days_ago(now - 11 * 60 * 60 - 30 * 60, now, 0), 1);
        assert_eq!(days_ago(now - 3 * DAY, now, istanbul), 3);
    }
}
