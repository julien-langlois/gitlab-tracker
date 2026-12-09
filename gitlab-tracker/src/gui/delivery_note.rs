//! The delivery note: what reached an environment's branch over a period, by
//! ticket, as a document for the client or the release ticket. The tickets
//! every MR of which is there, grouped by milestone or by ticket type; those
//! only partly there apart; the MRs without a ticket after. Opened from the
//! Environments and Tracker pages; copied as Markdown or saved. "Mark as
//! delivered" keeps the moment, per project and branch, where the next note
//! starts. Read from the MRs the app already has: no call of its own.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::i18n::{tf, tl, tn};
use crate::models::{GitlabMrState, TrackedMr};
use gitlab_tracker_core::LinkedTicket;

mod output;
mod picker;

pub use output::*;
pub use picker::*;

/// Where the note starts.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Period {
    /// Since the branch was last marked as delivered.
    SinceLastNote,
    Week,
    #[default]
    TwoWeeks,
    Month,
    /// Since the latest release tag was made.
    SinceLatestTag,
}

impl Period {
    pub const ALL: [Period; 5] = [
        Period::SinceLastNote,
        Period::Week,
        Period::TwoWeeks,
        Period::Month,
        Period::SinceLatestTag,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Period::SinceLastNote => tl("Since the last note"),
            Period::Week => tl("7 days"),
            Period::TwoWeeks => tl("14 days"),
            Period::Month => tl("30 days"),
            Period::SinceLatestTag => tl("Since the latest tag"),
        }
    }
}

/// How the tickets are grouped.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Grouping {
    #[default]
    Milestone,
    /// The tracker's type: bug, feature…
    TicketType,
}

/// How the note is written; kept with the window's preferences.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(default)]
pub struct Settings {
    pub period: Period,
    pub grouping: Grouping,
    /// Each ticket's MRs under it.
    pub mrs: bool,
    /// The time spent on each ticket, from the tracker. Off by default: the
    /// note often goes to the client.
    pub time: bool,
    /// The tickets only partly there in a part of their own.
    pub partial: bool,
    /// The ids link to GitLab and the tracker.
    pub links: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            period: Period::TwoWeeks,
            grouping: Grouping::Milestone,
            mrs: true,
            time: false,
            partial: true,
            links: true,
        }
    }
}

/// When a branch was last marked as delivered, kept with the window's
/// preferences.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Delivered {
    /// The project's id.
    pub project: String,
    pub branch: String,
    /// Unix seconds.
    pub at: i64,
}

/// The note's state in the window: its choices, the branch picked, and when
/// each branch was last delivered.
#[derive(Debug, Default)]
pub struct State {
    pub settings: Settings,
    /// The branch picked in the panel; none: the page's default.
    pub branch: Option<String>,
    /// (project, branch) → Unix seconds.
    pub delivered: HashMap<(String, String), i64>,
}

impl State {
    pub fn delivered_at(&self, project: &str, branch: &str) -> Option<DateTime<Utc>> {
        self.delivered
            .get(&(project.to_string(), branch.to_string()))
            .and_then(|s| DateTime::from_timestamp(*s, 0))
    }

    pub fn saved(&self) -> Vec<Delivered> {
        let mut out: Vec<Delivered> = self
            .delivered
            .iter()
            .map(|((project, branch), at)| Delivered {
                project: project.clone(),
                branch: branch.clone(),
                at: *at,
            })
            .collect();
        out.sort_by(|a, b| (&a.project, &a.branch).cmp(&(&b.project, &b.branch)));
        out
    }

    pub fn load(&mut self, saved: &[Delivered]) {
        self.delivered = saved
            .iter()
            .map(|d| ((d.project.clone(), d.branch.clone()), d.at))
            .collect();
    }
}

/// An MR as the note names it.
#[derive(Debug, Clone, PartialEq)]
pub struct MrRef {
    pub id: String,
    pub title: String,
    pub url: String,
}

/// A line of the note: a ticket and its MRs on the branch, or an MR without a ticket.
#[derive(Debug, Clone)]
pub struct Entry {
    pub ticket: Option<LinkedTicket>,
    pub mrs: Vec<MrRef>,
    /// The MRs of the ticket not on the branch yet (only partly there).
    pub missing: Vec<MrRef>,
}

/// A part of the note: a milestone or a ticket type, and its lines.
#[derive(Debug, Clone)]
pub struct Group {
    pub title: String,
    pub entries: Vec<Entry>,
}

/// What reached the branch over the period.
#[derive(Debug, Clone)]
pub struct Note {
    pub project: String,
    pub branch: String,
    /// The environment deployed from the branch, when GitLab says.
    pub environment: Option<String>,
    pub since: Option<DateTime<Utc>>,
    pub until: DateTime<Utc>,
    pub groups: Vec<Group>,
    /// Tickets with MRs there and others not yet, when set apart.
    pub partial: Vec<Entry>,
}

impl Note {
    /// Tickets (complete or partial) and MRs without a ticket.
    pub fn counts(&self) -> (usize, usize) {
        let entries = self
            .groups
            .iter()
            .flat_map(|g| &g.entries)
            .chain(&self.partial);
        let mut tickets = 0;
        let mut mrs = 0;
        for e in entries {
            tickets += usize::from(e.ticket.is_some());
            mrs += e.mrs.len();
        }
        (tickets, mrs)
    }

    pub fn is_empty(&self) -> bool {
        self.groups.is_empty() && self.partial.is_empty()
    }

    /// "9 tickets · 14 MRs".
    pub fn count_text(&self) -> String {
        let (tickets, mrs) = self.counts();
        format!(
            "{} · {}",
            tn(tickets as u64, "{n} ticket", "{n} tickets"),
            tn(mrs as u64, "{n} MR", "{n} MRs")
        )
    }
}

fn parse(at: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(at)
        .ok()
        .map(|t| t.with_timezone(&Utc))
}

/// When `mr` reached `branch`: the arrival read from the branch (with the
/// statistics), else its merge into it; for an MR copied there with no
/// arrival known, its merge (it came after).
pub fn arrived_at(app: &App, mr: &TrackedMr, branch: &str) -> Option<DateTime<Utc>> {
    app.branch_arrivals
        .get(&(mr.id.clone(), branch.to_string()))
        .copied()
        .or_else(|| mr.merged_at.as_deref().and_then(parse))
}

fn on(app: &App, mr: &TrackedMr, branch: &str) -> bool {
    app.branch_presence(mr, branch)
        .is_some_and(|p| !p.is_missing())
}

fn mr_ref(mr: &TrackedMr) -> MrRef {
    MrRef {
        id: mr.id.clone(),
        title: mr.title.clone(),
        url: mr.web_url.clone(),
    }
}

/// What the note says, from what `app` knows of `branch`.
pub fn build(
    app: &App,
    branch: &str,
    environment: Option<String>,
    since: Option<DateTime<Utc>>,
    until: DateTime<Utc>,
    settings: &Settings,
) -> Note {
    let counted: Vec<&TrackedMr> = app
        .mrs
        .iter()
        .filter(|m| !m.title.is_empty() && m.state != GitlabMrState::Closed)
        .collect();
    // Arrived on the branch within the period, oldest first.
    let mut arrived: Vec<(&TrackedMr, Option<DateTime<Utc>>)> = counted
        .iter()
        .copied()
        .filter(|m| on(app, m, branch))
        .map(|m| (m, arrived_at(app, m, branch)))
        .filter(|(_, at)| match (since, at) {
            (Some(since), Some(at)) => *at > since && *at <= until,
            (Some(_), None) => false,
            (None, Some(at)) => *at <= until,
            (None, None) => true,
        })
        .collect();
    arrived.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.id.cmp(&b.0.id)));

    // A line per ticket (in the order its first MR arrived), then per MR
    // without one; each with its milestone and type for the grouping.
    let mut entries: Vec<(Entry, Option<String>)> = Vec::new();
    let mut by_ticket: HashMap<String, usize> = HashMap::new();
    for (mr, _) in &arrived {
        match &mr.linked_ticket {
            Some(t) => {
                if let Some(&i) = by_ticket.get(&t.id) {
                    entries[i].0.mrs.push(mr_ref(mr));
                    continue;
                }
                by_ticket.insert(t.id.clone(), entries.len());
                let missing = counted
                    .iter()
                    .filter(|m| m.linked_ticket.as_ref().is_some_and(|x| x.id == t.id))
                    .filter(|m| !on(app, m, branch))
                    .map(|m| mr_ref(m))
                    .collect();
                entries.push((
                    Entry {
                        ticket: Some(t.clone()),
                        mrs: vec![mr_ref(mr)],
                        missing,
                    },
                    mr.milestone.clone(),
                ));
            }
            None => entries.push((
                Entry {
                    ticket: None,
                    mrs: vec![mr_ref(mr)],
                    missing: Vec::new(),
                },
                mr.milestone.clone(),
            )),
        }
    }

    let mut partial = Vec::new();
    let mut keyed: Vec<(GroupKey, Entry)> = Vec::new();
    for (entry, milestone) in entries {
        if settings.partial && !entry.missing.is_empty() {
            partial.push(entry);
            continue;
        }
        let key = match settings.grouping {
            Grouping::Milestone => match milestone {
                Some(name) => GroupKey::Named(name),
                None => GroupKey::NoMilestone,
            },
            Grouping::TicketType => match &entry.ticket {
                None => GroupKey::NoTicket,
                Some(t) => match t.tracker_type.as_deref().map(str::trim) {
                    Some(kind) if !kind.is_empty() => GroupKey::Named(kind.to_string()),
                    _ => GroupKey::OtherType,
                },
            },
        };
        keyed.push((key, entry));
    }
    // Named groups by name, then the catch-alls; in each, the tickets before
    // the MRs without one, each in the order it arrived.
    keyed.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.ticket.is_none().cmp(&b.1.ticket.is_none()))
    });
    let mut groups: Vec<Group> = Vec::new();
    let mut last: Option<GroupKey> = None;
    for (key, entry) in keyed {
        if last.as_ref() != Some(&key) {
            groups.push(Group {
                title: key.title(),
                entries: Vec::new(),
            });
            last = Some(key);
        }
        if let Some(group) = groups.last_mut() {
            group.entries.push(entry);
        }
    }
    Note {
        project: app.project_name.clone().unwrap_or_default(),
        branch: branch.to_string(),
        environment,
        since,
        until,
        groups,
        partial,
    }
}

/// A group, in the note's order.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum GroupKey {
    Named(String),
    NoMilestone,
    OtherType,
    NoTicket,
}

impl GroupKey {
    fn title(&self) -> String {
        match self {
            GroupKey::Named(name) => name.clone(),
            GroupKey::NoMilestone => tl("No milestone").to_string(),
            GroupKey::OtherType => tl("Other tickets").to_string(),
            GroupKey::NoTicket => tl("Without a ticket").to_string(),
        }
    }
}

/// The environment deployed from `branch`, the latest first.
pub fn environment_of(
    overview: Option<&crate::gitlab_detail::ProjectOverview>,
    branch: &str,
) -> Option<String> {
    overview?
        .deployments
        .iter()
        .find(|d| d.reference == branch)
        .map(|d| d.environment.clone())
}

/// When the latest release tag was made.
pub fn latest_tag(
    overview: Option<&crate::gitlab_detail::ProjectOverview>,
) -> Option<(String, DateTime<Utc>)> {
    overview?
        .releases
        .iter()
        .filter_map(|r| Some((r.tag.clone(), parse(&r.committed_at)?)))
        .max_by_key(|(_, at)| *at)
}

/// "Since 2026-11-25 10:05" / "Over the last 14 days" / "Everything on it".
pub fn since_text(since: Option<DateTime<Utc>>) -> String {
    match since {
        Some(at) => tf(
            "since {when}",
            &[(
                "when",
                &at.with_timezone(&chrono::Local)
                    .format("%Y-%m-%d %H:%M")
                    .to_string(),
            )],
        ),
        None => tl("everything on it").to_string(),
    }
}

#[cfg(test)]
mod tests;
