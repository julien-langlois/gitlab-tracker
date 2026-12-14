//! What the Retro page reads from the tracked MRs: the milestones to pick
//! from, and for one of them its scope, its figures, its day-by-day progress,
//! what came back and the longest waits. Team figures only, never a person's.

use super::*;

/// A milestone the page can show: its MRs' milestone, its days.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub title: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
    /// Closed on GitLab, or past its end.
    pub ended: bool,
    /// None of its MRs is open any more.
    pub done: bool,
}

/// How a fact reads: good news, worth watching, a problem, or plain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Good,
    Watch,
    Bad,
    Plain,
}

/// One sentence for the retrospective.
#[derive(Debug, Clone, PartialEq)]
pub struct Fact {
    pub mark: Mark,
    pub text: String,
}

/// An MR that came back: reverted, or sent back by its review several times.
#[derive(Debug, Clone, PartialEq)]
pub struct Back {
    pub id: String,
    pub title: String,
    pub what: String,
    pub mark: Mark,
}

/// One of the longest steps of the milestone's MRs.
#[derive(Debug, Clone, PartialEq)]
pub struct Wait {
    pub id: String,
    pub title: String,
    pub stage: Stage,
    pub days: f64,
}

/// A day of the milestone: MRs in it at its end, and merged by then.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Day {
    pub day: NaiveDate,
    pub scope: usize,
    pub merged: usize,
}

/// A revert merged during the milestone, on one of its MRs.
#[derive(Debug, Clone, PartialEq)]
pub struct Undone {
    pub id: String,
    pub by: String,
    pub day: NaiveDate,
    pub after: f64,
}

/// The figures that are compared with another milestone.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Figures {
    /// Median days from up for review to the first review.
    pub first_review: Option<f64>,
    /// Median days from approved to merged.
    pub to_merge: Option<f64>,
    /// Merged MRs without a ticket (`None` without a ticket tracker).
    pub no_ticket: Option<usize>,
}

/// The page for one milestone.
#[derive(Debug, Clone, Default)]
pub struct Model {
    pub title: String,
    pub start: Option<NaiveDate>,
    pub end: Option<NaiveDate>,
    /// MRs in the milestone now.
    pub scope: usize,
    pub merged: usize,
    /// Its distinct tickets among the merged MRs (with a ticket tracker).
    pub tickets: Option<usize>,
    pub still_open: usize,
    /// MRs that joined in its last [`Model::late_days`] days.
    pub late: usize,
    pub late_days: i64,
    /// MRs that were in it and left for another (or none).
    pub moved_out: usize,
    pub figures: Figures,
    pub undone: Vec<Undone>,
    pub hotfixes: usize,
    pub days: Vec<Day>,
    pub facts: Vec<Fact>,
    pub back: Vec<Back>,
    pub waits: Vec<Wait>,
    /// Merged MRs whose first review waited half a day or more while none of
    /// their reviewers was there, and the days in all.
    pub nobody: (usize, f64),
}

/// Whether `mr` was in milestone `title` at `at`: its last milestone change
/// by then set it (another milestone set takes it out). Without its history,
/// its milestone now, from its opening.
pub fn in_at(mr: &TrackedMr, title: &str, at: DateTime<Utc>) -> bool {
    match mr.milestone_events.as_deref() {
        Some(events) if !events.is_empty() => events
            .iter()
            .filter_map(|e| Some((board::parse_time(&e.at)?, e)))
            .filter(|(t, _)| *t <= at)
            .max_by_key(|(t, _)| *t)
            .is_some_and(|(_, e)| e.added && e.milestone.as_deref() == Some(title)),
        _ => {
            mr.milestone.as_deref() == Some(title)
                && board::time_of(mr.created_at.as_deref()).is_some_and(|c| c <= at)
        }
    }
}

/// Whether `mr` was ever in milestone `title`.
fn ever_in(mr: &TrackedMr, title: &str) -> bool {
    mr.milestone.as_deref() == Some(title)
        || mr.milestone_events.as_deref().is_some_and(|events| {
            events
                .iter()
                .any(|e| e.added && e.milestone.as_deref() == Some(title))
        })
}

/// When `mr` joined milestone `title` (its latest add), else its opening.
fn joined(mr: &TrackedMr, title: &str) -> Option<DateTime<Utc>> {
    mr.milestone_events
        .as_deref()
        .and_then(|events| {
            events
                .iter()
                .filter(|e| e.added && e.milestone.as_deref() == Some(title))
                .filter_map(|e| board::parse_time(&e.at))
                .max()
        })
        .or_else(|| board::time_of(mr.created_at.as_deref()))
}

fn day(at: DateTime<Utc>) -> NaiveDate {
    at.with_timezone(&chrono::Local).date_naive()
}

fn end_of(day: NaiveDate) -> DateTime<Utc> {
    day.and_hms_opt(23, 59, 59)
        .and_then(|d| d.and_local_timezone(chrono::Local).earliest())
        .map_or_else(Utc::now, |d| d.with_timezone(&Utc))
}

fn merged_at(mr: &TrackedMr) -> Option<DateTime<Utc>> {
    (mr.state == GitlabMrState::Merged)
        .then(|| board::time_of(mr.merged_at.as_deref()))
        .flatten()
}

/// The milestones of the tracked MRs that have a merged MR, the latest end
/// first. Its days: GitLab's start date, else its first MR's opening; its due
/// date, else its last merge. One GitLab no longer lists is closed.
pub fn choices(app: &App, today: NaiveDate) -> Vec<Choice> {
    let mut titles: Vec<String> = Vec::new();
    for mr in &app.mrs {
        let named = mr.milestone.iter().cloned().chain(
            mr.milestone_events
                .iter()
                .flatten()
                .filter(|e| e.added)
                .filter_map(|e| e.milestone.clone()),
        );
        for title in named {
            if !titles.contains(&title) {
                titles.push(title);
            }
        }
    }
    let date = |s: &Option<String>| {
        s.as_deref()
            .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
    };
    let mut list: Vec<Choice> = titles
        .into_iter()
        .filter_map(|title| {
            let mrs: Vec<&TrackedMr> = app.mrs.iter().filter(|m| ever_in(m, &title)).collect();
            let last_merge = mrs.iter().filter_map(|m| merged_at(m)).max()?;
            let known = app.milestones.iter().find(|m| m.title == title);
            let start = known.and_then(|m| date(&m.start_date)).or_else(|| {
                mrs.iter()
                    .filter_map(|m| board::time_of(m.created_at.as_deref()))
                    .min()
                    .map(day)
            })?;
            let end = known
                .and_then(|m| date(&m.due_date))
                .or_else(|| mrs.iter().find_map(|m| date(&m.milestone_due_date)))
                .unwrap_or_else(|| day(last_merge))
                .max(start);
            let ended = known.is_none_or(|m| m.is_closed()) || end < today;
            let done = !mrs.iter().any(|m| {
                m.state == GitlabMrState::Opened && m.milestone.as_deref() == Some(&title)
            });
            Some(Choice {
                title,
                start,
                end,
                ended,
                done,
            })
        })
        .collect();
    list.sort_by(|a, b| b.end.cmp(&a.end).then(a.title.cmp(&b.title)));
    list
}

/// The milestone shown first: the latest one that ended with all its MRs
/// merged or closed, else the latest that ended, else the latest.
pub fn default_pick(choices: &[Choice]) -> Option<&Choice> {
    choices
        .iter()
        .find(|c| c.ended && c.done)
        .or_else(|| choices.iter().find(|c| c.ended))
        .or(choices.first())
}

/// The one to compare `pick` with: the one that ended just before it.
pub fn default_compare<'a>(choices: &'a [Choice], pick: &Choice) -> Option<&'a Choice> {
    choices
        .iter()
        .filter(|c| c.title != pick.title && c.end < pick.end)
        .max_by_key(|c| c.end)
}

pub(super) fn median_of(mut values: Vec<f64>) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    let n = values.len();
    Some(if n % 2 == 1 {
        values[n / 2]
    } else {
        (values[n / 2 - 1] + values[n / 2]) / 2.0
    })
}

/// The compared figures of milestone `title`'s MRs.
pub fn figures(app: &App, title: &str) -> Figures {
    let (last, _) = super::super::milestones::flow_of(app);
    let now = Utc::now();
    let merged: Vec<&TrackedMr> = app
        .mrs
        .iter()
        .filter(|m| m.milestone.as_deref() == Some(title) && merged_at(m).is_some())
        .collect();
    let paths: Vec<_> = merged
        .iter()
        .filter_map(|m| delivery::path_of(app, m, &last))
        .collect();
    let stage = |i: usize, needs: fn(&delivery::Path) -> bool| {
        median_of(
            paths
                .iter()
                .filter(|p| needs(p))
                .filter_map(|p| p.stages(now)[i])
                .collect(),
        )
    };
    Figures {
        first_review: stage(1, |p| p.ready.is_some() && p.reviewed.is_some()),
        to_merge: stage(3, |p| p.approved.is_some()),
        no_ticket: app
            .tracker
            .is_some()
            .then(|| merged.iter().filter(|m| m.linked_ticket.is_none()).count()),
    }
}

/// The page for milestone `pick`, compared with `compare`'s figures.
pub fn model(app: &App, pick: &Choice, compare: Option<(&str, Figures)>) -> Model {
    let title = pick.title.as_str();
    let now = Utc::now();
    let (last, _) = super::super::milestones::flow_of(app);
    let ever: Vec<&TrackedMr> = app.mrs.iter().filter(|m| ever_in(m, title)).collect();
    let members: Vec<&TrackedMr> = ever
        .iter()
        .copied()
        .filter(|m| m.milestone.as_deref() == Some(title))
        .collect();
    let merged: Vec<&TrackedMr> = members
        .iter()
        .copied()
        .filter(|m| merged_at(m).is_some())
        .collect();
    let span = (pick.end - pick.start).num_days().max(1);
    let late_days = (span / 3).clamp(2, 14);
    let late_from = end_of(pick.end - Duration::days(late_days));
    let late = members
        .iter()
        .filter(|m| joined(m, title).is_some_and(|j| j > late_from))
        .count();
    let figures = figures(app, title);

    // Day by day: the MRs in it at each day's end, and merged by then.
    let mut days = Vec::new();
    let mut d = pick.start;
    let last_day = pick.end.min(day(now));
    while d <= last_day && days.len() < 366 {
        let at = end_of(d);
        days.push(Day {
            day: d,
            scope: ever.iter().filter(|m| in_at(m, title, at)).count(),
            merged: members
                .iter()
                .filter(|m| merged_at(m).is_some_and(|t| t <= at))
                .count(),
        });
        d += Duration::days(1);
    }

    // Reverts of its MRs, and its hotfixes.
    let mut undone: Vec<Undone> = app
        .mrs
        .iter()
        .filter_map(|revert| {
            let by_at = merged_at(revert)?;
            let (target, _) = delivery::reverted(app, revert)?;
            if target.milestone.as_deref() != Some(title) {
                return None;
            }
            let at = merged_at(target)?;
            Some(Undone {
                id: target.id.clone(),
                by: revert.id.clone(),
                day: day(by_at),
                after: board::days_between(at, by_at).max(0.0),
            })
        })
        .collect();
    undone.sort_by_key(|u| u.day);
    let hotfixes = merged
        .iter()
        .filter(|m| delivery::is_hotfix(app, m))
        .count();

    // What came back: reverted, or three review rounds and more.
    let mut back: Vec<Back> = undone
        .iter()
        .filter_map(|u| {
            let mr = app.mrs.iter().find(|m| m.id == u.id)?;
            Some(Back {
                id: u.id.clone(),
                title: mr.title.clone(),
                what: tf("reverted by !{id}", &[("id", &u.by)]),
                mark: Mark::Bad,
            })
        })
        .collect();
    let mut rounds: Vec<(u32, &TrackedMr)> = merged
        .iter()
        .filter_map(|m| Some((delivery::rounds_of(m)?, *m)))
        .filter(|(r, _)| *r >= 2)
        .collect();
    rounds.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.id.cmp(&b.1.id)));
    back.extend(rounds.iter().map(|(r, m)| Back {
        id: m.id.clone(),
        title: m.title.clone(),
        what: tn(u64::from(*r), "{n} review round", "{n} review rounds"),
        mark: Mark::Watch,
    }));
    back.truncate(5);

    // The longest steps, from up for review on.
    let mut waits: Vec<Wait> = merged
        .iter()
        .filter_map(|m| delivery::path_of(app, m, &last))
        .flat_map(|p| {
            let stages = p.stages(now);
            Stage::ALL
                .into_iter()
                .zip(stages)
                .skip(1)
                .filter_map(|(stage, d)| Some((stage, d?)))
                .map(|(stage, days)| Wait {
                    id: p.id.clone(),
                    title: p.title.clone(),
                    stage,
                    days,
                })
                .collect::<Vec<_>>()
        })
        .filter(|w| w.days >= 0.5)
        .collect();
    waits.sort_by(|a, b| b.days.total_cmp(&a.days).then(a.id.cmp(&b.id)));
    // Each MR once, at its longest step.
    let mut seen: Vec<String> = Vec::new();
    waits.retain(|w| {
        let first = !seen.contains(&w.id);
        seen.push(w.id.clone());
        first
    });
    waits.truncate(5);

    let nobody: Vec<f64> = merged
        .iter()
        .filter_map(|m| Some(delivery::path_of(app, m, &last)?.nobody))
        .filter(|days| *days >= 0.5)
        .collect();

    let moved_out = ever.len() - members.len();
    let still_open = members
        .iter()
        .filter(|m| m.state == GitlabMrState::Opened)
        .count();
    let mut model = Model {
        title: title.to_string(),
        start: Some(pick.start),
        end: Some(pick.end),
        scope: members.len(),
        merged: merged.len(),
        tickets: app.tracker.is_some().then(|| {
            let mut ids: Vec<&str> = merged
                .iter()
                .filter_map(|m| m.linked_ticket.as_ref().map(|t| t.id.as_str()))
                .collect();
            ids.sort_unstable();
            ids.dedup();
            ids.len()
        }),
        still_open,
        late,
        late_days,
        moved_out,
        figures,
        undone,
        hotfixes,
        days,
        facts: Vec::new(),
        back,
        waits,
        nobody: (nobody.len(), nobody.iter().sum()),
    };
    model.facts = facts(&model, &rounds, compare);
    model
}

/// "faster than 9 h in v2.2.0" or "slower…", when both are known.
fn versus(now: Option<f64>, before: Option<f64>, name: &str) -> Option<(bool, String)> {
    let (now, before) = (now?, before?);
    if (now - before).abs() < 1.0 / 24.0 {
        return None;
    }
    let args = [
        ("time", board::duration_text(before)),
        ("name", name.to_string()),
    ];
    let args: Vec<(&str, &str)> = args.iter().map(|(k, v)| (*k, v.as_str())).collect();
    Some(if now < before {
        (true, tf("faster than {time} in {name}", &args))
    } else {
        (false, tf("slower than {time} in {name}", &args))
    })
}

/// The comparison lines of the figures, for the cards: (better, text).
pub fn compared(model: &Model, compare: Option<(&str, Figures)>) -> [Option<(bool, String)>; 2] {
    let Some((name, before)) = compare else {
        return [None, None];
    };
    [
        versus(model.figures.first_review, before.first_review, name),
        versus(model.figures.to_merge, before.to_merge, name),
    ]
}

/// The sentences worth discussing, good news first.
fn facts(
    model: &Model,
    rounds: &[(u32, &TrackedMr)],
    compare: Option<(&str, Figures)>,
) -> Vec<Fact> {
    let mut facts = Vec::new();
    let [first, merge] = compared(model, compare);
    if let (Some(median), Some((better, against))) = (model.figures.first_review, first) {
        facts.push(Fact {
            mark: if better { Mark::Good } else { Mark::Watch },
            text: tf(
                "First reviews came after {time} (median, from up for review): {against}.",
                &[
                    ("time", &board::duration_text(median)),
                    ("against", &against),
                ],
            ),
        });
    }
    let (n, days) = model.nobody;
    if n > 0 {
        facts.push(Fact {
            mark: Mark::Plain,
            text: tn(
                n as u64,
                "{n} MR waited for its first review while none of its reviewers was there: {time}.",
                "{n} MRs waited for their first review while none of their reviewers was there: {time} in all.",
            )
            .replace("{time}", &board::duration_text(days)),
        });
    }
    if let Some(none) = model.figures.no_ticket {
        let before = compare.and_then(|(_, f)| f.no_ticket);
        if none == 0 && model.merged > 0 {
            facts.push(Fact {
                mark: Mark::Good,
                text: match (before, compare) {
                    (Some(b), Some((name, _))) if b > 0 => tf(
                        "Every merged MR had a ticket ({name}: {n} without).",
                        &[("name", name), ("n", &b.to_string())],
                    ),
                    _ => tl("Every merged MR had a ticket.").to_string(),
                },
            });
        } else if none > 0 {
            facts.push(Fact {
                mark: Mark::Watch,
                text: tn(
                    none as u64,
                    "{n} merged MR had no ticket.",
                    "{n} merged MRs had no ticket.",
                ),
            });
        }
    }
    if let Some(median) = model.figures.to_merge.filter(|d| *d >= 1.0) {
        let text = tf(
            "Approved MRs waited {time} to be merged (median).",
            &[("time", &board::duration_text(median))],
        );
        let text = match merge {
            Some((_, against)) => format!(
                "{} {}",
                text.trim_end_matches('.'),
                format_args!("— {against}.")
            ),
            None => text,
        };
        facts.push(Fact {
            mark: Mark::Watch,
            text,
        });
    }
    if model.late > 0 {
        facts.push(Fact {
            mark: Mark::Watch,
            text: tf(
                "{late} in its last {days} days.",
                &[
                    (
                        "late",
                        &tn(
                            model.late as u64,
                            "{n} MR joined the milestone",
                            "{n} MRs joined the milestone",
                        ),
                    ),
                    ("days", &model.late_days.to_string()),
                ],
            ),
        });
    }
    let sent_back = rounds.iter().filter(|(r, _)| *r >= 3).count();
    if sent_back > 0 {
        facts.push(Fact {
            mark: Mark::Watch,
            text: tn(
                sent_back as u64,
                "{n} MR went through 3 review rounds or more.",
                "{n} MRs went through 3 review rounds or more.",
            ),
        });
    }
    for u in &model.undone {
        facts.push(Fact {
            mark: Mark::Bad,
            text: tf(
                "!{id} was reverted by !{by}, {time} after its merge.",
                &[
                    ("id", &u.id),
                    ("by", &u.by),
                    ("time", &board::duration_text(u.after)),
                ],
            ),
        });
    }
    if model.still_open > 0 {
        facts.push(Fact {
            mark: Mark::Plain,
            text: tn(
                model.still_open as u64,
                "{n} MR of the milestone is still open.",
                "{n} MRs of the milestone are still open.",
            ),
        });
    }
    if model.moved_out > 0 {
        facts.push(Fact {
            mark: Mark::Plain,
            text: tn(
                model.moved_out as u64,
                "{n} MR was moved out of it.",
                "{n} MRs were moved out of it.",
            ),
        });
    }
    let order = |m: Mark| match m {
        Mark::Good => 0,
        Mark::Watch => 1,
        Mark::Bad => 2,
        Mark::Plain => 3,
    };
    facts.sort_by_key(|f| order(f.mark));
    facts
}
