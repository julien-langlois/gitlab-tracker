//! What the Portfolio page shows of a project: read from its tab, what the
//! tab already holds (its MRs, and the project's pipelines, deployments,
//! releases and freezes the other pages read), nothing of its own.

use chrono::{DateTime, Duration, NaiveDate, Utc};

use crate::app::App;
use crate::freeze::Status;
use crate::gitlab_detail::ProjectOverview;
use crate::i18n::{tf, tn};
use crate::models::PipelineState;
use crate::utils::{day_text, moment_text};

/// The days the "Coming up" lane looks ahead.
pub const AHEAD_DAYS: i64 = 14;

/// The weeks of merges a row draws.
pub const WEEKS: usize = 6;

/// How much a project needs attention, worst first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Red,
    Amber,
    /// Nothing urgent.
    Calm,
    /// No merge for weeks.
    Quiet,
}

/// One thing that needs attention, in words.
#[derive(Debug, Clone, PartialEq)]
pub struct Flag {
    pub level: Level,
    pub text: String,
}

/// The latest pipeline of the project's first tracked branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchState {
    Passing,
    Failing,
    Running,
    /// No pipeline read yet, or one that neither passed nor failed.
    Unknown,
}

/// The release the project works towards: its milestone.
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub title: String,
    /// Days until its due date, negative once past.
    pub days_left: Option<i64>,
    /// MRs still to merge in it.
    pub remaining: usize,
    pub at_risk: bool,
}

/// What runs on the last tracked branch.
#[derive(Debug, Clone, PartialEq)]
pub struct Production {
    pub branch: String,
    /// The release its last deployment is (`None`: no release, or no
    /// deployment read).
    pub version: Option<String>,
    pub deployed: Option<DateTime<Utc>>,
}

/// A date of the next [`AHEAD_DAYS`] on the "Coming up" lane.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub start: NaiveDate,
    /// Inclusive.
    pub end: NaiveDate,
    pub kind: EventKind,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    /// A release's due date; late: past already, shown on the first day.
    Release {
        late: bool,
        at_risk: bool,
    },
    Freeze,
}

/// A project of the portfolio: one open tab.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The tab's index.
    pub tab: usize,
    pub name: String,
    /// The project's GitLab address, without the scheme.
    pub place: String,
    /// What needs attention, worst first (empty: nothing).
    pub flags: Vec<Flag>,
    pub level: Level,
    /// The first tracked branch, and its latest pipeline.
    pub branch: Option<(String, BranchState)>,
    pub open: usize,
    pub blocked: usize,
    /// What waits for me in it (Today's count).
    pub for_me: usize,
    pub release: Option<Release>,
    pub production: Option<Production>,
    /// The branch last marked as delivered, and when.
    pub delivered: Option<(String, DateTime<Utc>)>,
    /// Merges per week, oldest first, this week last.
    pub weekly: Vec<u32>,
    pub events: Vec<Event>,
}

/// What a row is read from.
pub struct Input<'a> {
    pub tab: usize,
    pub app: &'a App,
    pub overview: Option<&'a ProjectOverview>,
    pub for_me: usize,
    pub delivered: Option<(String, DateTime<Utc>)>,
}

/// The row of one project at `now`.
pub fn row(input: Input<'_>, now: DateTime<Utc>) -> Row {
    let Input {
        tab,
        app,
        overview,
        for_me,
        delivered,
    } = input;
    let headline = crate::ui::cockpit::headline(app);
    let release = headline
        .releases
        .iter()
        .find(|r| r.remaining() > 0)
        .or(headline.releases.first())
        .map(|r| Release {
            title: r.title.clone(),
            days_left: r.days_left,
            remaining: r.remaining(),
            at_risk: r.at_risk,
        });
    let flow = app.branch_flow();
    let branches = flow.in_order();
    let branch = branches.first().map(|b| {
        let state = overview
            .and_then(|o| o.pipelines.iter().find(|p| p.branch == b.name))
            .map_or(BranchState::Unknown, |p| match p.status {
                PipelineState::Success => BranchState::Passing,
                PipelineState::Failed => BranchState::Failing,
                PipelineState::Running | PipelineState::Pending | PipelineState::Created => {
                    BranchState::Running
                }
                _ => BranchState::Unknown,
            });
        (b.name.clone(), state)
    });
    let production = branches.last().filter(|_| branches.len() >= 2).map(|b| {
        let last = overview.and_then(|o| {
            o.deployments
                .iter()
                .find(|d| d.reference == b.name && d.status == "success")
        });
        Production {
            branch: b.name.clone(),
            version: overview.and_then(|o| {
                crate::gui::environments::version_of(app, o, &b.name, last).map(|(tag, _)| tag)
            }),
            deployed: last
                .and_then(|d| DateTime::parse_from_rfc3339(&d.created_at).ok())
                .map(|at| at.with_timezone(&Utc)),
        }
    });
    let freezes = crate::gui::freeze::of(app, overview);
    let weekly = {
        let all = crate::gui::milestones::weekly_merges(app, overview, now);
        all[all.len().saturating_sub(WEEKS)..].to_vec()
    };

    let mut flags = Vec::new();
    if let Some(o) = overview {
        for red in crate::gui::ci::red_branches(app, &o.pipelines) {
            let text = match red.arrived.first() {
                Some((id, _)) => tf(
                    "{branch} red since {mr}",
                    &[("branch", &red.branch), ("mr", id)],
                ),
                None => tn(
                    red.failed as u64,
                    "{branch} red: {n} failed pipeline in a row",
                    "{branch} red: {n} failed pipelines in a row",
                )
                .replace("{branch}", &red.branch),
            };
            flags.push(Flag {
                level: Level::Red,
                text,
            });
        }
    }
    if let Some(r) = &release {
        match r.days_left {
            Some(days) if days < 0 && r.remaining > 0 => flags.push(Flag {
                level: Level::Red,
                text: tn(
                    (-days) as u64,
                    "{release} is {n} day late",
                    "{release} is {n} days late",
                )
                .replace("{release}", &r.title),
            }),
            _ if r.at_risk => flags.push(Flag {
                level: Level::Amber,
                text: tf("{release} may miss its date", &[("release", &r.title)]),
            }),
            _ => {}
        }
    }
    if headline.blocked > 0 {
        flags.push(Flag {
            level: Level::Amber,
            text: tn(headline.blocked as u64, "{n} MR blocked", "{n} MRs blocked"),
        });
    }
    if let Status::Frozen { until, .. } = freezes.status(now) {
        flags.push(Flag {
            level: Level::Amber,
            text: match until {
                Some(until) => tf(
                    "Deploy freeze until {when}",
                    &[("when", &moment_text(until))],
                ),
                None => crate::i18n::tl("Deploy freeze, with no end in sight").to_string(),
            },
        });
    }
    flags.sort_by_key(|f| f.level);
    let quiet = weekly.len() >= 3 && weekly[weekly.len() - 3..].iter().all(|n| *n == 0);
    let level = flags
        .first()
        .map_or(if quiet { Level::Quiet } else { Level::Calm }, |f| f.level);

    let today = now.date_naive();
    let horizon = today + Duration::days(AHEAD_DAYS - 1);
    let mut events = Vec::new();
    for r in &headline.releases {
        let Some(days) = r.days_left else { continue };
        let late = days < 0 && r.remaining() > 0;
        if (0..AHEAD_DAYS).contains(&days) || late {
            let day = if late {
                today
            } else {
                today + Duration::days(days)
            };
            events.push(Event {
                start: day,
                end: day,
                kind: EventKind::Release {
                    late,
                    at_risk: r.at_risk,
                },
                text: if late {
                    tf("{release} late", &[("release", &r.title)])
                } else {
                    r.title.clone()
                },
            });
        }
    }
    let to = now + Duration::days(AHEAD_DAYS);
    for period in &freezes.periods {
        for w in period.windows(now, to) {
            let start = w.start.max(now).date_naive();
            let last = w.end.map_or(horizon, |end| end.date_naive()).min(horizon);
            let text = match w.end {
                Some(end) => tf(
                    "Freeze until {day}",
                    &[("day", &day_text(end.date_naive()))],
                ),
                None => crate::i18n::tl("Freeze").to_string(),
            };
            events.push(Event {
                start,
                end: last.max(start),
                kind: EventKind::Freeze,
                text,
            });
        }
    }
    events.sort_by_key(|e| e.start);

    Row {
        tab,
        name: app
            .project_name
            .clone()
            .unwrap_or_else(|| app.project_id.clone()),
        place: place(app),
        flags,
        level,
        branch,
        open: headline.open,
        blocked: headline.blocked,
        for_me,
        release,
        production,
        delivered,
        weekly,
        events,
    }
}

/// The project's address as a person reads it: host and path, no scheme.
fn place(app: &App) -> String {
    let host = app
        .base_url
        .trim_end_matches('/')
        .trim_start_matches("https://")
        .trim_start_matches("http://");
    if app.project_id.chars().all(|c| c.is_ascii_digit()) {
        format!("{host} · #{}", app.project_id)
    } else {
        format!("{host}/{}", app.project_id)
    }
}

/// The rows in the order asked: the worst first (then what waits for me),
/// the nearest date first, or the tabs' order.
pub fn sort(rows: &mut [Row], order: Order) {
    match order {
        Order::Attention => rows.sort_by(|a, b| {
            a.level
                .cmp(&b.level)
                .then(b.flags.len().cmp(&a.flags.len()))
                .then(b.for_me.cmp(&a.for_me))
                .then(a.tab.cmp(&b.tab))
        }),
        Order::NextDate => {
            rows.sort_by_key(|r| (r.events.first().map_or(NaiveDate::MAX, |e| e.start), r.tab))
        }
        Order::Tabs => rows.sort_by_key(|r| r.tab),
    }
}

/// How the rows are sorted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Order {
    #[default]
    Attention,
    NextDate,
    Tabs,
}
