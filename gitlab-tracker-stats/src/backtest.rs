//! How right past forecasts were: the forecasts the Forecasts tab would have
//! made a few weeks ago, from the weeks before, against what then happened.
//!
//! A forecast made at a date reads the [`HISTORY_WEEKS`] weeks before it and
//! forecasts the [`AHEAD_WEEKS`] after it: the throughput, the median time to
//! merge and the MRs left open at the end, each with its 85 % range drawn by
//! bootstrap from those weeks. The latest is made [`AHEAD_WEEKS`] weeks ago
//! (its outcome is known in full), the others a week apart before it.

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::aggregator::{latest_per_mr, percentile};
use crate::db::StoredSnapshot;
use crate::metrics::PerMrMetrics;
use crate::snapshot::SnapshotTrigger;
use crate::spread::XorShift;

/// The weeks a forecast reads.
pub const HISTORY_WEEKS: usize = 8;
/// The weeks a forecast looks ahead.
pub const AHEAD_WEEKS: usize = 4;
/// The forecasts scored, a week apart.
pub const FORECASTS: usize = 6;
/// The weeks of history the backtest needs.
pub const SPAN_WEEKS: usize = HISTORY_WEEKS + AHEAD_WEEKS + FORECASTS - 1;

const DRAWS: usize = 2000;
/// The range: 85 % of the draws, 7.5 % left out on each side.
const LOW: f64 = 7.5;
const HIGH: f64 = 92.5;

/// The figure a forecast is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BacktestKind {
    /// MRs merged a week.
    Throughput,
    /// Median time to merge, in hours.
    MedianTimeToMerge,
    /// MRs open at the end of the weeks ahead.
    OpenAtEnd,
}

/// One figure of a past forecast, against what happened.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BacktestFigure {
    pub kind: BacktestKind,
    pub forecast: f64,
    /// The 85 % range.
    pub low: f64,
    pub high: f64,
    pub actual: f64,
}

impl BacktestFigure {
    /// Whether what happened fell in the 85 % range.
    pub fn in_range(&self) -> bool {
        self.low - 1e-9 <= self.actual && self.actual <= self.high + 1e-9
    }
}

/// The latest past forecast in full, and the score of the last ones.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Backtest {
    /// When the latest forecast was made, and the end of what it forecast.
    pub made_at: String,
    pub until: String,
    pub figures: Vec<BacktestFigure>,
    /// Over the last forecasts: how many were made, how many figures could
    /// be checked, how many fell in their range.
    pub forecasts: usize,
    pub scored: usize,
    pub hits: usize,
}

/// Each MR as its latest snapshot says.
struct Life {
    opened: DateTime<Utc>,
    finished: Option<DateTime<Utc>>,
    merged: bool,
    cycle: Option<f64>,
}

fn parse(at: Option<&str>) -> Option<DateTime<Utc>> {
    at?.parse().ok()
}

/// The backtest of `snapshots` (with their `metrics`, parallel), which cover
/// the [`SPAN_WEEKS`] weeks before `now`; `None` when not one forecast could
/// be made (too few merges in the weeks it reads).
pub fn backtest(
    snapshots: &[StoredSnapshot],
    metrics: &[PerMrMetrics],
    now: DateTime<Utc>,
) -> Option<Backtest> {
    let lives: Vec<Life> = latest_per_mr(snapshots)
        .into_iter()
        .filter_map(|i| {
            let s = &snapshots[i].snapshot;
            let (finished, merged) = match s.trigger {
                SnapshotTrigger::OnMerge => (parse(s.merged_at.as_deref()), true),
                SnapshotTrigger::OnClose => (
                    parse(s.updated_at.as_deref())
                        .or_else(|| parse(Some(&snapshots[i].recorded_at))),
                    false,
                ),
                _ => (None, false),
            };
            Some(Life {
                opened: parse(s.created_at.as_deref())?,
                finished,
                merged,
                cycle: metrics[i].cycle_time_hours,
            })
        })
        .collect();
    let week = Duration::weeks(1);
    let start = now - week * SPAN_WEEKS as i32;
    let bin = |at: DateTime<Utc>| -> Option<usize> {
        (at >= start && at < now)
            .then(|| ((at - start).num_seconds() / week.num_seconds()) as usize)
    };
    // Week by week: merges, their times, and the net flow (opened − finished).
    let mut merges = [0_usize; SPAN_WEEKS];
    let mut cycles: Vec<Vec<f64>> = vec![Vec::new(); SPAN_WEEKS];
    let mut net = [0_i64; SPAN_WEEKS];
    for life in &lives {
        if let Some(i) = bin(life.opened) {
            net[i] += 1;
        }
        if let Some(i) = life.finished.and_then(bin) {
            net[i] -= 1;
            if life.merged {
                merges[i] += 1;
                if let Some(c) = life.cycle {
                    cycles[i].push(c);
                }
            }
        }
    }
    let open_at = |t: DateTime<Utc>| {
        lives
            .iter()
            // An MR opened at `t` counts in the week after, as one finished
            // at `t` does: open at `t`, it is not; finished, it is not yet.
            .filter(|l| l.opened < t && l.finished.is_none_or(|f| f >= t))
            .count() as f64
    };
    let mut made = Vec::new();
    for k in 0..FORECASTS {
        // The forecast made at the start of week `at`.
        let at = SPAN_WEEKS - AHEAD_WEEKS - k;
        let before = at - HISTORY_WEEKS..at;
        let after = at..at + AHEAD_WEEKS;
        if merges[before.clone()].iter().sum::<usize>() < 3 {
            continue;
        }
        let made_at = start + week * at as i32;
        let until = made_at + week * AHEAD_WEEKS as i32;
        let mut rng = XorShift::new(0x5EED ^ (k as u64 + 1));
        let mut figures = Vec::new();

        // Throughput: four weeks drawn from the eight.
        let weekly: Vec<f64> = merges[before.clone()].iter().map(|n| *n as f64).collect();
        let draws = sorted((0..DRAWS).map(|_| {
            (0..AHEAD_WEEKS)
                .map(|_| weekly[rng.below(weekly.len())])
                .sum::<f64>()
                / AHEAD_WEEKS as f64
        }));
        let actual = merges[after.clone()].iter().sum::<usize>() as f64 / AHEAD_WEEKS as f64;
        figures.push(figure(
            BacktestKind::Throughput,
            weekly.iter().sum::<f64>() / weekly.len() as f64,
            &draws,
            Some(actual),
        ));

        // Median time to merge: as many merges as four usual weeks.
        let past: Vec<f64> = sorted(cycles[before.clone()].iter().flatten().copied());
        let ahead: Vec<f64> = sorted(cycles[after.clone()].iter().flatten().copied());
        if past.len() >= 3 {
            let take = (past.len() * AHEAD_WEEKS / HISTORY_WEEKS).max(1);
            let draws = sorted((0..DRAWS).map(|_| {
                let pick = sorted((0..take).map(|_| past[rng.below(past.len())]));
                percentile(&pick, 50.0).unwrap_or(0.0)
            }));
            if let Some(forecast) = percentile(&past, 50.0) {
                figures.push(figure(
                    BacktestKind::MedianTimeToMerge,
                    forecast,
                    &draws,
                    percentile(&ahead, 50.0),
                ));
            }
        }

        // Open MRs at the end: today's, plus four weeks of net flow.
        let open = open_at(made_at);
        let flows: Vec<f64> = net[before].iter().map(|n| *n as f64).collect();
        let draws = sorted((0..DRAWS).map(|_| {
            let added: f64 = (0..AHEAD_WEEKS)
                .map(|_| flows[rng.below(flows.len())])
                .sum();
            (open + added).max(0.0)
        }));
        let mean = flows.iter().sum::<f64>() / flows.len() as f64;
        figures.push(figure(
            BacktestKind::OpenAtEnd,
            (open + mean * AHEAD_WEEKS as f64).max(0.0),
            &draws,
            Some(open_at(until)),
        ));
        made.push((made_at, until, figures));
    }
    let (made_at, until, figures) = made.first()?.clone();
    let checked: Vec<&BacktestFigure> = made.iter().flat_map(|(_, _, f)| known(f)).collect();
    Some(Backtest {
        made_at: made_at.to_rfc3339(),
        until: until.to_rfc3339(),
        forecasts: made.len(),
        scored: checked.len(),
        hits: checked.iter().filter(|f| f.in_range()).count(),
        figures,
    })
}

fn sorted(values: impl Iterator<Item = f64>) -> Vec<f64> {
    let mut v: Vec<f64> = values.collect();
    v.sort_by(f64::total_cmp);
    v
}

/// A figure whose range is the middle 85 % of `draws` (sorted). `actual`
/// unknown: the figure is left out.
fn figure(kind: BacktestKind, forecast: f64, draws: &[f64], actual: Option<f64>) -> BacktestFigure {
    BacktestFigure {
        kind,
        forecast,
        low: percentile(draws, LOW).unwrap_or(forecast),
        high: percentile(draws, HIGH).unwrap_or(forecast),
        actual: actual.unwrap_or(f64::NAN),
    }
}

/// The figures whose outcome is known.
pub fn known(figures: &[BacktestFigure]) -> impl Iterator<Item = &BacktestFigure> {
    figures.iter().filter(|f| !f.actual.is_nan())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::MrStatsSnapshot;

    fn merged(id: usize, opened: DateTime<Utc>, hours: i64) -> StoredSnapshot {
        let merged = opened + Duration::hours(hours);
        StoredSnapshot {
            id: 0,
            recorded_at: merged.to_rfc3339(),
            snapshot: MrStatsSnapshot {
                mr_id: id.to_string(),
                project_id: "1".into(),
                title: String::new(),
                trigger: SnapshotTrigger::OnMerge,
                author: "a".into(),
                assignee: None,
                reviewers: Vec::new(),
                merged_by: None,
                milestone: None,
                labels: Vec::new(),
                target_branch: "main".into(),
                state: "merged".into(),
                created_at: Some(opened.to_rfc3339()),
                merged_at: Some(merged.to_rfc3339()),
                updated_at: Some(merged.to_rfc3339()),
                ready_at: None,
                files_changed: 1,
                additions: 1,
                deletions: 0,
                commits_count: 1,
                diff_difficulty: None,
                user_notes_count: 0,
                pipeline_count: 0,
                pipeline_failure_count: 0,
            },
        }
    }

    #[test]
    fn a_steady_team_is_forecast_right() {
        let now: DateTime<Utc> = "2026-12-15T12:00:00Z".parse().unwrap();
        // Three MRs a week, each merged in a day, for the whole span.
        let mut snapshots = Vec::new();
        for w in 0..SPAN_WEEKS as i64 {
            for k in 0..3 {
                let opened = now - Duration::weeks(SPAN_WEEKS as i64 - w) + Duration::days(k);
                snapshots.push(merged(snapshots.len(), opened, 24));
            }
        }
        let metrics: Vec<PerMrMetrics> =
            snapshots.iter().map(PerMrMetrics::from_snapshot).collect();
        let b = backtest(&snapshots, &metrics, now).expect("a backtest");
        assert_eq!(b.forecasts, FORECASTS);
        let throughput = &b.figures[0];
        assert_eq!(throughput.kind, BacktestKind::Throughput);
        assert!((throughput.forecast - 3.0).abs() < 1e-9 && throughput.in_range());
        assert_eq!(b.figures[1].forecast, 24.0);
        // Every figure of a steady flow falls in its range.
        assert_eq!(b.hits, b.scored);
        assert_eq!(b.scored, 3 * FORECASTS);
    }

    #[test]
    fn no_merge_no_forecast() {
        let now: DateTime<Utc> = "2026-12-15T12:00:00Z".parse().unwrap();
        assert_eq!(backtest(&[], &[], now), None);
    }
}
