//! The share of the team that is there, week by week: what the milestones'
//! forecast weighs its weeks with. A total for the team, never per person.

use super::*;
use crate::holidays::Calendars;

/// The weeks ahead counted; past them the team counts as whole.
const COMING: usize = 52;

/// The team's working days there over its weekdays, by week of seven days
/// around a day: 1 is everyone there, Monday to Friday.
#[derive(Debug, Clone, PartialEq)]
pub struct Strength {
    today: NaiveDate,
    /// The weeks before today, the last one first.
    past: Vec<f64>,
    /// The weeks from today on.
    coming: Vec<f64>,
}

impl Strength {
    /// For `people` (logins): `past` weeks back, and a year ahead. A GitLab
    /// status that says "Busy" alone is no absence here.
    pub fn new(
        all: &[Away],
        places: &Places,
        people: &[String],
        today: NaiveDate,
        past: usize,
    ) -> Strength {
        let start = today - Duration::weeks(past as i64);
        let calendars = Calendars::new(
            places.team.clone(),
            places.people.iter().cloned().collect(),
            start,
            today + Duration::weeks(COMING as i64),
            &places.locale,
        );
        let team: Vec<(&str, Vec<&Away>)> = people
            .iter()
            .map(|login| {
                let away = all
                    .iter()
                    .filter(|a| a.login == *login && a.source != Source::Busy && a.last >= start)
                    .collect();
                (login.as_str(), away)
            })
            .collect();
        let share = |from: NaiveDate| {
            let days: Vec<NaiveDate> = from.iter_days().take(7).filter(|d| weekday(*d)).collect();
            let there = team
                .iter()
                .map(|(login, away)| {
                    days.iter()
                        .filter(|d| calendars.working(Some(login), **d))
                        .filter(|d| !away.iter().any(|a| a.meets(**d, **d)))
                        .count()
                })
                .sum::<usize>();
            match team.len() * days.len() {
                0 => 1.0,
                all => there as f64 / all as f64,
            }
        };
        Strength {
            today,
            past: (1..=past)
                .map(|w| share(today - Duration::weeks(w as i64)))
                .collect(),
            coming: (0..COMING)
                .map(|w| share(today + Duration::weeks(w as i64)))
                .collect(),
        }
    }

    /// The share there `ago` weeks back (0: the last seven days).
    pub fn past(&self, ago: usize) -> f64 {
        self.past.get(ago).copied().unwrap_or(1.0)
    }

    /// The share there `week` weeks ahead (0: the next seven days).
    pub fn coming(&self, week: usize) -> f64 {
        self.coming.get(week).copied().unwrap_or(1.0)
    }

    /// The share of the team's days off from today until `day`, by whole
    /// weeks.
    pub fn off_until(&self, day: NaiveDate) -> f64 {
        let weeks = ((day - self.today).num_days().max(1) as usize).div_ceil(7);
        1.0 - (0..weeks).map(|w| self.coming(w)).sum::<f64>() / weeks as f64
    }
}

/// The shown project's strength: `None` with the setting off, or while the
/// absences are read. Kept for [`strength_ready`].
pub fn strength(g: &mut GuiApp, ctx: &egui::Context) -> Option<std::rc::Rc<Strength>> {
    if !g.app.config.use_absences {
        return None;
    }
    let all = absences(g, ctx)?;
    let places = places(g, ctx);
    let people: Vec<String> = calendar::people(g).into_iter().map(|(l, _)| l).collect();
    // The day the forecast counts from.
    let today = Utc::now().date_naive();
    let key = (all, places, today);
    let read = g.memo.strength.get(&g.app.project_id, key.clone(), || {
        let past = super::super::milestones::WEEKS;
        Strength::new(&key.0, &key.1, &people, today, past)
    });
    let project = super::key(&g.app);
    g.availability.strength.insert(project, read.clone());
    Some(read)
}

/// The strength last worked out, for the rail's badges: they read nothing of
/// their own.
pub fn strength_ready(g: &GuiApp) -> Option<std::rc::Rc<Strength>> {
    let read = g.availability.strength.get(&super::key(&g.app))?;
    (g.app.config.use_absences && read.today == Utc::now().date_naive()).then(|| read.clone())
}

/// Brings the strength up to date for the badges, once a page asked for the
/// project's absences: never the first to read them.
pub fn refresh_strength(g: &mut GuiApp, ctx: &egui::Context) {
    if g.availability.absences.contains_key(&super::key(&g.app)) {
        strength(g, ctx);
    }
}
