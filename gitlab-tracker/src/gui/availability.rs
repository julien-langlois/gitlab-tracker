//! The Availability page: who of the project is away in the next weeks, and
//! what waits on them meanwhile — the reviews they were asked for, the code
//! only they know that an open MR changes, the team's days left before the
//! next dates. Only "away" and the days, never a reason. The absences are
//! added in Settings › This project › Availability and kept in `tracker.db`,
//! by project.

use bevel_theme::Theme;
use bevel_widgets::kit::paint::Crisp as _;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use egui::{Align, Color32, CornerRadius, Layout, Rect, Sense, Ui, Vec2};
use gitlab_tracker_gitlab::models::GitlabMrState;
use std::collections::HashMap;

use super::details::Fetch;
use super::icons::Icon;
use super::tip::{Tip, TipExt};
use super::widgets::{button, card_frame, muted, page_title, semibold};
use super::GuiApp;
use crate::app::App;
use crate::holidays::{Place, TeamPlace};
use crate::i18n::{tf, tl, tn};
use crate::utils::day_text;

mod calendar;
mod cards;
mod elsewhere;
mod model;
mod strength;
mod timeline;

#[cfg(test)]
pub use calendar::set_read;
pub use calendar::{calendar_read, link_saving, read_again, set_link, unmatched, CalendarRead};
pub use elsewhere::{elsewhere, Absences, Next, Notice};
pub use model::*;
pub use strength::{refresh_strength, strength, strength_ready, Strength};

/// The settings section the absences are added in.
pub const SETTINGS_TAB: &str = "Availability";

/// The people of a project who work from elsewhere: (login, place).
type PeoplePlaces = Vec<(String, Place)>;

/// The page's state: its period, the absences read by project, the form that
/// adds one.
#[derive(Default)]
pub struct State {
    pub period: Period,
    /// The calendar without its Saturdays and Sundays (kept in the window's
    /// preferences).
    pub hide_weekends: bool,
    /// By (GitLab URL, project id).
    absences: HashMap<(String, String), Fetch<Vec<Away>>>,
    pub form: Form,
    /// The people's GitLab statuses, by project, and when they were asked.
    statuses: HashMap<(String, String), (std::time::Instant, Fetch<StatusRead>)>,
    /// The team calendars, by project, and when they were read.
    calendars: HashMap<(String, String), (std::time::Instant, Fetch<CalendarRead>)>,
    /// Settings' calendar link being typed (kept in the keyring once saved).
    pub link: String,
    /// A link being kept in (or taken out of) the keyring.
    link_saving: Option<Fetch<()>>,
    /// The people working from elsewhere than the team, by project:
    /// (login, place).
    places: HashMap<(String, String), Fetch<PeoplePlaces>>,
    /// The team's strength week by week, by project, as last worked out.
    strength: HashMap<(String, String), std::rc::Rc<Strength>>,
    /// Settings' form adding someone who works from elsewhere.
    pub place_form: PlaceForm,
}

/// Settings › Availability's form: who (an index in the people), the
/// country and the region.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlaceForm {
    pub who: usize,
    pub country: Option<String>,
    pub region: Option<String>,
}

/// How often the people's GitLab statuses are read again.
const STATUSES_EVERY: std::time::Duration = std::time::Duration::from_secs(30 * 60);

pub use gitlab_tracker_gitlab::gitlab::StatusRead;

/// How the GitLab statuses were read, for Settings: `None` when the source is
/// off or not read yet.
pub fn statuses_read(g: &GuiApp) -> Option<(std::time::Instant, &StatusRead)> {
    match g.availability.statuses.get(&key(&g.app)) {
        Some((at, Fetch::Ready(read))) => Some((*at, read)),
        _ => None,
    }
}

/// The absences the people's GitLab statuses tell, read again every half
/// hour (the demo's are canned). Empty while read, or with the source off.
fn status_absences(g: &mut GuiApp, ctx: &egui::Context) -> Vec<Away> {
    if !g.app.config.gitlab_status_absences {
        g.availability.statuses.remove(&key(&g.app));
        return Vec::new();
    }
    let now = Utc::now();
    let people = g.memo.team.get(&g.app.project_id, (90, false), || {
        super::team::analyze(&g.app, now, 90, false)
    });
    let logins: Vec<String> = people
        .people
        .iter()
        .map(|p| p.login.clone())
        .filter(|l| !gitlab_tracker_gitlab::is_bot(l))
        .collect();
    let stale = match g.availability.statuses.get(&key(&g.app)) {
        None => true,
        Some((_, Fetch::Loading(_))) => false,
        Some((at, _)) => at.elapsed() > STATUSES_EVERY,
    };
    if stale && !logins.is_empty() {
        let fetch = if g.app.read_only {
            Fetch::Ready(demo_statuses(&logins))
        } else {
            let base = g.app.base_url.clone();
            let token = g.app.token.clone();
            Fetch::spawn(ctx, async move {
                let read =
                    gitlab_tracker_gitlab::gitlab::user_statuses(&base, token.as_str(), &logins)
                        .await;
                if read == StatusRead::Refused {
                    tracing::info!(
                        "the token may not read the people's GitLab status: Availability skips it"
                    );
                }
                Ok::<_, std::convert::Infallible>(read)
            })
        };
        g.availability
            .statuses
            .insert(key(&g.app), (std::time::Instant::now(), fetch));
    }
    let Some((_, fetch)) = g.availability.statuses.get_mut(&key(&g.app)) else {
        return Vec::new();
    };
    fetch.poll();
    let today = chrono::Local::now().date_naive();
    match fetch {
        Fetch::Ready(StatusRead::Read(read)) => read
            .iter()
            .filter_map(|(login, status)| {
                away_of_status(login, status, &g.app.config.away_words, today)
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The demo's statuses: the last person away on holiday until the day after
/// tomorrow, the others with none.
fn demo_statuses(logins: &[String]) -> StatusRead {
    let clears = (chrono::Local::now().date_naive() + Duration::days(3))
        .and_hms_opt(0, 0, 0)
        .and_then(|d| d.and_local_timezone(chrono::Local).single())
        .map(|d| d.to_rfc3339());
    StatusRead::Read(
        logins
            .iter()
            .enumerate()
            .map(|(i, login)| {
                let status = if i + 1 == logins.len() {
                    gitlab_tracker_gitlab::gitlab::UserStatus {
                        emoji: Some("palm_tree".into()),
                        availability: Some("busy".into()),
                        message: Some("Back soon".into()),
                        clear_status_at: clears.clone(),
                    }
                } else {
                    gitlab_tracker_gitlab::gitlab::UserStatus::default()
                };
                (login.clone(), status)
            })
            .collect(),
    )
}

/// Settings › Availability's form: who (an index in the people) and the days.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Form {
    pub who: usize,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
}

fn key(app: &App) -> (String, String) {
    (app.base_url.clone(), app.project_id.clone())
}

/// The project's absences: `None` while they are read.
pub fn absences(g: &mut GuiApp, ctx: &egui::Context) -> Option<Vec<Away>> {
    let key = key(&g.app);
    let fetch = g.availability.absences.entry(key).or_insert_with(|| {
        match crate::storage::project_store(&g.app.base_url, &g.app.project_id) {
            Some(store) => Fetch::spawn(ctx, async move {
                let stored = store.load_absences().await?;
                Ok::<_, crate::state_db::StoreError>(
                    stored.iter().filter_map(Away::from_stored).collect(),
                )
            }),
            None => Fetch::Ready(Vec::new()),
        }
    });
    fetch.poll();
    let mut list = match fetch {
        Fetch::Ready(list) => list.clone(),
        Fetch::Failed(e) => {
            tracing::warn!("absences not read: {e}");
            Vec::new()
        }
        Fetch::Loading(_) => return None,
    };
    list.extend(status_absences(g, ctx));
    list.extend(calendar::calendar_absences(g, ctx));
    list.sort_by(|a, b| (a.first, &a.login, a.source).cmp(&(b.first, &b.login, b.source)));
    Some(list)
}

/// How many absences were added by hand to the shown project (for the tests).
#[cfg(test)]
pub fn absences_here(g: &GuiApp) -> usize {
    match g.availability.absences.get(&key(&g.app)) {
        Some(Fetch::Ready(list)) => list.iter().filter(|a| a.source == Source::Here).count(),
        _ => 0,
    }
}

/// How many people of the shown project work from elsewhere (for the tests).
#[cfg(test)]
pub fn places_here(g: &GuiApp) -> usize {
    match g.availability.places.get(&key(&g.app)) {
        Some(Fetch::Ready(list)) => list.len(),
        _ => 0,
    }
}

/// Adds an absence to the project; saved at once (the demo keeps it in memory).
pub fn add(g: &mut GuiApp, away: Away) {
    let key = key(&g.app);
    if let Some(Fetch::Ready(list)) = g.availability.absences.get_mut(&key) {
        list.retain(|a| !(a.login == away.login && a.first == away.first));
        list.push(away.clone());
        list.sort_by(|a, b| (a.first, &a.login).cmp(&(b.first, &b.login)));
    }
    if !g.demo {
        if let Some(store) = crate::storage::project_store(&g.app.base_url, &g.app.project_id) {
            super::block_on(store.add_absence(&away.to_stored()));
        }
    }
    super::memo::changed();
}

/// Removes an absence of the project.
pub fn remove(g: &mut GuiApp, away: &Away) {
    let key = key(&g.app);
    if let Some(Fetch::Ready(list)) = g.availability.absences.get_mut(&key) {
        list.retain(|a| a != away);
    }
    if !g.demo {
        if let Some(store) = crate::storage::project_store(&g.app.base_url, &g.app.project_id) {
            let first = away.first.format("%Y-%m-%d").to_string();
            super::block_on(store.remove_absence(&away.login, &first));
        }
    }
    super::memo::changed();
}

/// The people of the project working from elsewhere than the team: `None`
/// while they are read.
pub fn holiday_places(g: &mut GuiApp, ctx: &egui::Context) -> Option<Vec<(String, Place)>> {
    let key = key(&g.app);
    let fetch = g.availability.places.entry(key).or_insert_with(|| {
        match crate::storage::project_store(&g.app.base_url, &g.app.project_id) {
            Some(store) => Fetch::spawn(ctx, async move {
                let stored = store.load_holiday_places().await?;
                Ok::<_, crate::state_db::StoreError>(
                    stored
                        .iter()
                        .filter_map(|(login, place)| {
                            let read = Place::parse(place);
                            if read.is_none() {
                                tracing::warn!(place = %place, "unknown country: left out");
                            }
                            Some((login.clone(), read?))
                        })
                        .collect(),
                )
            }),
            None => Fetch::Ready(Vec::new()),
        }
    });
    fetch.poll();
    match fetch {
        Fetch::Ready(list) => Some(list.clone()),
        Fetch::Failed(e) => {
            tracing::warn!("holiday places not read: {e}");
            Some(Vec::new())
        }
        Fetch::Loading(_) => None,
    }
}

/// Sets where `login` works from; `None`: where the team does. Saved at once
/// (the demo keeps it in memory).
pub fn set_place(g: &mut GuiApp, login: &str, place: Option<Place>) {
    let key = key(&g.app);
    if let Some(Fetch::Ready(list)) = g.availability.places.get_mut(&key) {
        list.retain(|(l, _)| l != login);
        if let Some(place) = &place {
            list.push((login.to_string(), place.clone()));
            list.sort();
        }
    }
    if !g.demo {
        if let Some(store) = crate::storage::project_store(&g.app.base_url, &g.app.project_id) {
            let place = place.as_ref().map(Place::key);
            super::block_on(store.set_holiday_place(login, place.as_deref()));
        }
    }
    super::memo::changed();
}

/// A holiday's name as the bundled fonts can draw it: without a part in
/// brackets in a script they lack ("Amazigh New Year (ⵉⴹ…)"), else "Public
/// holiday" (a name in a script none of them has).
pub fn drawable_name(ctx: &egui::Context, name: &str) -> String {
    let font = egui::FontId::proportional(13.0);
    let drawable = |text: &str| ctx.fonts_mut(|f| f.has_glyphs(&font, text));
    if drawable(name) {
        return name.to_string();
    }
    let mut kept = String::new();
    let mut depth = 0usize;
    for c in name.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            c if depth == 0 => kept.push(c),
            _ => {}
        }
    }
    let kept = kept.trim();
    if !kept.is_empty() && drawable(kept) {
        kept.to_string()
    } else {
        tl("Public holiday").to_string()
    }
}

/// The team's place, from the project's setting (the system's region when
/// not set).
pub fn team_place(app: &App) -> Option<Place> {
    TeamPlace::parse(&app.config.public_holidays).resolve()
}

/// Where the holidays come from, for the model.
pub fn places(g: &mut GuiApp, ctx: &egui::Context) -> Places {
    Places {
        team: team_place(&g.app),
        people: holiday_places(g, ctx).unwrap_or_default(),
        locale: crate::holidays::locale_for(super::i18n::current_code()).to_string(),
    }
}

/// The demo's absences, around today.
pub fn seed_demo(state: &mut State, app: &App) {
    let today = chrono::Local::now().date_naive();
    // The next Monday, at least two days away.
    let monday = (2..9)
        .map(|n| today + Duration::days(n))
        .find(|d| d.weekday() == chrono::Weekday::Mon)
        .unwrap_or(today);
    let people = super::team::analyze(app, Utc::now(), 90, false).people;
    // First the only one who knows a folder an open MR changes (Code
    // knowledge), then those with reviews waiting: every card has a case.
    let open: Vec<(String, Vec<String>)> = app
        .mrs
        .iter()
        .filter(|m| m.state == GitlabMrState::Opened)
        .filter_map(|m| {
            let stats = m.diff_stats.as_ref()?;
            Some((
                m.id.clone(),
                stats.files.iter().map(|f| f.path.clone()).collect(),
            ))
        })
        .collect();
    let knowledge = crate::owners::knowledge(&crate::owners::KnowledgeInput {
        history: &crate::demo::demo_owner_history(app),
        declared: &crate::owners::Declared::Absent,
        open: &open,
        is_bot: &gitlab_tracker_gitlab::is_bot,
    });
    let mut logins: Vec<&str> = knowledge
        .areas
        .iter()
        .filter(|a| a.spread == crate::owners::Spread::One && !a.open.is_empty())
        .filter_map(|a| a.knowers.first())
        .filter_map(|k| people.iter().find(|p| p.login == k.login))
        .map(|p| p.login.as_str())
        .take(1)
        .collect();
    for p in people
        .iter()
        .filter(|p| !p.reviews.is_empty())
        .chain(people.iter().filter(|p| p.reviews.is_empty()))
    {
        if !logins.contains(&p.login.as_str()) && !gitlab_tracker_gitlab::is_bot(&p.login) {
            logins.push(p.login.as_str());
        }
    }
    let away = |i: usize, from: i64, to: i64, base: NaiveDate| {
        logins.get(i).map(|l| Away {
            login: l.to_string(),
            first: base + Duration::days(from),
            last: base + Duration::days(to),
            source: Source::Here,
        })
    };
    let list: Vec<Away> = [
        away(0, 0, 4, monday),
        away(1, 0, 1, today),
        away(2, 3, 4, monday),
        away(4, 4, 4, monday),
        away(3, 7, 9, monday),
    ]
    .into_iter()
    .flatten()
    .collect();
    state.absences.insert(key(app), Fetch::Ready(list));
    // One of the team works from Morocco (nearshore): their holidays differ.
    let nearshore: Vec<(String, Place)> = logins
        .get(5)
        .or(logins.last())
        .zip(Place::parse("ma"))
        .map(|(l, p)| (l.to_string(), p))
        .into_iter()
        .collect();
    state.places.insert(key(app), Fetch::Ready(nearshore));
}

/// The page, on the central panel.
pub fn page(g: &mut GuiApp, ui: &mut Ui) {
    let theme = g.theme;
    let mut add_one = false;
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            add_one = button(ui, &theme, Some(Icon::Plus), tl("Add an absence"), true).clicked();
            let labels = [tl("2 weeks"), tl("4 weeks"), tl("Until the milestone")];
            let periods = [Period::TwoWeeks, Period::FourWeeks, Period::Milestone];
            let selected = periods
                .iter()
                .position(|p| *p == g.availability.period)
                .unwrap_or(0);
            if let Some(picked) =
                super::board::segmented(ui, &theme, "availability_period", &labels, selected)
            {
                g.availability.period = periods[picked];
            }
            let hidden = g.availability.hide_weekends;
            let label = if hidden {
                tl("Show weekends")
            } else {
                tl("Hide weekends")
            };
            if button(ui, &theme, None, label, false).clicked() {
                g.availability.hide_weekends = !hidden;
            }
            // The title in what the buttons leave: its subtitle wraps rather
            // than run under them.
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                page_title(
                    ui,
                    &theme,
                    tl("Availability"),
                    tl("Who is away, and what waits on them meanwhile · only “away” and the days, never a reason"),
                );
            });
        });
    });
    if add_one {
        open_settings(g);
    }
    ui.add_space(14.0);

    let Some(absences) = absences(g, ui.ctx()) else {
        ui.horizontal(|ui| {
            super::widgets::spinner(ui, 14.0, theme.palette.text_muted);
            ui.label(muted(&theme, tl("Reading the absences…")));
        });
        return;
    };
    let model = read(g, ui.ctx(), absences);
    egui::ScrollArea::vertical()
        .id_salt("availability")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            timeline::timeline(ui, &theme, &model, g.availability.hide_weekends);
            ui.add_space(14.0);
            cards::cards(g, ui, &theme, &model);
            ui.add_space(12.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    muted(
                        &theme,
                        tl("Absences added here stay on this machine, for this project only."),
                    )
                    .size(theme.text_size - 1.5),
                );
                if super::widgets::link_button(
                    ui,
                    Icon::Settings,
                    tl("Settings › This project › Availability"),
                )
                .clicked()
                {
                    open_settings(g);
                }
            });
        });
}

/// Opens the settings on the absences.
pub fn open_settings(g: &mut GuiApp) {
    g.settings_tab = SETTINGS_TAB.to_string();
    g.pending.push(crate::actions::Action::OpenSettings);
}

/// The model, kept between frames.
fn read(g: &mut GuiApp, ctx: &egui::Context, absences: Vec<Away>) -> std::rc::Rc<Model> {
    let now = Utc::now();
    let knowledge = match super::team::knowledge::read(g, ctx) {
        super::team::knowledge::Read::Ready(k) => Some(k),
        super::team::knowledge::Read::Loading => None,
    };
    let people = g.memo.team.get(&g.app.project_id, (90, false), || {
        super::team::analyze(&g.app, now, 90, false)
    });
    let freezes = super::freeze::of(&g.app, g.details.project_ready());
    let places = places(g, ctx);
    let key = (
        g.availability.period,
        absences.clone(),
        knowledge.is_some(),
        places.clone(),
    );
    g.memo.availability.get(&g.app.project_id, key, || {
        model::model(&Input {
            app: &g.app,
            people: &people.people,
            knowledge: knowledge.as_deref(),
            freezes: &freezes,
            absences: &absences,
            period: g.availability.period,
            places: &places,
            now,
        })
    })
}

/// "Mon 14/12", or "Mon 14/12 → Fri 18/12".
pub fn days_text(first: NaiveDate, last: NaiveDate) -> String {
    if first == last {
        day_text(first)
    } else {
        format!("{} → {}", day_text(first), day_text(last))
    }
}

#[cfg(test)]
mod tests;
