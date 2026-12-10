//! The presentation of a milestone, for a sprint demo: full screen, an
//! opening slide (what reached production, what is still under way, how long
//! it took), then one slide per ticket delivered, with the first paragraph of
//! its MR's description, its way to production, its MRs and the presenter's
//! notes. Opened from the Milestones page (`F5`); `←` / `→` move, `N` shows
//! the notes, `O` opens the ticket, `Esc` leaves. The notes stay in the
//! window's preferences, never sent anywhere.

use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, Utc};
use gitlab_tracker_core::LinkedTicket;
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::models::{GitlabMrState, TrackedMr};

mod slides;
#[cfg(test)]
mod tests;

#[cfg(debug_assertions)]
pub use slides::for_development;
pub use slides::{keys, open, screen};

/// The milestone being presented and the slide shown.
#[derive(Debug, Clone, PartialEq)]
pub struct Show {
    /// The milestone's title.
    pub milestone: String,
    /// 0: the opening slide; then one per delivered ticket.
    pub slide: usize,
    /// The branch a ticket must have reached to count as delivered: the
    /// furthest the milestone reached, or the one picked on the opening slide.
    pub branch: String,
}

/// A presenter's note, as the preferences keep it.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct SavedNote {
    /// The project's id.
    pub project: String,
    /// The ticket (`#4310`) or, for an MR without one, the MR's id.
    pub key: String,
    pub text: String,
}

/// The presentation in the window: what is shown, and the notes.
#[derive(Debug)]
pub struct State {
    pub show: Option<Show>,
    /// The notes beside each slide; on unless turned off with `N`.
    pub notes_shown: bool,
    /// (project, key) → text.
    pub notes: HashMap<(String, String), String>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            show: None,
            notes_shown: true,
            notes: HashMap::new(),
        }
    }
}

impl State {
    pub fn saved(&self) -> Vec<SavedNote> {
        let mut out: Vec<SavedNote> = self
            .notes
            .iter()
            .filter(|(_, text)| !text.trim().is_empty())
            .map(|((project, key), text)| SavedNote {
                project: project.clone(),
                key: key.clone(),
                text: text.clone(),
            })
            .collect();
        out.sort_by(|a, b| (&a.project, &a.key).cmp(&(&b.project, &b.key)));
        out
    }

    pub fn load(&mut self, saved: &[SavedNote]) {
        self.notes = saved
            .iter()
            .map(|n| ((n.project.clone(), n.key.clone()), n.text.clone()))
            .collect();
    }
}

/// The demo's presenter's note, on the audit's bug.
pub fn seed_demo(state: &mut State, project: &str) {
    state.notes.insert(
        (project.to_string(), "#4102".to_string()),
        "Show a 500 before and after: the client now gets an error id, the backtrace stays in the logs."
            .to_string(),
    );
}

/// An MR as a slide shows it.
#[derive(Debug, Clone)]
pub struct SlideMr {
    pub id: String,
    pub title: String,
    pub author: String,
    /// Those who reviewed or approved it, its author left out.
    pub reviewers: Vec<String>,
    pub url: String,
}

/// A delivered ticket, or an MR without one.
#[derive(Debug, Clone)]
pub struct Slide {
    pub ticket: Option<LinkedTicket>,
    /// The ticket's type; none for an MR without a ticket.
    pub kind: Option<String>,
    pub title: String,
    /// The first paragraph of the first MR's description that has one, and
    /// that MR's id.
    pub summary: Option<(String, String)>,
    pub mrs: Vec<SlideMr>,
    /// Up for review → merged, the longest of its MRs, in days.
    pub review_days: Option<f64>,
    /// Merged → on the last branch, the longest of its MRs, in days.
    pub landing_days: Option<f64>,
    /// What the notes are kept under.
    pub key: String,
    /// The ticket's page, else the MR's.
    pub url: String,
}

/// The slides of a milestone, and the figures of its opening one.
#[derive(Debug, Clone)]
pub struct Deck {
    pub milestone: String,
    pub due: Option<NaiveDate>,
    /// The branch the deck counts as delivered to.
    pub last: String,
    /// Tickets every MR of which is on the last branch.
    pub tickets: usize,
    pub merged: usize,
    /// MRs of the milestone not on the last branch yet.
    pub under_way: usize,
    /// Up for review → on the last branch, the median over its MRs there, in days.
    pub median_days: Option<f64>,
    /// The delivered tickets by type, the commonest first; "" for the MRs
    /// without a ticket.
    pub by_type: Vec<(String, usize)>,
    pub slides: Vec<Slide>,
}

impl Deck {
    /// The opening slide and one per delivered ticket.
    pub fn len(&self) -> usize {
        self.slides.len() + 1
    }
}

fn parse(at: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(at)
        .ok()
        .map(|t| t.with_timezone(&Utc))
}

fn days(from: DateTime<Utc>, to: DateTime<Utc>) -> f64 {
    ((to - from).num_seconds().max(0) as f64) / 86_400.0
}

/// Where a presentation of `milestone` starts: the furthest branch of
/// `ordered` (the flow, in order) where a ticket of it is complete, else the
/// furthest an MR of it reached, else the last one.
pub fn furthest(app: &App, milestone: &str, ordered: &[String]) -> String {
    let mrs: Vec<&TrackedMr> = app
        .mrs
        .iter()
        .filter(|m| !m.title.is_empty() && m.state != GitlabMrState::Closed)
        .filter(|m| m.milestone.as_deref().unwrap_or_default() == milestone)
        .collect();
    let there = |m: &TrackedMr, b: &str| {
        m.state == GitlabMrState::Merged
            && app.branch_presence(m, b).is_some_and(|p| !p.is_missing())
    };
    let complete = |b: &str| {
        mrs.iter()
            .filter_map(|m| m.linked_ticket.as_ref())
            .any(|t| {
                mrs.iter()
                    .filter(|m| m.linked_ticket.as_ref().is_some_and(|x| x.id == t.id))
                    .all(|m| there(m, b))
            })
    };
    let reached = |b: &str| mrs.iter().any(|m| there(m, b));
    ordered
        .iter()
        .rev()
        .find(|b| complete(b))
        .or_else(|| ordered.iter().rev().find(|b| reached(b)))
        .or(ordered.last())
        .cloned()
        .unwrap_or_default()
}

/// The first paragraph of a description: its first block of text, past the
/// headings, comments and empty lines, at most about 400 characters.
pub fn first_paragraph(description: &str) -> Option<String> {
    let mut lines: Vec<&str> = Vec::new();
    let mut in_comment = false;
    for line in description.lines() {
        let line = line.trim();
        if in_comment {
            in_comment = !line.contains("-->");
            continue;
        }
        if line.starts_with("<!--") {
            in_comment = !line.contains("-->");
            continue;
        }
        if line.is_empty() {
            if lines.is_empty() {
                continue;
            }
            break;
        }
        if line.starts_with('#') || line.starts_with("---") {
            if lines.is_empty() {
                continue;
            }
            break;
        }
        lines.push(line);
    }
    let text = lines.join(" ");
    if text.is_empty() {
        return None;
    }
    const MOST: usize = 400;
    if text.chars().count() <= MOST {
        return Some(text);
    }
    let cut: String = text.chars().take(MOST).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(head, _)| head);
    Some(format!("{cut}…"))
}

fn slide_mr(mr: &TrackedMr) -> SlideMr {
    let mut reviewers: Vec<String> = Vec::new();
    let known = |list: &[String], login: &str| {
        list.iter()
            .any(|d| d == login || crate::utils::matches_gitlab_username(d, login))
    };
    // Reviewers are display strings, approvers logins: one entry each.
    for who in &mr.reviewers {
        if *who != mr.author && !reviewers.contains(who) {
            reviewers.push(who.clone());
        }
    }
    for login in &mr.approved_by {
        if !known(&reviewers, login) && !known(std::slice::from_ref(&mr.author), login) {
            reviewers.push(login.clone());
        }
    }
    SlideMr {
        id: mr.id.clone(),
        title: mr.title.clone(),
        author: mr.author.clone(),
        reviewers,
        url: mr.web_url.clone(),
    }
}

/// The deck of `milestone` in `app`. `delivered(mr)`: whether the MR is on
/// the last branch; `arrived(mr)`: when it got there.
pub fn build(
    app: &App,
    milestone: &str,
    due: Option<NaiveDate>,
    last: &str,
    delivered: &dyn Fn(&TrackedMr) -> bool,
    arrived: &dyn Fn(&TrackedMr) -> Option<DateTime<Utc>>,
) -> Deck {
    let mrs: Vec<&TrackedMr> = app
        .mrs
        .iter()
        .filter(|m| !m.title.is_empty() && m.state != GitlabMrState::Closed)
        .filter(|m| m.milestone.as_deref().unwrap_or_default() == milestone)
        .collect();
    let is_done = |m: &TrackedMr| m.state == GitlabMrState::Merged && delivered(m);
    let ready_at = |m: &TrackedMr| {
        m.review
            .as_ref()
            .and_then(|r| r.up_for_review_at())
            .or(m.created_at.as_deref())
            .and_then(parse)
    };
    let merged_at = |m: &TrackedMr| m.merged_at.as_deref().and_then(parse);

    // Each ticket with its MRs of the milestone, in the order first seen.
    let mut groups: Vec<(Option<LinkedTicket>, Vec<&TrackedMr>)> = Vec::new();
    let mut by_ticket: HashMap<String, usize> = HashMap::new();
    for mr in &mrs {
        match &mr.linked_ticket {
            Some(t) => match by_ticket.get(&t.id) {
                Some(&i) => groups[i].1.push(mr),
                None => {
                    by_ticket.insert(t.id.clone(), groups.len());
                    groups.push((Some(t.clone()), vec![mr]));
                }
            },
            None => groups.push((None, vec![mr])),
        }
    }

    let mut slides: Vec<Slide> = Vec::new();
    for (ticket, list) in groups {
        if !list.iter().all(|m| is_done(m)) {
            continue;
        }
        let longest = |f: &dyn Fn(&TrackedMr) -> Option<f64>| {
            list.iter()
                .filter_map(|m| f(m))
                .fold(None, |most: Option<f64>, d| {
                    Some(most.map_or(d, |m| m.max(d)))
                })
        };
        let review_days = longest(&|m| Some(days(ready_at(m)?, merged_at(m)?)));
        let landing_days = longest(&|m| Some(days(merged_at(m)?, arrived(m)?)));
        let summary = list
            .iter()
            .find_map(|m| first_paragraph(&m.description).map(|text| (text, m.id.clone())));
        let first = list[0];
        slides.push(Slide {
            kind: ticket
                .as_ref()
                .map(|t| t.tracker_type.clone().unwrap_or_default()),
            title: ticket
                .as_ref()
                .map_or_else(|| first.title.clone(), |t| t.subject.clone()),
            key: ticket
                .as_ref()
                .map_or_else(|| first.id.clone(), |t| format!("#{}", t.id)),
            url: ticket
                .as_ref()
                .map_or_else(|| first.web_url.clone(), |t| t.url.clone()),
            mrs: list.iter().map(|m| slide_mr(m)).collect(),
            summary,
            review_days,
            landing_days,
            ticket,
        });
    }

    // By type, the commonest first; the MRs without a ticket last.
    let mut by_type: Vec<(String, usize)> = Vec::new();
    for s in &slides {
        let kind = s.kind.clone().unwrap_or_default();
        match by_type.iter_mut().find(|(k, _)| *k == kind) {
            Some((_, n)) => *n += 1,
            None => by_type.push((kind, 1)),
        }
    }
    by_type.sort_by(|a, b| {
        (a.0.is_empty(), std::cmp::Reverse(a.1), &a.0).cmp(&(
            b.0.is_empty(),
            std::cmp::Reverse(b.1),
            &b.0,
        ))
    });
    let rank = |kind: &Option<String>| {
        let kind = kind.clone().unwrap_or_default();
        by_type
            .iter()
            .position(|(k, _)| *k == kind)
            .unwrap_or(usize::MAX)
    };
    slides.sort_by(|a, b| (rank(&a.kind), &a.key).cmp(&(rank(&b.kind), &b.key)));

    let median_days = crate::next_step::median(
        mrs.iter()
            .filter(|m| is_done(m))
            .filter_map(|m| Some(days(ready_at(m)?, arrived(m)?)))
            .collect(),
    );
    Deck {
        milestone: milestone.to_string(),
        due,
        last: last.to_string(),
        tickets: slides.iter().filter(|s| s.ticket.is_some()).count(),
        merged: mrs
            .iter()
            .filter(|m| m.state == GitlabMrState::Merged)
            .count(),
        under_way: mrs.iter().filter(|m| !is_done(m)).count(),
        median_days,
        by_type,
        slides,
    }
}
