//! The window's figures period by period, oldest first, for the lines under
//! the Statistics page's figures: week by week over a window up to four
//! months, month by month (spans of about 30 days) beyond and for all time.
//!
//! Each figure reads as its card does: the throughput per week, the medians
//! in hours, the pipeline failure rate as a share. The merges are counted at
//! their merge, the closes at their close, the open MRs at the end of each
//! period, the promotions at their arrival. The first period takes the days
//! the others leave (a 30-day window: a week of 9 days, then three of 7), so
//! the periods cover the whole window, as its figures do.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::aggregator::{percentile, QueryFilter, TimeWindow};
use crate::db::StoredSnapshot;
use crate::metrics::PerMrMetrics;
use crate::promotion::BranchArrival;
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
    /// Their P90: the tail, drawn dashed beside the median.
    #[serde(default)]
    pub cycle_time_p90_hours: Option<f64>,
    pub cycle_time_sample_size: usize,
    /// Median time from up for review to the merge, in hours; `None` when
    /// none of its merges knows when it was put up for review.
    pub ready_to_merge_median_hours: Option<f64>,
    #[serde(default)]
    pub ready_to_merge_p90_hours: Option<f64>,
    pub ready_to_merge_sample_size: usize,
    /// Mean share of failed pipelines of its merges that ran some; `None`
    /// when none did.
    pub pipeline_failure_rate: Option<f64>,
    pub pipeline_sample_size: usize,
    /// MRs open at its end: opened before, not merged or closed yet.
    pub open_at_end: usize,
    /// MRs opened in it: with its merges and closes, the backlog's net flow.
    #[serde(default)]
    pub opened: usize,
    /// Median time in draft (opening → up for review) of its merges that
    /// know it; with the ready → merge median, where their time went.
    #[serde(default)]
    pub draft_median_hours: Option<f64>,
    /// MRs closed in it without being merged (and not reopened since).
    #[serde(default)]
    pub closed: usize,
    /// Mean lines changed (added + removed) of the MRs merged or closed in
    /// it; `None` when none was.
    #[serde(default)]
    pub avg_diff_size: Option<f64>,
    /// Share of its merges over [`crate::quality::LARGE_DIFF_LINES`] changed
    /// lines; `None` without a merge.
    #[serde(default)]
    pub large_share: Option<f64>,
}

impl StatPeriod {
    /// Share of the MRs finished in it that were closed without a merge;
    /// `None` when none finished.
    pub fn abandon_rate(&self) -> Option<f64> {
        let finished = self.merged + self.closed;
        (finished > 0).then_some(self.closed as f64 / finished as f64)
    }

    /// MRs opened minus MRs merged or closed in it: what it added to the
    /// backlog (negative: what it took off).
    pub fn net_flow(&self) -> i64 {
        self.opened as i64 - self.merged as i64 - self.closed as i64
    }

    /// The share of its merges' median life spent up for review (the wait
    /// and the review), against the time in draft; `None` without both.
    pub fn review_share(&self) -> Option<f64> {
        review_share(self.draft_median_hours, self.ready_to_merge_median_hours)
    }
}

/// The share of `ready` (median up for review → merge) in `draft` + `ready`
/// (the median time in draft): where an MR's life goes. `None` without both,
/// or when both are 0.
pub fn review_share(draft: Option<f64>, ready: Option<f64>) -> Option<f64> {
    let (draft, ready) = (draft?, ready?);
    let total = draft + ready;
    (total > 0.0).then_some(ready / total)
}

/// The promotions to one branch period by period, by their arrival.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BranchSeries {
    pub branch: String,
    /// Median time from the merge to the arrival, in hours, of each period's
    /// arrivals; `None` for a period without any.
    pub median_hours: Vec<Option<f64>>,
    /// Arrivals with a known merge date, each period.
    pub arrivals: Vec<usize>,
}

/// The window's periods, oldest first, and how long each is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatSeries {
    pub step: SeriesStep,
    pub periods: Vec<StatPeriod>,
    /// The promotions to each other tracked branch, by branch name.
    #[serde(default)]
    pub promotions: Vec<BranchSeries>,
}

impl StatSeries {
    /// Adds the promotions of `arrivals` (the window's), period by period:
    /// an arrival before its merge (copied from an open MR) counts as 0, one
    /// without merge date is skipped, as in [`crate::promotion::lead_times`].
    pub fn with_promotions(mut self, arrivals: &[BranchArrival]) -> Self {
        let bounds: Vec<(DateTime<Utc>, DateTime<Utc>)> = self
            .periods
            .iter()
            .filter_map(|p| Some((p.start.parse().ok()?, p.end.parse().ok()?)))
            .collect();
        if bounds.len() != self.periods.len() {
            return self;
        }
        let mut by_branch: std::collections::BTreeMap<&str, Vec<Vec<f64>>> = Default::default();
        for arrival in arrivals {
            let Some(merged) = parse(arrival.merged_at.as_deref()) else {
                continue;
            };
            let Some(i) = bounds.iter().position(|(start, stop)| {
                arrival.arrived_at >= *start && arrival.arrived_at < *stop
            }) else {
                continue;
            };
            let hours = (arrival.arrived_at - merged).num_seconds() as f64 / 3600.0;
            by_branch
                .entry(&arrival.branch)
                .or_insert_with(|| vec![Vec::new(); bounds.len()])[i]
                .push(hours.max(0.0));
        }
        self.promotions = by_branch
            .into_iter()
            .map(|(branch, periods)| {
                let mut medians = Vec::with_capacity(periods.len());
                let mut counts = Vec::with_capacity(periods.len());
                for mut hours in periods {
                    hours.sort_by(f64::total_cmp);
                    medians.push(percentile(&hours, 50.0));
                    counts.push(hours.len());
                }
                BranchSeries {
                    branch: branch.to_string(),
                    median_hours: medians,
                    arrivals: counts,
                }
            })
            .collect();
        self
    }
}

/// An MR's life: when it was opened, and when it was merged or closed
/// (`None`: open still).
type Life = (Option<DateTime<Utc>>, Option<DateTime<Utc>>);

fn parse(at: Option<&str>) -> Option<DateTime<Utc>> {
    at?.parse().ok()
}

/// The bounds of `filter`'s periods at `now`, oldest first (one more than
/// periods), and their step. A window up to four months goes week by week,
/// the last week ending now and the first taking the days left over; a
/// longer one month by month, in equal spans. All time starts at the oldest
/// date in `snapshots`, at most [`MAX_MONTHS`] back.
fn periods(
    filter: &QueryFilter,
    snapshots: &[StoredSnapshot],
    now: DateTime<Utc>,
) -> Option<(Vec<DateTime<Utc>>, SeriesStep)> {
    let back = |end: DateTime<Utc>, length: Duration, count: usize| -> Vec<DateTime<Utc>> {
        (0..=count)
            .map(|i| end - length * (count - i) as i32)
            .collect()
    };
    let (end, days) = match &filter.window {
        Some(TimeWindow::LastDays(days)) => (now, i64::from(*days)),
        Some(TimeWindow::Range { from, to }) => {
            let from: DateTime<Utc> = from.parse().ok()?;
            let to: DateTime<Utc> = to.parse().ok()?;
            (to, (to - from).num_days())
        }
        None => {
            let oldest = crate::aggregator::oldest_date(snapshots)?;
            let months = (((now - oldest).num_days() as f64) / MONTH_DAYS).ceil() as usize;
            let months = months.clamp(1, MAX_MONTHS);
            let length = Duration::seconds((MONTH_DAYS * 86_400.0) as i64);
            return Some((back(now, length, months), SeriesStep::Month));
        }
    };
    if days <= 0 {
        return None;
    }
    if days <= WEEKLY_UP_TO_DAYS {
        let weeks = (days / 7).max(1) as usize;
        let mut bounds = back(end, Duration::days(7), weeks);
        // The first week starts at the window's start: it takes the days over.
        bounds[0] = end - Duration::days(days);
        Some((bounds, SeriesStep::Week))
    } else {
        let months = ((days as f64 / MONTH_DAYS).round() as usize).max(1);
        let length = Duration::seconds(days * 86_400 / months as i64);
        let mut bounds = back(end, length, months);
        bounds[0] = end - Duration::days(days);
        Some((bounds, SeriesStep::Month))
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
    let (bounds, step) = periods(filter, snapshots, now)?;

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
    // Each MR's latest snapshot, by index: a close counts if it is the last.
    let mut latest: HashMap<(&str, &str), usize> = HashMap::new();
    for (i, s) in snapshots.iter().enumerate() {
        latest.insert(
            (s.snapshot.project_id.as_str(), s.snapshot.mr_id.as_str()),
            i,
        );
    }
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

    // The closes (not reopened since), at their close, with their metrics.
    let closes: Vec<(DateTime<Utc>, &PerMrMetrics)> = latest
        .values()
        .filter(|&&i| snapshots[i].snapshot.trigger == SnapshotTrigger::OnClose)
        .filter_map(|&i| {
            let s = &snapshots[i];
            let at = parse(s.snapshot.updated_at.as_deref())
                .or_else(|| parse(Some(s.recorded_at.as_str())))?;
            Some((at, &metrics[i]))
        })
        .collect();

    let periods = bounds
        .windows(2)
        .map(|w| {
            let (start, stop) = (w[0], w[1]);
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
            let drafts = sorted(within.iter().filter_map(|m| m.draft_hours).collect());
            let failures: Vec<f64> = within
                .iter()
                .filter_map(|m| m.pipeline_failure_rate)
                .collect();
            let closed: Vec<&PerMrMetrics> = closes
                .iter()
                .filter(|(at, _)| *at >= start && *at < stop)
                .map(|(_, m)| *m)
                .collect();
            let finished = within.len() + closed.len();
            let days = (stop - start).num_seconds() as f64 / 86_400.0;
            StatPeriod {
                start: start.to_rfc3339(),
                end: stop.to_rfc3339(),
                merged: within.len(),
                throughput_per_week: within.len() as f64 / days * 7.0,
                cycle_time_median_hours: percentile(&cycles, 50.0),
                cycle_time_p90_hours: percentile(&cycles, 90.0),
                cycle_time_sample_size: cycles.len(),
                ready_to_merge_median_hours: percentile(&readies, 50.0),
                ready_to_merge_p90_hours: percentile(&readies, 90.0),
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
                opened: lives
                    .values()
                    .filter(|(opened, _)| opened.is_some_and(|o| o >= start && o < stop))
                    .count(),
                draft_median_hours: percentile(&drafts, 50.0),
                closed: closed.len(),
                large_share: (!within.is_empty()).then(|| {
                    within
                        .iter()
                        .filter(|m| m.diff_size > crate::quality::LARGE_DIFF_LINES)
                        .count() as f64
                        / within.len() as f64
                }),
                avg_diff_size: (finished > 0).then(|| {
                    within
                        .iter()
                        .chain(&closed)
                        .map(|m| f64::from(m.diff_size))
                        .sum::<f64>()
                        / finished as f64
                }),
            }
        })
        .collect();
    Some(StatSeries {
        step,
        periods,
        promotions: Vec::new(),
    })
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

    #[test]
    fn the_first_week_takes_the_days_over_so_the_periods_cover_the_window() {
        let now = "2026-12-15T12:00:00Z";
        // Merged 29 days ago: in the window's figures, so in its line too.
        let snapshots = vec![snapshot(
            "1",
            SnapshotTrigger::OnMerge,
            "2026-11-15T12:00:00Z",
            Some("2026-11-16T12:00:00Z"),
            "2026-11-16T12:00:00Z",
        )];
        let s = read(&snapshots, Some(TimeWindow::LastDays(30)), now);
        assert_eq!(s.periods[0].start, at("2026-11-15T12:00:00Z").to_rfc3339());
        assert_eq!(s.periods[0].end, at("2026-11-24T12:00:00Z").to_rfc3339());
        assert_eq!(s.periods[0].merged, 1);
        // Per week of its 9 days.
        assert!((s.periods[0].throughput_per_week - 7.0 / 9.0).abs() < 1e-9);
        // A year, month by month, starts a year back too.
        let year = read(&snapshots, Some(TimeWindow::LastDays(365)), now);
        assert_eq!(
            year.periods[0].start,
            at("2025-12-15T12:00:00Z").to_rfc3339()
        );
    }

    #[test]
    fn a_period_counts_its_closes_and_the_size_of_what_it_finished() {
        let now = "2026-12-15T12:00:00Z";
        let merged = snapshot(
            "1",
            SnapshotTrigger::OnMerge,
            "2026-12-10T12:00:00Z",
            Some("2026-12-12T12:00:00Z"),
            "2026-12-12T12:00:00Z",
        );
        let mut closed = snapshot(
            "2",
            SnapshotTrigger::OnClose,
            "2026-12-09T12:00:00Z",
            None,
            "2026-12-13T12:00:00Z",
        );
        closed.snapshot.updated_at = Some("2026-12-13T12:00:00Z".into());
        closed.snapshot.additions = 30;
        let s = read(&[merged, closed], Some(TimeWindow::LastDays(30)), now);
        let last = s.periods.last().unwrap();
        assert_eq!((last.merged, last.closed), (1, 1));
        assert_eq!(last.abandon_rate(), Some(0.5));
        // (1 + 30) lines over the two.
        assert_eq!(last.avg_diff_size, Some(15.5));
        assert_eq!(s.periods[0].abandon_rate(), None);
        assert_eq!(s.periods[0].avg_diff_size, None);
    }

    #[test]
    fn promotions_count_at_their_arrival_per_branch() {
        use crate::promotion::ArrivalKind;
        let now = "2026-12-15T12:00:00Z";
        let s = read(
            &[snapshot(
                "1",
                SnapshotTrigger::OnRefresh,
                "2026-11-20T12:00:00Z",
                None,
                "2026-12-14T12:00:00Z",
            )],
            Some(TimeWindow::LastDays(30)),
            now,
        );
        let arrival = |branch: &str, merged: Option<&str>, arrived: &str| BranchArrival {
            project_id: "1".into(),
            mr_id: "1".into(),
            branch: branch.into(),
            arrived_at: at(arrived),
            how: ArrivalKind::Merge,
            merged_at: merged.map(Into::into),
        };
        let s = s.with_promotions(&[
            arrival("prod", Some("2026-12-12T12:00:00Z"), "2026-12-13T12:00:00Z"),
            arrival("prod", Some("2026-12-12T12:00:00Z"), "2026-12-14T12:00:00Z"),
            arrival("prod", Some("2026-12-12T12:00:00Z"), "2026-12-15T11:00:00Z"),
            // At the window's end, which is not in it.
            arrival("prod", Some("2026-12-12T12:00:00Z"), "2026-12-15T12:00:00Z"),
            // Copied before its merge: 0.
            arrival(
                "preprod",
                Some("2026-11-20T12:00:00Z"),
                "2026-11-19T12:00:00Z",
            ),
            // No merge date: skipped.
            arrival("preprod", None, "2026-12-01T12:00:00Z"),
        ]);
        let branches: Vec<&str> = s.promotions.iter().map(|b| b.branch.as_str()).collect();
        assert_eq!(branches, vec!["preprod", "prod"]);
        // 24, 48 and 71 h: a median of 48 h.
        assert_eq!(s.promotions[1].median_hours[3], Some(48.0));
        assert_eq!(s.promotions[1].arrivals, vec![0, 0, 0, 3]);
        assert_eq!(s.promotions[0].median_hours[0], Some(0.0));
        assert_eq!(s.promotions[0].arrivals, vec![1, 0, 0, 0]);
    }

    #[test]
    fn each_period_says_what_it_added_to_the_backlog_and_where_the_time_went() {
        let now = "2026-12-15T12:00:00Z";
        let mut merged = snapshot(
            "1",
            SnapshotTrigger::OnMerge,
            "2026-12-09T12:00:00Z",
            Some("2026-12-12T12:00:00Z"),
            "2026-12-12T12:00:00Z",
        );
        // A day in draft, two up for review.
        merged.snapshot.ready_at = Some("2026-12-10T12:00:00Z".into());
        let open = snapshot(
            "2",
            SnapshotTrigger::OnRefresh,
            "2026-12-11T12:00:00Z",
            None,
            "2026-12-14T12:00:00Z",
        );
        let opened = snapshot(
            "3",
            SnapshotTrigger::OnRefresh,
            "2026-12-14T08:00:00Z",
            None,
            "2026-12-14T12:00:00Z",
        );
        let series = read(&[merged, open, opened], Some(TimeWindow::LastDays(30)), now);
        let last = series.periods.last().expect("a last week");
        // Three opened, one merged: two more in the backlog.
        assert_eq!((last.opened, last.merged, last.net_flow()), (3, 1, 2));
        assert_eq!(last.draft_median_hours, Some(24.0));
        assert_eq!(last.review_share(), Some(48.0 / 72.0));
        // The weeks before opened nothing.
        assert_eq!(series.periods[0].net_flow(), 0);
        assert_eq!(review_share(Some(0.0), Some(0.0)), None);
    }
}
