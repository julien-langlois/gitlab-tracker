//! Working time: the durations of the Statistics page can leave out the
//! weekends and the team's public holidays, so an MR opened on a Friday
//! evening does not carry the weekend in its time to merge.
//!
//! Days are UTC days: a duration is cut at UTC midnights. The holidays are
//! the team's (worked out by the binary from the project's place); this crate
//! only reads them.

use std::collections::BTreeSet;

use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

/// The days that are not worked: Saturdays, Sundays and `holidays`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkCalendar {
    /// The team's public holidays.
    pub holidays: BTreeSet<NaiveDate>,
}

impl WorkCalendar {
    /// A calendar with `holidays` off, besides the weekends.
    pub fn new(holidays: impl IntoIterator<Item = NaiveDate>) -> Self {
        Self {
            holidays: holidays.into_iter().collect(),
        }
    }

    /// Whether `day` is worked: Monday to Friday, not a public holiday.
    pub fn working(&self, day: NaiveDate) -> bool {
        day.weekday().number_from_monday() <= 5 && !self.holidays.contains(&day)
    }

    /// The hours from `from` to `to` that fall on working days; 0 when `to`
    /// is not after `from`.
    pub fn hours_between(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> f64 {
        if to <= from {
            return 0.0;
        }
        let mut seconds = 0_i64;
        let mut day = from.date_naive();
        let last = to.date_naive();
        while day <= last {
            if self.working(day) {
                let start = day.and_hms_opt(0, 0, 0).map(|t| t.and_utc());
                let (Some(start), Some(end)) = (start, start.map(|s| s + Duration::days(1))) else {
                    break;
                };
                let (a, b) = (start.max(from), end.min(to));
                if b > a {
                    seconds += (b - a).num_seconds();
                }
            }
            let Some(next) = day.succ_opt() else {
                break;
            };
            day = next;
        }
        seconds as f64 / 3600.0
    }
}

/// The hours from `from` to `to`: on working days only with a `calendar`, else
/// all of them. `None` when either is missing, does not parse, or `to` comes
/// first (a data anomaly).
pub fn hours(from: Option<&str>, to: Option<&str>, calendar: Option<&WorkCalendar>) -> Option<f64> {
    let from: DateTime<Utc> = from?.parse().ok()?;
    let to: DateTime<Utc> = to?.parse().ok()?;
    if to < from {
        return None;
    }
    Some(match calendar {
        Some(calendar) => calendar.hours_between(from, to),
        None => (to - from).num_seconds() as f64 / 3600.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> DateTime<Utc> {
        s.parse().unwrap()
    }

    #[test]
    fn the_weekend_is_left_out() {
        let calendar = WorkCalendar::default();
        // Friday 4 December 2026 17:00 → Monday 7 December 09:00: 7 h + 9 h.
        let worked = calendar.hours_between(at("2026-12-04T17:00:00Z"), at("2026-12-07T09:00:00Z"));
        assert!((worked - 16.0).abs() < 1e-9, "{worked}");
        // Within a day.
        let short = calendar.hours_between(at("2026-12-08T09:00:00Z"), at("2026-12-08T11:30:00Z"));
        assert!((short - 2.5).abs() < 1e-9);
        // Saturday to Sunday: nothing.
        assert_eq!(
            calendar.hours_between(at("2026-12-05T08:00:00Z"), at("2026-12-06T20:00:00Z")),
            0.0
        );
    }

    #[test]
    fn a_public_holiday_is_left_out_too() {
        let christmas = NaiveDate::from_ymd_opt(2026, 12, 25).unwrap();
        let calendar = WorkCalendar::new([christmas]);
        // Thursday 24 noon → Monday 28 noon: 12 h on the 24th, 12 h on the 28th.
        let worked = calendar.hours_between(at("2026-12-24T12:00:00Z"), at("2026-12-28T12:00:00Z"));
        assert!((worked - 24.0).abs() < 1e-9, "{worked}");
        assert!(!calendar.working(christmas));
    }

    #[test]
    fn hours_reads_both_ways() {
        let calendar = WorkCalendar::default();
        let (from, to) = (Some("2026-12-04T17:00:00Z"), Some("2026-12-07T09:00:00Z"));
        assert_eq!(hours(from, to, None), Some(64.0));
        assert_eq!(hours(from, to, Some(&calendar)), Some(16.0));
        assert_eq!(hours(to, from, None), None);
        assert_eq!(hours(None, to, None), None);
    }
}
