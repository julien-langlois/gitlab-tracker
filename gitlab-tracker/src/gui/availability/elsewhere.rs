//! The absences on the other pages (the MR page): who it waits on is away, or
//! about to be. Only with the project's setting on, and never for a GitLab
//! status that says "Busy" alone: the person may just be concentrating.

use super::*;
use crate::holidays::Calendars;
use crate::next_step::{Actor, NextStep};

/// Working days ahead from which an absence to come is warned about.
const SOON: i64 = 5;
/// Working days ahead from which it is shown beside the person's name.
const NEAR: i64 = 10;

/// How far ahead a due date's working days are counted, in days.
const HORIZON: i64 = 366;

/// The people's absences from today on, for the other pages.
#[derive(Debug, Clone)]
pub struct Absences {
    away: Vec<Away>,
    calendars: Calendars,
    today: NaiveDate,
}

/// Someone's next absence, or the one they are in: absences that follow each
/// other (a weekend or a holiday between them) are one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Next {
    pub first: NaiveDate,
    pub last: NaiveDate,
    /// The first working day after it.
    pub back: NaiveDate,
    /// Their working days before it, today included; none when away today.
    pub left: i64,
    /// Away today.
    pub now: bool,
}

impl Next {
    /// No time left for a review: away today, or from the next working day.
    pub fn too_late(&self) -> bool {
        self.left <= 1
    }

    /// "Away until Wed 16/12", "Away from Mon 21/12".
    pub fn text(&self) -> String {
        if self.now {
            tf("Away until {day}", &[("day", &day_text(self.last))])
        } else {
            tf("Away from {day}", &[("day", &day_text(self.first))])
        }
    }
}

/// What the MR page's banner says of the absences of who the MR waits on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    /// A line per person away.
    pub lines: Vec<String>,
    /// What it means for the MR.
    pub detail: Option<String>,
    /// Someone else could review: offer to see who.
    pub others: bool,
}

/// The login of a "Full Name (@login)" string, or the string.
fn login(display: &str) -> &str {
    super::super::widgets::split_person(display)
        .1
        .unwrap_or(display)
}

impl Absences {
    pub fn new(all: &[Away], places: &Places, today: NaiveDate) -> Absences {
        let mut away: Vec<Away> = all
            .iter()
            .filter(|a| a.source != Source::Busy && a.last >= today)
            .cloned()
            .collect();
        away.sort_by_key(|a| (a.first, a.last));
        // The holidays up to a few weeks after the last one (when they are
        // back), and over the due dates counted.
        let end = away
            .iter()
            .map(|a| a.last)
            .fold(today + Duration::days(HORIZON), NaiveDate::max);
        let calendars = Calendars::new(
            places.team.clone(),
            places.people.iter().cloned().collect(),
            today,
            end + Duration::days(60),
            &places.locale,
        );
        Absences {
            away,
            calendars,
            today,
        }
    }

    /// The absence `who` (a login, or "Full Name (@login)") is in, else the
    /// next one; one on days they do not work anyway is none.
    fn next(&self, who: &str) -> Option<Next> {
        let login = login(who);
        let works = |day: NaiveDate| self.calendars.working(Some(login), day);
        // Nobody is off a whole year round: a bound for the search.
        let working_from = |day: NaiveDate| day.iter_days().take(366).find(|d| works(*d));
        let mut found: Option<(NaiveDate, NaiveDate)> = None;
        for a in self.away.iter().filter(|a| a.login == login) {
            match &mut found {
                None => {
                    let start = a.first.max(self.today);
                    if working_from(start).is_some_and(|d| d <= a.last) {
                        found = Some((a.first, a.last));
                    }
                }
                Some((_, last)) => {
                    let back = working_from(*last + Duration::days(1))?;
                    if a.first > back {
                        break;
                    }
                    *last = (*last).max(a.last);
                }
            }
        }
        let (first, last) = found?;
        let now = first <= self.today;
        // Told by the days they would have worked: not "from Saturday".
        let first = if now { first } else { working_from(first)? };
        let last = (0..=(last - first).num_days())
            .map(|n| last - Duration::days(n))
            .find(|d| works(*d))
            .unwrap_or(last)
            .max(self.today);
        Some(Next {
            first,
            last,
            back: working_from(last + Duration::days(1))?,
            left: self.calendars.working_days(Some(login), self.today, first),
            now,
        })
    }

    /// The absence to show beside `who`: now, or within two working weeks.
    pub fn near(&self, who: &str) -> Option<Next> {
        self.next(who).filter(|n| n.left <= NEAR)
    }

    /// The absence to warn about: now, or within a working week.
    fn soon(&self, who: &str) -> Option<Next> {
        self.next(who).filter(|n| n.left <= SOON)
    }

    /// The team's working days from today until `due` (excluded), weekends and
    /// public holidays left out; `None` once it is here, or too far to count.
    pub fn team_days_until(&self, due: NaiveDate) -> Option<i64> {
        (due > self.today && due <= self.today + Duration::days(HORIZON))
            .then(|| self.calendars.working_days(None, self.today, due))
    }

    /// The working days `who` has from today until `due` (excluded), the
    /// absences taken out; `None` when they are not away by then.
    pub fn days_until(&self, who: &str, due: NaiveDate) -> Option<i64> {
        self.team_days_until(due)?;
        let login = login(who);
        let whole = self.calendars.working_days(Some(login), self.today, due);
        let there = self
            .today
            .iter_days()
            .take_while(|d| *d < due)
            .filter(|d| self.calendars.working(Some(login), *d))
            .filter(|d| {
                !self
                    .away
                    .iter()
                    .any(|a| a.login == login && a.meets(*d, *d))
            })
            .count() as i64;
        (there < whole).then_some(there)
    }

    /// What to say of who `step` waits on; `None` when nobody is away soon.
    /// On my turn, only my own absence matters.
    pub fn notice(&self, step: &NextStep, me: Option<&str>) -> Option<Notice> {
        if !matches!(step.actor, Actor::Author | Actor::Reviewers | Actor::Merger) {
            return None;
        }
        if step.mine {
            let next = self.soon(me?)?;
            return Some(Notice {
                lines: vec![line(None, &next)],
                detail: (!next.now && next.left > 0).then(|| {
                    tn(
                        next.left as u64,
                        "{n} working day left for you to act.",
                        "{n} working days left for you to act.",
                    )
                }),
                others: false,
            });
        }
        let away: Vec<(&str, Next)> = step
            .people
            .iter()
            .filter_map(|p| Some((super::super::widgets::split_person(p).0, self.soon(p)?)))
            .collect();
        let (_, earliest) = away.iter().min_by_key(|(_, n)| (n.left, n.first))?;
        let reviewers = step.actor == Actor::Reviewers;
        let detail = if earliest.now {
            // With a reviewer still there, it can move.
            (away.len() == step.people.len())
                .then(|| tl("It will probably not move before then.").to_string())
        } else {
            (earliest.left > 0).then(|| {
                tn(
                    earliest.left as u64,
                    "{n} working day left before that.",
                    "{n} working days left before that.",
                )
            })
        };
        Some(Notice {
            lines: away.iter().map(|(name, n)| line(Some(name), n)).collect(),
            detail,
            others: reviewers,
        })
    }
}

/// "Alex Devries will be away from Mon 21/12 to Fri 25/12"; `None`: me.
fn line(name: Option<&str>, next: &Next) -> String {
    let (first, last, back) = (
        day_text(next.first),
        day_text(next.last),
        day_text(next.back),
    );
    let with = [
        ("name", name.unwrap_or_default()),
        ("first", first.as_str()),
        ("last", last.as_str()),
        ("back", back.as_str()),
    ];
    let text = match (name.is_some(), next.now, next.first == next.last) {
        (true, true, _) => "{name} is away until {last}, back {back}",
        (true, false, true) => "{name} will be away on {first}, back {back}",
        (true, false, false) => "{name} will be away from {first} to {last}",
        (false, true, _) => "You are away until {last}, back {back}",
        (false, false, true) => "You will be away on {first}, back {back}",
        (false, false, false) => "You will be away from {first} to {last}",
    };
    tf(text, &with)
}

/// The project's absences for the other pages: `None` with the setting off,
/// or while they are read.
pub fn elsewhere(g: &mut GuiApp, ctx: &egui::Context) -> Option<std::rc::Rc<Absences>> {
    if !g.app.config.use_absences {
        return None;
    }
    let all = absences(g, ctx)?;
    let places = places(g, ctx);
    let today = chrono::Local::now().date_naive();
    let key = (all, places, today);
    Some(g.memo.absences.get(&g.app.project_id, key.clone(), || {
        Absences::new(&key.0, &key.1, today)
    }))
}
