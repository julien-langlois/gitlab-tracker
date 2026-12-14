//! The team's working days week by week, and what takes some out: the
//! milestones' card under the forecast. Only who is away and for how long, as
//! on the calendar.

use super::*;
use crate::holidays::Calendars;

/// The weeks ahead worked out: more than a page shows.
pub(super) const WEEKS: usize = 8;

/// A calendar week of the team, Monday to Friday.
#[derive(Debug, Clone, PartialEq)]
pub struct Week {
    pub first: NaiveDate,
    pub last: NaiveDate,
    /// The person-days there, and those of the whole team.
    pub there: usize,
    pub total: usize,
    /// Who is away, and how many of the week's days: the longest first. A
    /// public holiday within an absence counts as the holiday.
    pub away: Vec<(String, usize)>,
    /// The public holidays, day by day, and for how many people.
    pub holidays: Vec<(String, usize)>,
}

/// The next [`WEEKS`] weeks of `people` (login, name), from the one of
/// `today` (the next one on a weekend).
pub(super) fn weeks(
    all: &[Away],
    places: &Places,
    people: &[(String, String)],
    today: NaiveDate,
) -> Vec<Week> {
    let mut monday = today - Duration::days(i64::from(today.weekday().num_days_from_monday()));
    if !weekday(today) {
        monday += Duration::weeks(1);
    }
    let calendars = Calendars::new(
        places.team.clone(),
        places.people.iter().cloned().collect(),
        monday,
        monday + Duration::weeks(WEEKS as i64),
        &places.locale,
    );
    (0..WEEKS as i64)
        .map(|week| {
            let first = monday + Duration::weeks(week);
            let mut away: Vec<(String, usize)> = Vec::new();
            let mut holidays: std::collections::BTreeMap<NaiveDate, (String, usize)> =
                Default::default();
            let mut off = 0;
            for (login, name) in people {
                let mut days = 0;
                for day in first.iter_days().take(5) {
                    if let Some(holiday) = calendars.holiday(Some(login), day) {
                        off += 1;
                        // A day is told once, by the team's name for it.
                        let name = calendars.holiday(None, day).unwrap_or(holiday);
                        holidays.entry(day).or_insert((name.to_string(), 0)).1 += 1;
                    } else if all
                        .iter()
                        .any(|a| a.login == *login && a.source != Source::Busy && a.meets(day, day))
                    {
                        days += 1;
                    }
                }
                if days > 0 {
                    off += days;
                    away.push((name.clone(), days));
                }
            }
            away.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            let total = people.len() * 5;
            Week {
                first,
                last: first + Duration::days(4),
                there: total - off,
                total,
                away,
                holidays: holidays.into_values().collect(),
            }
        })
        .collect()
}
