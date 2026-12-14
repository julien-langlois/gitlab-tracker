//! The team calendar source: an ICS link kept in the keyring, read every hour
//! off the UI thread; its all-day events that name someone of the project
//! become absences (only the days). The demo reads a canned calendar.

use super::*;
use crate::team_calendar::{self, Event};

/// How often the team calendar is read again.
const EVERY: std::time::Duration = std::time::Duration::from_secs(60 * 60);

/// What reading the team calendar gave.
#[derive(Debug, Clone)]
pub enum CalendarRead {
    /// No link is kept for the project: the source is off.
    NoLink,
    /// The keyring could not tell whether a link is kept (locked, not
    /// running), and why.
    NoKeyring(String),
    /// The calendar's all-day events, and whether its link went unencrypted
    /// over the network to read them.
    Read { events: Vec<Event>, in_clear: bool },
    /// Why it could not be read (never the link).
    Failed(String),
}

/// The project's calendar: when it was read and what it gave; `None` before
/// the first read is done.
pub fn calendar_read(g: &GuiApp) -> Option<(std::time::Instant, &CalendarRead)> {
    read_of(&g.app, &g.availability)
}

fn read_of<'a>(app: &App, state: &'a State) -> Option<(std::time::Instant, &'a CalendarRead)> {
    match state.calendars.get(&key(app)) {
        Some((at, Fetch::Ready(read))) => Some((*at, read)),
        _ => None,
    }
}

/// The people of the project, `(login, name)`, bots left out.
pub fn people(g: &GuiApp) -> Vec<(String, String)> {
    people_of(&g.app, &g.memo)
}

/// [`people`], for any open project.
pub(super) fn people_of(app: &App, memo: &super::super::memo::Memos) -> Vec<(String, String)> {
    let team = memo.team.get(&app.project_id, (90, false), || {
        super::super::team::analyze(app, Utc::now(), 90, false)
    });
    team.people
        .iter()
        .filter(|p| !gitlab_tracker_gitlab::is_bot(&p.login))
        .map(|p| (p.login.clone(), p.name.clone()))
        .collect()
}

/// The absences the team calendar tells, read again every hour.
pub(super) fn calendar_absences(
    app: &App,
    state: &mut State,
    memo: &super::super::memo::Memos,
    demo: bool,
    ctx: &egui::Context,
) -> Vec<Away> {
    let stale = match state.calendars.get(&key(app)) {
        None => true,
        Some((_, Fetch::Loading(_))) => false,
        Some((at, _)) => at.elapsed() > EVERY,
    };
    if stale {
        let fetch = if demo {
            let today = chrono::Local::now().date_naive();
            Fetch::Ready(CalendarRead::Read {
                events: team_calendar::parse(&team_calendar::demo(today)),
                in_clear: false,
            })
        } else {
            let (url, project) = key(app);
            Fetch::spawn(ctx, async move {
                let link = tokio::task::spawn_blocking(move || team_calendar::link(&url, &project))
                    .await
                    .unwrap_or(Ok(None));
                let link = match link {
                    Ok(Some(link)) => link,
                    Ok(None) => return Ok::<_, std::convert::Infallible>(CalendarRead::NoLink),
                    Err(error) => {
                        tracing::warn!(%error, "the team calendar link could not be looked up");
                        return Ok(CalendarRead::NoKeyring(error.to_string()));
                    }
                };
                Ok(match team_calendar::fetch(&link).await {
                    Ok(ics) => CalendarRead::Read {
                        events: team_calendar::parse(&ics),
                        in_clear: team_calendar::in_clear(&link),
                    },
                    Err(error) => {
                        tracing::warn!(%error, "the team calendar could not be read");
                        CalendarRead::Failed(error.to_string())
                    }
                })
            })
        };
        state
            .calendars
            .insert(key(app), (std::time::Instant::now(), fetch));
    }
    if let Some((_, fetch)) = state.calendars.get_mut(&key(app)) {
        fetch.poll();
    }
    let people = people_of(app, memo);
    // As far back as the waits are read.
    let since = chrono::Local::now().date_naive() - Duration::weeks(waits::BACK_WEEKS);
    match read_of(app, state) {
        Some((_, CalendarRead::Read { events, .. })) => events
            .iter()
            .filter(|e| e.last >= since)
            .flat_map(|e| {
                e.who(&people).into_iter().map(|login| Away {
                    login: login.to_string(),
                    first: e.first,
                    last: e.last,
                    source: Source::Calendar,
                })
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The calendar's events from a month ago on that name nobody of the
/// project: their first days, for Settings to say the names did not match.
pub fn unmatched(g: &mut GuiApp) -> Vec<NaiveDate> {
    let people = people(g);
    let since = chrono::Local::now().date_naive() - Duration::days(31);
    match calendar_read(g) {
        Some((_, CalendarRead::Read { events, .. })) => events
            .iter()
            .filter(|e| e.last >= since && e.who(&people).is_empty())
            .map(|e| e.first)
            .collect(),
        _ => Vec::new(),
    }
}

/// Reads the project's calendar again now, not at the next hour.
pub fn read_again(g: &mut GuiApp) {
    g.availability.calendars.remove(&key(&g.app));
    super::super::memo::changed();
}

/// Puts `read` as what the project's calendar gave, and `link` in the field.
#[cfg(test)]
pub fn set_read(g: &mut GuiApp, read: CalendarRead, link: &str) {
    let read = (std::time::Instant::now(), Fetch::Ready(read));
    g.availability.calendars.insert(key(&g.app), read);
    g.availability.link = link.to_string();
}

/// Keeps `link` as the project's calendar (or forgets it, with `None`) in the
/// keyring, off the UI thread, then reads the calendar again. The demo only
/// says it would.
pub fn set_link(g: &mut GuiApp, ctx: &egui::Context, link: Option<String>) {
    if g.demo {
        g.app.flash(tl("The demo keeps its own calendar"), false);
        return;
    }
    let (url, project) = key(&g.app);
    g.availability.link_saving = Some(Fetch::spawn(ctx, async move {
        tokio::task::spawn_blocking(move || match link {
            Some(link) => team_calendar::store_link(&url, &project, &link),
            None => team_calendar::delete_link(&url, &project),
        })
        .await
        .unwrap_or(Ok(()))
    }));
}

/// Whether a link is being kept or forgotten; once done, the calendar is read
/// again (or the error said).
pub fn link_saving(g: &mut GuiApp) -> bool {
    let Some(fetch) = g.availability.link_saving.as_mut() else {
        return false;
    };
    fetch.poll();
    match fetch {
        Fetch::Loading(_) => true,
        Fetch::Ready(()) => {
            g.availability.link_saving = None;
            g.availability.link.clear();
            read_again(g);
            false
        }
        Fetch::Failed(error) => {
            tracing::warn!(%error, "the team calendar link could not be kept");
            let text = tf("The link could not be kept: {error}", &[("error", error)]);
            g.availability.link_saving = None;
            g.app.flash(text, true);
            false
        }
    }
}
