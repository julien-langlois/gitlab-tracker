//! The window's figures period by period, oldest first, for the lines under
//! the Statistics page's figures: week by week over a window up to four
//! months, month by month (spans of about 30 days) beyond and for all time.
//!
//! Each figure reads as its card does: the throughput per week, the medians
//! in hours, the pipeline failure rate as a share. The merges are counted at
//! their merge; the open MRs at the end of each period.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::aggregator::{percentile, QueryFilter, TimeWindow};
use crate::db::StoredSnapshot;
use crate::metrics::PerMrMetrics;
use crate::snapshot::SnapshotTrigger;

/// How long one period of a series is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeriesStep {
    /// Seven days.
    Week,
    /// About a month: the window cut into spans of about 30 days.
    Month,
}

/// The most months a series shows over all time: the last two years.
pub const MAX_MONTHS: usize = 24;

/// The longest window read week by week (in days); a longer one is read
/// month by month.
const WEEKLY_UP_TO_DAYS: i64 = 120;

/// A month's length, in days.
const MONTH_DAYS: f64 = 30.44;

/// One period of a series and its figures.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatPeriod {
    /// When it starts and ends (RFC 3339, end exclusive).
    pub start: String,
    pub end: String,
    /// MRs merged in it.
    pub merged: usize,
    /// Those merges per week of the period.
    pub throughput_per_week: f64,
    /// Median time from the opening to the merge of its merges, in hours;
    /// `None` without a merge.
    pub cycle_time_median_hours: Option<f64>,
    pub cycle_time_sample_size: usize,
    /// Median time from up for review to the merge, in hours; `None` when
    /// none of its merges knows when it was put up for review.
    pub ready_to_merge_median_hours: Option<f64>,
    pub ready_to_merge_sample_size: usize,
    /// Mean share of failed pipelines of its merges that ran some; `None`
    /// when none did.
    pub pipeline_failure_rate: Option<f64>,
    pub pipeline_sample_size: usize,
    /// MRs open at its end: opened before, not merged or closed yet.
    pub open_at_end: usize,
}

/// The window's periods, oldest first, and how long each is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatSeries {
    pub step: SeriesStep,
    pub periods: Vec<StatPeriod>,
}

/// An MR's life: when it was opened, and when it was merged or closed
/// (`None`: open still).
type Life = (Option<DateTime<Utc>>, Option<DateTime<Utc>>);

fn parse(at: Option<&str>) -> Option<DateTime<Utc>> {
    at?.parse().ok()
}

/// The periods of `filter`'s window at `now`: (start, length, step). A window
/// up to four months goes week by week, the last week ending now; a longer
/// one month by month. All time starts at the oldest date in `snapshots`, at
/// most [`MAX_MONTHS`] back.
fn periods(
    filter: &QueryFilter,
    snapshots: &[StoredSnapshot],
    now: DateTime<Utc>,
) -> Option<(DateTime<Utc>, Duration, usize, SeriesStep)> {
    let (end, days) = match &filter.window {
        Some(TimeWindow::LastDays(days)) => (now, i64::from(*days)),
        Some(TimeWindow::Range { from, to }) => {
            let from: DateTime<Utc> = from.parse().ok()?;
            let to: DateTime<Utc> = to.parse().ok()?;
            (to, (to - from).num_days())
        }
        None => {
            let oldest = snapshots
                .iter()
                .filter_map(|s| {
                    parse(s.snapshot.created_at.as_deref())
                        .or_else(|| parse(Some(s.recorded_at.as_str())))
                })
                .min()?;
            let months = (((now - oldest).num_days() as f64) / MONTH_DAYS).ceil() as usize;
            let months = months.clamp(1, MAX_MONTHS);
            let length = Duration::seconds((MONTH_DAYS * 86_400.0) as i64);
            return Some((now, length, months, SeriesStep::Month));
        }
    };
    if days <= 0 {
        return None;
    }
    if days <= WEEKLY_UP_TO_DAYS {
        let weeks = (days / 7).max(1) as usize;
        Some((end, Duration::days(7), weeks, SeriesStep::Week))
    } else {
        let months = ((days as f64 / MONTH_DAYS).round() as usize).max(1);
        let length = Duration::seconds(days * 86_400 / months as i64);
        Some((end, length, months, SeriesStep::Month))
    }
}

/// The figures of `snapshots` (with their `metrics`, parallel) period by
/// period over `filter`'s window at `now`; `None` for a window that has no
/// period (empty, or all time with nothing recorded).
pub fn series(
    snapshots: &[StoredSnapshot],
    metrics: &[PerMrMetrics],
    filter: &QueryFilter,
    now: DateTime<Utc>,
) -> Option<StatSeries> {
    let (end, length, count, step) = periods(filter, snapshots, now)?;
    let start_of = |i: usize| end - length * (count - i) as i32;

    // Each merge once (a backfill may record it twice), at its merge.
    let mut seen = HashSet::new();
    let merges: Vec<(DateTime<Utc>, &PerMrMetrics)> = snapshots
        .iter()
        .zip(metrics)
        .rev()
        .filter(|(_, m)| {
            m.trigger == SnapshotTrigger::OnMerge
                && seen.insert((m.project_id.as_str(), m.mr_id.as_str()))
        })
        .filter_map(|(s, m)| Some((parse(s.snapshot.merged_at.as_deref())?, m)))
        .collect();

    // Each MR's life: opened when, finished (merged or closed) when, as its
    // latest snapshot says (reopened: open again).
    let mut lives: HashMap<(&str, &str), Life> = HashMap::new();
    for s in snapshots {
        let snap = &s.snapshot;
        let finished = match s.snapshot.trigger {
            SnapshotTrigger::OnMerge => parse(snap.merged_at.as_deref()),
            SnapshotTrigger::OnClose => {
                parse(snap.updated_at.as_deref()).or_else(|| parse(Some(s.recorded_at.as_str())))
            }
            _ => None,
        };
        let life = lives
            .entry((snap.project_id.as_str(), snap.mr_id.as_str()))
            .or_insert((None, None));
        life.0 = life.0.or(parse(snap.created_at.as_deref()));
        // Snapshots come oldest first: the latest one decides.
        life.1 = finished;
    }

    let periods = (0..count)
        .map(|i| {
            let (start, stop) = (start_of(i), start_of(i + 1));
            let within: Vec<&PerMrMetrics> = merges
                .iter()
                .filter(|(at, _)| *at >= start && *at < stop)
                .map(|(_, m)| *m)
                .collect();
            let sorted = |values: Vec<f64>| {
                let mut values = values;
                values.sort_by(f64::total_cmp);
                values
            };
            let cycles = sorted(within.iter().filter_map(|m| m.cycle_time_hours).collect());
            let readies = sorted(
                within
                    .iter()
                    .filter_map(|m| m.ready_to_merge_hours)
                    .collect(),
            );
            let failures: Vec<f64> = within
                .iter()
                .filter_map(|m| m.pipeline_failure_rate)
                .collect();
            let days = (stop - start).num_seconds() as f64 / 86_400.0;
            StatPeriod {
                start: start.to_rfc3339(),
                end: stop.to_rfc3339(),
                merged: within.len(),
                throughput_per_week: within.len() as f64 / days * 7.0,
                cycle_time_median_hours: percentile(&cycles, 50.0),
                cycle_time_sample_size: cycles.len(),
                ready_to_merge_median_hours: percentile(&readies, 50.0),
                ready_to_merge_sample_size: readies.len(),
                pipeline_failure_rate: (!failures.is_empty())
                    .then(|| failures.iter().sum::<f64>() / failures.len() as f64),
                pipeline_sample_size: failures.len(),
                open_at_end: lives
                    .values()
                    .filter(|(opened, finished)| {
                        opened.is_some_and(|o| o < stop) && finished.is_none_or(|f| f >= stop)
                    })
                    .count(),
            }
        })
        .collect();
    Some(StatSeries { step, periods })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::MrStatsSnapshot;

    fn at(s: &str) -> DateTime<Utc> {
        s.parse().unwrap()
    }

    fn snapshot(
        id: &str,
        trigger: SnapshotTrigger,
        created: &str,
        merged: Option<&str>,
        recorded: &str,
    ) -> StoredSnapshot {
        StoredSnapshot {
            id: 0,
            recorded_at: recorded.into(),
            snapshot: MrStatsSnapshot {
                mr_id: id.into(),
                project_id: "1".into(),
                title: String::new(),
                trigger,
                author: "a".into(),
                assignee: None,
                reviewers: Vec::new(),
                merged_by: None,
                milestone: None,
                labels: Vec::new(),
                target_branch: "main".into(),
                state: String::new(),
                created_at: Some(created.into()),
                merged_at: merged.map(Into::into),
                updated_at: merged.map(Into::into),
                ready_at: None,
                files_changed: 1,
                additions: 1,
                deletions: 0,
                commits_count: 1,
                diff_difficulty: None,
                user_notes_count: 0,
                pipeline_count: 2,
                pipeline_failure_count: 1,
            },
        }
    }

    fn read(snapshots: &[StoredSnapshot], window: Option<TimeWindow>, now: &str) -> StatSeries {
        let metrics: Vec<PerMrMetrics> =
            snapshots.iter().map(PerMrMetrics::from_snapshot).collect();
        let filter = QueryFilter {
            window,
            ..QueryFilter::default()
        };
        series(snapshots, &metrics, &filter, at(now)).expect("a series")
    }

    #[test]
    fn thirty_days_read_week_by_week_and_each_merge_counts_once_at_its_merge() {
        let now = "2026-12-15T12:00:00Z";
        let snapshots = vec![
            // Merged in the last week, recorded twice (a backfill).
            snapshot(
                "1",
                SnapshotTrigger::OnMerge,
                "2026-12-10T12:00:00Z",
                Some("2026-12-12T12:00:00Z"),
                "2026-12-12T12:00:00Z",
            ),
            snapshot(
                "1",
                SnapshotTrigger::OnMerge,
                "2026-12-10T12:00:00Z",
                Some("2026-12-12T12:00:00Z"),
                "2026-12-13T12:00:00Z",
            ),
            // Merged in the first of the four weeks.
            snapshot(
                "2",
                SnapshotTrigger::OnMerge,
                "2026-11-18T12:00:00Z",
                Some("2026-11-19T12:00:00Z"),
                "2026-11-19T12:00:00Z",
            ),
            // Still open.
            snapshot(
                "3",
                SnapshotTrigger::OnRefresh,
                "2026-11-25T12:00:00Z",
                None,
                "2026-12-14T12:00:00Z",
            ),
        ];
        let s = read(&snapshots, Some(TimeWindow::LastDays(30)), now);
        assert_eq!(s.step, SeriesStep::Week);
        assert_eq!(s.periods.len(), 4);
        let merged: Vec<usize> = s.periods.iter().map(|p| p.merged).collect();
        assert_eq!(merged, vec![1, 0, 0, 1]);
        // A merge in a week of seven days: one a week.
        assert!((s.periods[3].throughput_per_week - 1.0).abs() < 1e-9);
        assert_eq!(s.periods[3].cycle_time_median_hours, Some(48.0));
        assert_eq!(s.periods[1].cycle_time_median_hours, None);
        assert_eq!(s.periods[3].pipeline_failure_rate, Some(0.5));
        // Open at each week's end (24/11, 1/12, 8/12, 15/12): #2 merged before
        // the first; #3 from the 25th; #1 open from the 10th to the 12th only,
        // between two ends.
        let open: Vec<usize> = s.periods.iter().map(|p| p.open_at_end).collect();
        assert_eq!(open, vec![0, 1, 1, 1]);
    }

    #[test]
    fn a_year_reads_month_by_month_and_all_time_from_the_oldest_date() {
        let now = "2026-12-15T12:00:00Z";
        let snapshots = vec![snapshot(
            "1",
            SnapshotTrigger::OnMerge,
            "2026-06-01T12:00:00Z",
            Some("2026-06-03T12:00:00Z"),
            "2026-06-03T12:00:00Z",
        )];
        let year = read(&snapshots, Some(TimeWindow::LastDays(365)), now);
        assert_eq!(year.step, SeriesStep::Month);
        assert_eq!(year.periods.len(), 12);
        assert_eq!(year.periods.iter().map(|p| p.merged).sum::<usize>(), 1);
        // A month's merge per week of that month.
        let with = year.periods.iter().find(|p| p.merged == 1).unwrap();
        let days = (at(&with.end) - at(&with.start)).num_seconds() as f64 / 86_400.0;
        assert!((with.throughput_per_week - 7.0 / days).abs() < 1e-9);
        // All time: from June, month by month.
        let all = read(&snapshots, None, now);
        assert_eq!(all.step, SeriesStep::Month);
        assert_eq!(all.periods.len(), 7);
        assert!(at(&all.periods[0].start) <= at("2026-06-01T12:00:00Z"));
    }

    #[test]
    fn a_closed_then_reopened_mr_counts_as_open() {
        let now = "2026-12-15T12:00:00Z";
        let mut closed = snapshot(
            "1",
            SnapshotTrigger::OnClose,
            "2026-11-20T12:00:00Z",
            None,
            "2026-11-30T12:00:00Z",
        );
        closed.snapshot.updated_at = Some("2026-11-30T12:00:00Z".into());
        let reopened = snapshot(
            "1",
            SnapshotTrigger::OnRefresh,
            "2026-11-20T12:00:00Z",
            None,
            "2026-12-14T12:00:00Z",
        );
        let s = read(&[closed, reopened], Some(TimeWindow::LastDays(30)), now);
        assert_eq!(s.periods.last().map(|p| p.open_at_end), Some(1));
    }
}
