//! The time each person of a project was not there (absences, public
//! holidays), to take out of what waited on them. Set on each [`crate::app::App`]
//! by the window, which reads the absences; empty in the terminal, where every
//! wait counts whole.

use chrono::{DateTime, Duration, Local, NaiveDate, TimeZone, Utc};
use std::collections::HashMap;

/// From a day's midnight to another's, in this machine's time zone.
type Span = (DateTime<Utc>, DateTime<Utc>);

/// When each person was off, by login.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DaysOff {
    /// Sorted, apart from each other.
    off: HashMap<String, Vec<Span>>,
    /// Who is away today (a public holiday alone is not), and their last day.
    away: HashMap<String, NaiveDate>,
}

/// The login of a "Full Name (@login)" display string, else the string.
pub fn login(display: &str) -> &str {
    display
        .split_once("(@")
        .map_or(display, |(_, rest)| rest.trim_end_matches(')'))
}

/// The midnight `day` starts at.
fn midnight(day: NaiveDate) -> DateTime<Utc> {
    let at = day.and_time(chrono::NaiveTime::MIN);
    Local
        .from_local_datetime(&at)
        .earliest()
        // Skipped by a change to summer time.
        .map_or_else(|| at.and_utc(), |at| at.with_timezone(&Utc))
}

fn days(minutes: i64) -> f64 {
    minutes.max(0) as f64 / (60.0 * 24.0)
}

/// `spans` cut to `from..to`.
fn cut(spans: &[Span], from: DateTime<Utc>, to: DateTime<Utc>) -> Vec<Span> {
    spans
        .iter()
        .map(|(a, b)| ((*a).max(from), (*b).min(to)))
        .filter(|(a, b)| a < b)
        .collect()
}

impl DaysOff {
    /// `off`: each person's days off, by login; `away`: the last day of those
    /// away today.
    #[cfg_attr(
        not(feature = "gui"),
        allow(dead_code, reason = "only the window reads the absences")
    )]
    pub fn new(
        off: impl IntoIterator<Item = (String, Vec<NaiveDate>)>,
        away: HashMap<String, NaiveDate>,
    ) -> DaysOff {
        let spans = |mut list: Vec<NaiveDate>| {
            list.sort_unstable();
            list.dedup();
            let mut spans: Vec<Span> = Vec::new();
            for day in list {
                let (from, to) = (midnight(day), midnight(day + Duration::days(1)));
                match spans.last_mut() {
                    Some((_, end)) if *end == from => *end = to,
                    _ => spans.push((from, to)),
                }
            }
            spans
        };
        DaysOff {
            off: off
                .into_iter()
                .filter(|(_, list)| !list.is_empty())
                .map(|(who, list)| (who, spans(list)))
                .collect(),
            away,
        }
    }

    /// The days (fractional) of `from..to` when none of `people` was there
    /// (logins, or "Full Name (@login)"); none without anyone.
    pub fn off<S: AsRef<str>>(&self, people: &[S], from: DateTime<Utc>, to: DateTime<Utc>) -> f64 {
        let mut people = people.iter().map(|p| login(p.as_ref()));
        let of = |who: &str| self.off.get(who).map(Vec::as_slice).unwrap_or_default();
        let Some(first) = people.next() else {
            return 0.0;
        };
        let mut all = cut(of(first), from, to);
        for who in people {
            all = all.iter().flat_map(|(a, b)| cut(of(who), *a, *b)).collect();
        }
        days(all.iter().map(|(a, b)| (*b - *a).num_minutes()).sum())
    }

    /// The last day of the absence `who` (as in [`DaysOff::off`]) is in today.
    pub fn away_until(&self, who: &str) -> Option<NaiveDate> {
        self.away.get(login(who)).copied()
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// The days off of `list` (login, "2026-12-07", "2026-12-11"); nobody is
    /// away today.
    pub fn days_off(list: &[(&str, &str, &str)]) -> DaysOff {
        let day = |text: &str| NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap();
        DaysOff::new(
            list.iter().map(|(who, first, last)| {
                let days = day(first).iter_days().take_while(|d| *d <= day(last));
                (who.to_string(), days.collect())
            }),
            HashMap::new(),
        )
    }

    fn at(day: &str, hour: i64) -> DateTime<Utc> {
        midnight(NaiveDate::parse_from_str(day, "%Y-%m-%d").unwrap()) + Duration::hours(hour)
    }

    #[test]
    fn the_days_off_are_taken_by_the_hour() {
        let off = days_off(&[("ann", "2026-12-07", "2026-12-11")]);
        let ann = ["Ann Lee (@ann)"];
        // Around the whole absence, inside it, before it, and over its start.
        assert_eq!(off.off(&ann, at("2026-12-01", 9), at("2026-12-14", 9)), 5.0);
        assert_eq!(
            off.off(&ann, at("2026-12-08", 0), at("2026-12-08", 12)),
            0.5
        );
        assert_eq!(off.off(&ann, at("2026-12-01", 9), at("2026-12-04", 9)), 0.0);
        assert_eq!(
            off.off(&ann, at("2026-12-06", 9), at("2026-12-07", 6)),
            0.25
        );
        // Someone nothing is known of, nobody, and a stretch the wrong way.
        assert_eq!(
            off.off(&["bob"], at("2026-12-01", 9), at("2026-12-14", 9)),
            0.0
        );
        assert_eq!(
            off.off::<&str>(&[], at("2026-12-01", 9), at("2026-12-14", 9)),
            0.0
        );
        assert_eq!(off.off(&ann, at("2026-12-14", 9), at("2026-12-01", 9)), 0.0);
    }

    #[test]
    fn a_wait_on_several_stops_only_when_all_are_off() {
        let off = days_off(&[
            ("ann", "2026-12-07", "2026-12-11"),
            ("bob", "2026-12-10", "2026-12-15"),
        ]);
        let (from, to) = (at("2026-12-01", 0), at("2026-12-20", 0));
        assert_eq!(off.off(&["ann", "bob"], from, to), 2.0);
        assert_eq!(off.off(&["ann", "bob", "cid"], from, to), 0.0);
    }
}
