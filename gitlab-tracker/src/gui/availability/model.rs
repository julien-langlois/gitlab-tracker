//! What the Availability page shows, worked out of the project's people (the
//! Team page's), its absences, Code knowledge and its dates. Only "away" and
//! the days: never a reason.

use super::*;
use crate::holidays::{Calendars, Place};

/// Where an absence comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Source {
    /// Added on this machine (Settings › This project › Availability).
    Here,
    /// The person's GitLab status says so.
    Gitlab,
    /// Their GitLab status says "Busy", nothing more: perhaps at work. Counts
    /// on the Availability page only.
    Busy,
    /// An all-day event of the team calendar names them.
    Calendar,
}

/// The emoji of a GitLab status that say "away".
pub const AWAY_EMOJI: &[&str] = &[
    "palm_tree",
    "desert_island",
    "beach_umbrella",
    "beach_with_umbrella",
    "airplane",
    "airplane_departure",
];

/// The absence a GitLab status tells, from today until it clears (the day
/// before, when it clears at midnight), or today alone when it does not:
/// "busy", an away emoji, or a message with one of `words` (separated by
/// commas, any case). Only the days are kept.
pub fn away_of_status(
    login: &str,
    status: &gitlab_tracker_gitlab::gitlab::UserStatus,
    words: &str,
    today: NaiveDate,
) -> Option<Away> {
    let busy = status.availability.as_deref() == Some("busy");
    let emoji = status
        .emoji
        .as_deref()
        .is_some_and(|e| AWAY_EMOJI.contains(&e));
    let message = status.message.as_deref().unwrap_or_default().to_lowercase();
    let said = !message.is_empty()
        && words
            .split(',')
            .map(|w| w.trim().to_lowercase())
            .filter(|w| !w.is_empty())
            .any(|w| message.contains(&w));
    if !(busy || emoji || said) {
        return None;
    }
    let last = status
        .clear_status_at
        .as_deref()
        .and_then(|at| DateTime::parse_from_rfc3339(at).ok())
        .map(|at| (at.with_timezone(&chrono::Local) - Duration::seconds(1)).date_naive())
        .map_or(today, |day| day.max(today));
    Some(Away {
        login: login.to_string(),
        first: today,
        last,
        source: if emoji || said {
            Source::Gitlab
        } else {
            Source::Busy
        },
    })
}

/// Someone away from `first` to `last`, both included.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Away {
    pub login: String,
    pub first: NaiveDate,
    pub last: NaiveDate,
    pub source: Source,
}

impl Away {
    /// Whether it meets the days `from..=to`.
    pub fn meets(&self, from: NaiveDate, to: NaiveDate) -> bool {
        self.first <= to && from <= self.last
    }

    /// An absence as stored; `None` when its days do not read.
    pub fn from_stored(stored: &crate::state_db::Absence) -> Option<Away> {
        let day = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok();
        Some(Away {
            login: stored.login.clone(),
            first: day(&stored.first_day)?,
            last: day(&stored.last_day)?,
            source: Source::Here,
        })
    }

    pub fn to_stored(&self) -> crate::state_db::Absence {
        crate::state_db::Absence {
            login: self.login.clone(),
            first_day: self.first.format("%Y-%m-%d").to_string(),
            last_day: self.last.format("%Y-%m-%d").to_string(),
        }
    }
}

/// How far the page looks ahead.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Period {
    #[default]
    TwoWeeks,
    FourWeeks,
    /// Up to the next milestone's due date (one to six weeks).
    Milestone,
}

/// A person of the project and their absences in the period.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub login: String,
    pub name: String,
    pub away: Vec<Away>,
    /// Where they work from, when not where the team does.
    pub elsewhere: Option<Place>,
}

/// A date on the "Milestones and freezes" line.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub first: NaiveDate,
    pub last: NaiveDate,
    pub freeze: bool,
    pub text: String,
}

/// A review waiting on someone away in the period.
#[derive(Debug, Clone, PartialEq)]
pub struct Review {
    pub id: String,
    pub title: String,
    pub reviewer: String,
    pub away: (NaiveDate, NaiveDate),
    pub since: Option<DateTime<Utc>>,
    /// Who else knows its files (Code knowledge); `None` while it is read.
    pub others: Option<Vec<String>>,
}

/// A folder only someone away knows, that an open MR changes.
#[derive(Debug, Clone, PartialEq)]
pub struct Lonely {
    pub folder: String,
    pub name: String,
    pub away: (NaiveDate, NaiveDate),
    /// The open MRs that change it.
    pub mrs: Vec<String>,
    /// Who could learn it.
    pub helpers: Vec<String>,
}

/// A coming date, and the team's days left until it.
#[derive(Debug, Clone, PartialEq)]
pub struct Due {
    pub name: String,
    /// A deploy freeze's start, else a milestone's due date.
    pub freeze: bool,
    pub day: NaiveDate,
    /// The team's working days from today to the day before it.
    pub working_days: i64,
    /// The team's public holidays on weekdays until then: (day, name).
    pub holidays: Vec<(NaiveDate, String)>,
    /// The people's working days until then, and those they are away.
    pub person_days: i64,
    pub away_days: i64,
    /// Its open MRs (every open MR before a freeze), and those whose author
    /// or a reviewer still to approve is away before it.
    pub open: usize,
    pub waiting: usize,
    /// Who they wait on, by name.
    pub on: Vec<String>,
}

/// The page.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Model {
    pub days: Vec<NaiveDate>,
    pub lines: Vec<Line>,
    pub marks: Vec<Mark>,
    pub reviews: Vec<Review>,
    pub lonely: Vec<Lonely>,
    pub dues: Vec<Due>,
    /// Absences in the period, all sources.
    pub away_count: usize,
    /// The public holidays of the team and of the people working elsewhere.
    pub calendars: Calendars,
}

/// Where the public holidays come from: the team's place, the people working
/// from elsewhere, and the language their names are read in.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Places {
    pub team: Option<Place>,
    pub people: Vec<(String, Place)>,
    pub locale: String,
}

/// What the model is worked out of.
pub struct Input<'a> {
    pub app: &'a App,
    pub people: &'a [crate::gui::team::Person],
    pub knowledge: Option<&'a crate::owners::Knowledge>,
    pub freezes: &'a crate::freeze::Freezes,
    pub absences: &'a [Away],
    pub period: Period,
    pub places: &'a Places,
    pub now: DateTime<Utc>,
}

/// Whether `day` is a weekday (Monday to Friday).
pub fn weekday(day: NaiveDate) -> bool {
    day.weekday().number_from_monday() <= 5
}

/// The open milestones' due dates, soonest first.
fn milestones(app: &App, today: NaiveDate) -> Vec<(String, NaiveDate)> {
    let mut found: Vec<(String, NaiveDate)> = Vec::new();
    for mr in &app.mrs {
        let (Some(title), Some(due)) = (&mr.milestone, &mr.milestone_due_date) else {
            continue;
        };
        let Ok(day) = NaiveDate::parse_from_str(due, "%Y-%m-%d") else {
            continue;
        };
        if day >= today && !found.iter().any(|(t, _)| t == title) {
            found.push((title.clone(), day));
        }
    }
    found.sort_by_key(|(_, d)| *d);
    found
}

/// The login of a "Full Name (@login)" string, or the string.
fn login_of(display: &str) -> &str {
    display
        .rsplit_once("(@")
        .and_then(|(_, l)| l.strip_suffix(')'))
        .unwrap_or(display)
}

/// The model at `input.now`.
pub fn model(input: &Input<'_>) -> Model {
    let today = input.now.with_timezone(&chrono::Local).date_naive();
    let dates = milestones(input.app, today);
    let length = match input.period {
        Period::TwoWeeks => 14,
        Period::FourWeeks => 28,
        Period::Milestone => dates
            .first()
            .map_or(28, |(_, d)| (*d - today).num_days() + 1)
            .clamp(7, 42),
    };
    let end = today + Duration::days(length - 1);
    let days: Vec<NaiveDate> = today.iter_days().take(length as usize).collect();
    // The public holidays, over the period and up to the next dates.
    let reach = dates
        .iter()
        .take(2)
        .map(|(_, d)| *d)
        .fold(end, NaiveDate::max)
        + Duration::days(60);
    let calendars = Calendars::new(
        input.places.team.clone(),
        input.places.people.iter().cloned().collect(),
        today,
        reach,
        &input.places.locale,
    );

    // The people: the Team page's, and anyone with an absence added.
    let mut lines: Vec<Line> = input
        .people
        .iter()
        .filter(|p| !gitlab_tracker_gitlab::is_bot(&p.login))
        .map(|p| Line {
            login: p.login.clone(),
            name: if p.name.is_empty() {
                p.login.clone()
            } else {
                p.name.clone()
            },
            away: Vec::new(),
            elsewhere: None,
        })
        .collect();
    for a in input.absences {
        if !lines.iter().any(|l| l.login == a.login) {
            lines.push(Line {
                login: a.login.clone(),
                name: a.login.clone(),
                away: Vec::new(),
                elsewhere: None,
            });
        }
    }
    lines.sort_by_key(|l| l.name.to_lowercase());
    let mut away_count = 0;
    for line in &mut lines {
        line.away = input
            .absences
            .iter()
            .filter(|a| a.login == line.login && a.meets(today, end))
            .cloned()
            .collect();
        line.away.sort();
        away_count += line.away.len();
        line.elsewhere = calendars.elsewhere(&line.login).cloned();
    }
    let name_of = |login: &str| {
        lines
            .iter()
            .find(|l| l.login == login)
            .map_or_else(|| login.to_string(), |l| l.name.clone())
    };
    // When `login` is away between `from` and `to`: the first such absence.
    let away_in = |login: &str, from: NaiveDate, to: NaiveDate| {
        input
            .absences
            .iter()
            .filter(|a| a.login == login && a.meets(from, to))
            .map(|a| (a.first, a.last))
            .min()
    };

    // Milestones and freezes.
    let mut marks: Vec<Mark> = dates
        .iter()
        .filter(|(_, d)| *d <= end)
        .map(|(title, d)| Mark {
            first: *d,
            last: *d,
            freeze: false,
            text: tf("{milestone} due", &[("milestone", title)]),
        })
        .collect();
    let from = input.now;
    let to = (end + Duration::days(1))
        .and_hms_opt(0, 0, 0)
        .map_or(input.now, |d| d.and_utc());
    let mut freezes: Vec<NaiveDate> = Vec::new();
    for period in &input.freezes.periods {
        for w in period.windows(from, to) {
            let first = w.start.max(from).with_timezone(&chrono::Local).date_naive();
            let last = w
                .end
                .map_or(end, |e| e.with_timezone(&chrono::Local).date_naive())
                .min(end);
            freezes.push(w.start.with_timezone(&chrono::Local).date_naive());
            marks.push(Mark {
                first,
                last: last.max(first),
                freeze: true,
                text: tl("Freeze").to_string(),
            });
        }
    }
    // The freezes as one stretch where they meet.
    marks.sort_by_key(|m| (m.freeze, m.first));
    let mut merged: Vec<Mark> = Vec::new();
    for m in marks {
        match merged.last_mut() {
            Some(last) if last.freeze && m.freeze && m.first <= last.last + Duration::days(1) => {
                last.last = last.last.max(m.last);
            }
            _ => merged.push(m),
        }
    }
    let marks = merged;

    // Reviews waiting on someone away in the period.
    let knowers_of = |id: &str, without: &[&str], from: NaiveDate, to: NaiveDate| {
        input.knowledge.map(|k| {
            let mut areas: Vec<&crate::owners::Area> = k
                .areas
                .iter()
                .filter(|a| a.open.iter().any(|o| o == id))
                .collect();
            areas.sort_by_key(|a| std::cmp::Reverse(a.depth));
            let mut names: Vec<String> = Vec::new();
            for area in areas {
                for k in &area.knowers {
                    if without.contains(&k.login.as_str())
                        || away_in(&k.login, from, to).is_some()
                        || names.contains(&k.name)
                    {
                        continue;
                    }
                    names.push(k.name.clone());
                }
                if names.len() >= 2 {
                    break;
                }
            }
            names.truncate(2);
            names
        })
    };
    let mut reviews = Vec::new();
    for person in input.people {
        let Some(away) = away_in(&person.login, today, end) else {
            continue;
        };
        for w in &person.reviews {
            let author = login_of(&w.author);
            reviews.push(Review {
                id: w.id.clone(),
                title: w.title.clone(),
                reviewer: name_of(&person.login),
                away,
                since: w.since,
                others: knowers_of(&w.id, &[person.login.as_str(), author], away.0, away.1),
            });
        }
    }
    reviews.sort_by_key(|r| (r.away.0, r.since));

    // Folders only someone away knows, that an open MR changes.
    let mut lonely = Vec::new();
    if let Some(k) = input.knowledge {
        for area in &k.areas {
            if area.spread != crate::owners::Spread::One || area.open.is_empty() {
                continue;
            }
            // Counted once, at the highest such folder.
            let above = area
                .parent
                .as_deref()
                .and_then(|p| k.get(p))
                .is_some_and(|p| p.spread == crate::owners::Spread::One && !p.open.is_empty());
            let Some(knower) = area.knowers.first() else {
                continue;
            };
            if above {
                continue;
            }
            let Some(away) = away_in(&knower.login, today, end) else {
                continue;
            };
            lonely.push(Lonely {
                folder: area.folder.clone(),
                name: knower.name.clone(),
                away,
                mrs: area.open.clone(),
                helpers: area.helpers.iter().map(|(_, n)| n.clone()).collect(),
            });
        }
    }
    lonely.sort_by_key(|l| (l.away.0, l.folder.clone()));

    // The next dates: the next two milestones and the next freeze.
    let mut targets: Vec<(String, NaiveDate, bool)> = dates
        .iter()
        .take(2)
        .map(|(t, d)| (t.clone(), *d, false))
        .collect();
    if let Some(day) = freezes.iter().filter(|d| **d > today).min() {
        targets.push((tl("Deploy freeze").to_string(), *day, true));
    }
    targets.sort_by_key(|(_, d, _)| *d);
    let mut dues = Vec::new();
    for (name, day, freeze) in targets {
        let wd = calendars.working_days(None, today, day);
        let holidays: Vec<(NaiveDate, String)> = today
            .iter_days()
            .take_while(|d| *d < day)
            .filter(|d| weekday(*d))
            .filter_map(|d| calendars.holiday(None, d).map(|n| (d, n.to_string())))
            .collect();
        // Each person's working days, from where they work.
        let person_days: i64 = lines
            .iter()
            .map(|l| calendars.working_days(Some(&l.login), today, day))
            .sum();
        let away_days: i64 = lines
            .iter()
            .map(|l| {
                today
                    .iter_days()
                    .take_while(|d| *d < day)
                    .filter(|d| {
                        calendars.working(Some(&l.login), *d)
                            && input
                                .absences
                                .iter()
                                .any(|a| a.login == l.login && a.meets(*d, *d))
                    })
                    .count() as i64
            })
            .sum();
        let open: Vec<&crate::models::TrackedMr> = input
            .app
            .mrs
            .iter()
            .filter(|m| m.state == GitlabMrState::Opened)
            .filter(|m| freeze || m.milestone.as_deref() == Some(name.as_str()))
            .collect();
        let last = day - Duration::days(1);
        let mut on: Vec<String> = Vec::new();
        let waiting = open
            .iter()
            .filter(|m| {
                let mut who: Vec<&str> = vec![login_of(&m.author)];
                who.extend(
                    m.reviewers
                        .iter()
                        .map(|r| login_of(r))
                        .filter(|r| !m.approved_by.iter().any(|a| a == r)),
                );
                let away: Vec<&str> = who
                    .into_iter()
                    .filter(|l| away_in(l, today, last).is_some())
                    .collect();
                for l in &away {
                    let n = name_of(l);
                    if !on.contains(&n) {
                        on.push(n);
                    }
                }
                !away.is_empty()
            })
            .count();
        dues.push(Due {
            name,
            freeze,
            day,
            working_days: wd,
            holidays,
            person_days,
            away_days,
            open: open.len(),
            waiting,
            on,
        });
    }

    Model {
        days,
        lines,
        marks,
        reviews,
        lonely,
        dues,
        away_count,
        calendars,
    }
}
