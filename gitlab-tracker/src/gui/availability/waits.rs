//! The absences handed to each open project: the days off its waits leave out
//! (`App::days_off`), the absences Today writes beside who an MR waits on, and
//! the strength the rail's badges read. Brought up to date whatever the page:
//! the waits are told by Today, for every tab, and by the notifications.

use super::super::sessions::{syncing, SlotState, Tab};
use super::*;
use crate::days_off::DaysOff;
use crate::holidays::Calendars;
use std::rc::Rc;
use std::sync::Arc;

/// How far back the waits read the absences and the public holidays: Team's
/// longest period and the one before it.
pub(super) const BACK_WEEKS: i64 = 26;

/// How often a tab in the background reads its absences again.
const HIDDEN_EVERY: std::time::Duration = std::time::Duration::from_secs(60);

/// What the days off were worked out from: the absences, the places, the
/// people, today.
type Source = (Vec<Away>, Places, Vec<String>, NaiveDate);

/// A project's absences as handed over.
pub(super) struct Handed {
    source: Source,
    days_off: Arc<DaysOff>,
    absences: Rc<Absences>,
    at: std::time::Instant,
}

/// The days off of `people`, from [`BACK_WEEKS`] ago to the end of today.
pub(super) fn days_off(
    all: &[Away],
    places: &Places,
    people: &[String],
    today: NaiveDate,
) -> DaysOff {
    let start = today - Duration::weeks(BACK_WEEKS);
    let calendars = Calendars::new(
        places.team.clone(),
        places.people.iter().cloned().collect(),
        start,
        today,
        &places.locale,
    );
    let off = people.iter().map(|login| {
        let away: Vec<&Away> = all
            .iter()
            .filter(|a| a.login == *login && a.source != super::Source::Busy)
            .collect();
        let days = start
            .iter_days()
            .take_while(|d| *d <= today)
            .filter(|d| {
                away.iter().any(|a| a.meets(*d, *d))
                    || (weekday(*d) && calendars.holiday(Some(login), *d).is_some())
            })
            .collect();
        (login.clone(), days)
    });
    let away = people
        .iter()
        .filter_map(|login| {
            let mut last = None;
            let mut day = today;
            // Absences that follow each other are one.
            while let Some(a) = all
                .iter()
                .filter(|a| a.login == *login && a.source != super::Source::Busy)
                .find(|a| a.meets(day, day))
            {
                last = Some(a.last);
                day = a.last + Duration::days(1);
            }
            // Told by a working day: not "until Sunday".
            let mut last = last?;
            while !weekday(last) && last > today {
                last -= Duration::days(1);
            }
            Some((login.clone(), last))
        })
        .collect();
    DaysOff::new(off, away)
}

/// Hands `app` its days off, once its absences are read; whether they changed.
fn hand_over(
    app: &mut App,
    state: &mut State,
    memo: &super::super::memo::Memos,
    demo: bool,
    ctx: &egui::Context,
) -> bool {
    let key = key(app);
    if !app.config.use_absences {
        state.handed.remove(&key);
        let had = *app.days_off != DaysOff::default();
        app.days_off = Arc::default();
        return had;
    }
    // The people are known once the MRs are: not while they first load.
    if !app.pending_initial_fetches.is_empty() {
        return false;
    }
    let Some(all) = absences_of(app, state, memo, demo, ctx) else {
        return false;
    };
    let places = places_of(app, state, demo, ctx);
    let mut people: Vec<String> = calendar::people_of(app, memo)
        .into_iter()
        .map(|(login, _)| login)
        .collect();
    people.sort_unstable();
    let today = chrono::Local::now().date_naive();
    let source = (all, places, people, today);
    let fresh = match state.handed.get_mut(&key) {
        Some(h) if h.source == source => {
            h.at = std::time::Instant::now();
            h.days_off.clone()
        }
        _ => {
            let (all, places, people, _) = &source;
            let read = Arc::new(days_off(all, places, people, today));
            let absences = Rc::new(Absences::new(all, places, today));
            state.handed.insert(
                key,
                Handed {
                    source,
                    days_off: read.clone(),
                    absences,
                    at: std::time::Instant::now(),
                },
            );
            read
        }
    };
    if Arc::ptr_eq(&fresh, &app.days_off) {
        return false;
    }
    app.days_off = fresh;
    true
}

/// Brings every open project's days off up to date, and the shown one's
/// strength for the rail's badges.
pub fn refresh(g: &mut GuiApp, ctx: &egui::Context) {
    let mut changed = hand_over(&mut g.app, &mut g.availability, &g.memo, g.demo, ctx);
    for slot in &mut g.tabs {
        let SlotState::Parked(tab) = &mut slot.state else {
            continue;
        };
        let tab: &mut Tab = tab;
        let key = key(&tab.app);
        let due = reading(&g.availability, &key)
            || g.availability
                .handed
                .get(&key)
                .is_none_or(|h| h.at.elapsed() >= HIDDEN_EVERY);
        if due && !syncing(&tab.app) {
            changed |= hand_over(&mut tab.app, &mut g.availability, &g.memo, g.demo, ctx);
        }
    }
    if changed {
        super::super::memo::changed();
    }
    if g.app.config.use_absences && g.availability.handed.contains_key(&key(&g.app)) {
        strength(g, ctx);
    }
}

/// Whether one of the project's sources is still being read.
fn reading(state: &State, key: &(String, String)) -> bool {
    matches!(state.absences.get(key), Some(Fetch::Loading(_)))
        || matches!(state.places.get(key), Some(Fetch::Loading(_)))
        || matches!(state.statuses.get(key), Some((_, Fetch::Loading(_))))
        || matches!(state.calendars.get(key), Some((_, Fetch::Loading(_))))
}

/// The absences of `app`'s people as last handed over, for a page that shows
/// several projects.
pub fn handed(g: &GuiApp, app: &App) -> Option<Rc<Absences>> {
    if !app.config.use_absences {
        return None;
    }
    Some(g.availability.handed.get(&key(app))?.absences.clone())
}

/// What the waits leave out, and what is not known of the past: for the
/// pages that show them. `None` with the project's setting off.
pub fn waits_note(app: &App) -> Option<&'static str> {
    app.config.use_absences.then(|| {
        tl("The days someone was away do not count in what waits on them, public holidays included. In the past, only the absences added in the settings and the team calendar's are known, not the GitLab statuses.")
    })
}

/// The same for the pages whose figures keep every day, and tell the days
/// nobody was there beside them (Delivery, the Retro).
pub fn kept_note(app: &App) -> Option<&'static str> {
    app.config.use_absences.then(|| {
        tl("The figures keep every day; those when none of an MR's reviewers was there are told beside them. Only the absences added in the settings and the team calendar's are known, not the past GitLab statuses.")
    })
}
