//! How the MR compares with the other tracked ones: its wait for a first
//! review, its cycle time, its size, each against their median.

use chrono::{DateTime, Utc};

use super::super::next::{is_slow, up_for_review};
use super::super::tip::Stat;
use super::side::{text_width, tile_title};
use super::*;
use crate::next_step::{days_text, median, Actor};
use crate::utils::moment_text;

/// What a line compares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Measure {
    /// How long the current step has waited.
    Waiting,
    /// Up for review → first review (or now).
    FirstReview,
    /// Opening → merge.
    Cycle,
    /// Opening → now, for an open MR.
    OpenSoFar,
    /// Up for review → merge, for an MR that was a draft: the cycle time
    /// without the development.
    ReadyToMerge,
    /// Lines added and removed.
    Size,
}

/// A line of the tile: this MR's figure and the others'.
#[derive(Debug, Clone)]
pub struct Line {
    pub(super) measure: Measure,
    label: String,
    /// Days, or lines for [`Measure::Size`].
    pub(super) mine: f64,
    /// The others' median, in the same unit.
    pub(super) usual: Option<f64>,
    /// How many MRs the median is over.
    pub(super) sample: usize,
    /// The share of them this one is larger than, for [`Measure::Size`].
    percent: usize,
    from: Option<DateTime<Utc>>,
    /// `None`: still running.
    to: Option<DateTime<Utc>>,
    slow: bool,
}

fn parse(at: Option<&str>) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(at?)
        .ok()
        .map(|t| t.with_timezone(&Utc))
}

fn days(from: DateTime<Utc>, to: DateTime<Utc>) -> f64 {
    (to - from).num_minutes().max(0) as f64 / 1440.0
}

/// When the wait for the first review starts and ends. The end is `None`
/// while there was none: such an MR has no figure to give the median.
fn first_review(mr: &TrackedMr) -> Option<(DateTime<Utc>, Option<DateTime<Utc>>)> {
    let review = mr.review.as_ref()?;
    let first = parse(review.first_review_at.as_deref());
    // An approval on a draft nobody was asked to review: from its opening, as
    // the lifecycle does.
    let created = || first.and(parse(mr.created_at.as_deref()));
    Some((up_for_review(mr).or_else(created)?, first))
}

fn cycle(mr: &TrackedMr) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
    if mr.state != GitlabMrState::Merged {
        return None;
    }
    Some((
        parse(mr.created_at.as_deref())?,
        parse(mr.merged_at.as_deref())?,
    ))
}

/// Up for review → merge; `None` for a merge read before the reviews were.
fn ready_to_merge(mr: &TrackedMr) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
    mr.review.as_ref()?;
    let (_, merged) = cycle(mr)?;
    Some((up_for_review(mr)?, merged))
}

fn size(mr: &TrackedMr) -> Option<f64> {
    mr.diff_stats
        .as_ref()
        .map(|s| (s.additions + s.deletions) as f64)
}

/// The lines comparing `mr` with the other tracked MRs; empty when there is
/// nothing to compare with.
pub(super) fn lines(app: &App, mr: &TrackedMr, now: DateTime<Utc>) -> Vec<Line> {
    let others: Vec<&TrackedMr> = app
        .mrs
        .iter()
        .filter(|m| m.id != mr.id && !m.title.is_empty())
        .collect();
    let over = |figure: &dyn Fn(&TrackedMr) -> Option<f64>| -> Vec<f64> {
        others.iter().filter_map(|m| figure(m)).collect()
    };
    let timed = |measure, label: &str, from, to: Option<DateTime<Utc>>, sample: Vec<f64>| {
        let mine = days(from, to.unwrap_or(now));
        let count = sample.len();
        let usual = median(sample)?;
        Some(Line {
            measure,
            label: label.to_string(),
            mine,
            usual: Some(usual),
            sample: count,
            percent: 0,
            from: Some(from),
            to,
            slow: is_slow(mine, usual),
        })
    };
    let open = mr.state == GitlabMrState::Opened;
    let mut out = Vec::new();

    let step = crate::next_step::of(app, mr, app.config.gitlab_username.as_deref());
    if matches!(step.actor, Actor::Author | Actor::Reviewers | Actor::Merger) {
        if let Some(waited) = step.waited_days(now) {
            let usual = (step.actor == Actor::Reviewers)
                .then(|| crate::next_step::usual_first_review_days(app))
                .flatten();
            let who = if step.mine {
                tl("you").to_string()
            } else {
                step.who()
            };
            out.push(Line {
                measure: Measure::Waiting,
                label: tf("Waiting on {who}", &[("who", &who)]),
                mine: waited,
                usual,
                sample: 0,
                percent: 0,
                from: step.since,
                to: None,
                slow: usual.map_or(waited > 7.0, |u| is_slow(waited, u)),
            });
        }
    }
    // Without a review: still waiting while it is open; merged or closed, it
    // never had one.
    if let Some((from, first)) = first_review(mr).filter(|(_, first)| open || first.is_some()) {
        let sample = over(&|m| first_review(m).and_then(|(from, to)| Some(days(from, to?))));
        out.extend(timed(
            Measure::FirstReview,
            tl("Wait for first review"),
            from,
            first,
            sample,
        ));
    }
    let cycles = || over(&|m| cycle(m).map(|(from, to)| days(from, to)));
    if let Some((created, merged)) = cycle(mr) {
        out.extend(timed(
            Measure::Cycle,
            tl("Cycle time"),
            created,
            Some(merged),
            cycles(),
        ));
        let was_draft = mr.review.as_ref().is_some_and(|r| r.was_draft);
        // An MR put up for review as it was opened: the cycle time again.
        let ready = ready_to_merge(mr)
            .filter(|(ready, _)| was_draft && (*ready - created).num_minutes() >= 60);
        if let Some((ready, merged)) = ready {
            let sample = over(&|m| ready_to_merge(m).map(|(from, to)| days(from, to)));
            out.extend(timed(
                Measure::ReadyToMerge,
                tl("Ready → merge"),
                ready,
                Some(merged),
                sample,
            ));
        }
    } else if let Some(created) = parse(mr.created_at.as_deref()).filter(|_| open) {
        out.extend(timed(
            Measure::OpenSoFar,
            tl("Open so far"),
            created,
            None,
            cycles(),
        ));
    }
    if let Some(mine) = size(mr) {
        let sizes = over(&size);
        if !sizes.is_empty() {
            let below = sizes.iter().filter(|s| **s < mine).count();
            out.push(Line {
                measure: Measure::Size,
                label: tl("Size").to_string(),
                mine,
                sample: sizes.len(),
                percent: below * 100 / sizes.len(),
                usual: median(sizes),
                from: None,
                to: None,
                slow: false,
            });
        }
    }
    out
}

impl Line {
    fn value(&self, figure: f64) -> String {
        match self.measure {
            Measure::Size => tn(figure as u64, "{n} line", "{n} lines"),
            _ => days_text(figure),
        }
    }

    fn caption(&self) -> String {
        let usual = self.usual.map(|u| self.value(u));
        match (self.measure, usual) {
            (Measure::Size, _) => tf("larger than {p} %", &[("p", &self.percent.to_string())]),
            (Measure::Waiting, Some(u)) => tf("usually {v}", &[("v", &u)]),
            (Measure::OpenSoFar, Some(u)) => tf("median cycle {v}", &[("v", &u)]),
            (_, Some(u)) => tf("median {v}", &[("v", &u)]),
            (_, None) => tl("since the last move").to_string(),
        }
    }

    /// What the figure measures, from when to when, and what it is held to.
    pub(super) fn tip(&self, theme: &Theme, mr: &TrackedMr) -> Tip {
        let about = match self.measure {
            Measure::Waiting => {
                tl("Since when it waits, the days nobody it waits on was there left out")
            }
            Measure::FirstReview => {
                tl("From ready for review to the first review by someone else (bots left out).")
            }
            Measure::Cycle => tl("From the opening to the merge, time in draft included."),
            Measure::OpenSoFar => tl(
                "From the opening to now, against the time the merged MRs took from their opening.",
            ),
            Measure::ReadyToMerge => {
                tl("From up for review to the merge: the cycle time without the time in draft.")
            }
            Measure::Size => "",
        };
        let mut tip = Tip::new().title(self.label.as_str()).text(about);
        let (start, end) = match self.measure {
            Measure::Waiting => (tl("Since"), None),
            Measure::FirstReview => (tl("Up for review"), Some(tl("First review"))),
            Measure::Cycle => (tl("Created"), Some(tc("date", "Merged"))),
            Measure::OpenSoFar => (tl("Created"), None),
            Measure::ReadyToMerge => (tl("Up for review"), Some(tc("date", "Merged"))),
            Measure::Size => ("", None),
        };
        if let Some(from) = self.from {
            tip = tip.stat(Stat::new(start, moment_text(from)));
        }
        if let Some(end) = end {
            let at = self
                .to
                .map_or_else(|| tl("not yet").to_string(), moment_text);
            tip = tip.stat(Stat::new(end, at));
        }
        if let (Measure::Size, Some(diff)) = (self.measure, mr.diff_stats.as_ref()) {
            tip = tip
                .stat(
                    Stat::new(tl("Added"), format!("+{}", diff.additions))
                        .color(theme.tones.green.fg),
                )
                .stat(
                    Stat::new(tl("Removed"), format!("−{}", diff.deletions))
                        .color(theme.tones.red.fg),
                );
        }
        if let Some(usual) = self.usual {
            let sample = match self.sample {
                0 => String::new(),
                n => tn(n as u64, "{n} MR", "{n} MRs"),
            };
            tip = tip.stat(Stat::new(tl("Median"), self.value(usual)).note(sample));
        }
        let mine = Stat::new(tl("This MR"), self.value(self.mine)).strong();
        tip = tip.stat(if self.slow {
            mine.color(theme.tones.amber.fg)
        } else {
            mine
        });
        match self.measure {
            Measure::Size => tip.note(self.caption()),
            // Not every day: the absences are left out, as said above.
            Measure::Waiting => tip,
            _ => tip.note(tl("Every day counts, weekends included")),
        }
    }
}

/// The tile: a line per figure, its name cut first when room is short.
pub(super) fn tile(ui: &mut Ui, theme: &Theme, mr: &TrackedMr, lines: &[Line]) {
    tile_title(ui, theme, tl("Compared to the tracked MRs"));
    // As tight as the people's rows beside.
    ui.spacing_mut().interact_size.y = 20.0;
    let gap = 12.0;
    let strong = fonts::semibold(theme.text_size);
    let plain = egui::FontId::proportional(theme.text_size);
    let rows: Vec<(String, String)> = lines
        .iter()
        .map(|l| (l.value(l.mine), l.caption()))
        .collect();
    let widest = |ui: &Ui, texts: &mut dyn Iterator<Item = &str>, font: &egui::FontId| {
        texts
            .map(|t| text_width(ui, t, font.clone()).ceil())
            .fold(0.0, f32::max)
    };
    let values = widest(ui, &mut rows.iter().map(|r| r.0.as_str()), &strong);
    let captions = widest(ui, &mut rows.iter().map(|r| r.1.as_str()), &plain);
    let names = widest(ui, &mut lines.iter().map(|l| l.label.as_str()), &plain)
        .min(ui.available_width() - values - captions - gap * 2.0)
        .max(60.0);
    for (line, (value, caption)) in lines.iter().zip(&rows) {
        let row = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            let cell = |ui: &mut Ui, width: f32, text: RichText| {
                super::side::fixed(ui, width, |ui| {
                    ui.add(
                        egui::Label::new(text)
                            .truncate()
                            .selectable(false)
                            .show_tooltip_when_elided(false),
                    );
                });
            };
            cell(ui, names, RichText::new(&line.label));
            let color = if line.slow {
                theme.tones.amber.fg
            } else {
                theme.palette.text
            };
            cell(
                ui,
                values,
                RichText::new(value).font(strong.clone()).color(color),
            );
            let room = captions.min(ui.available_width());
            cell(ui, room, muted(theme, caption));
        });
        row.response
            .interact(Sense::hover())
            .rich(line.tip(theme, mr));
    }
}
