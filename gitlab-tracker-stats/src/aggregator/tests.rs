use super::*;
use crate::snapshot::MrStatsSnapshot;

fn stored(
    id: i64,
    mr_id: &str,
    trigger: SnapshotTrigger,
    state: &str,
    lines: u32,
) -> StoredSnapshot {
    StoredSnapshot {
        id,
        recorded_at: format!("2024-01-{:02}T00:00:00Z", id),
        snapshot: MrStatsSnapshot {
            mr_id: mr_id.into(),
            project_id: "p".into(),
            title: "t".into(),
            trigger,
            author: "a".into(),
            assignee: None,
            reviewers: if mr_id == "1" {
                vec!["r".into()]
            } else {
                vec![]
            },
            merged_by: None,
            milestone: None,
            labels: vec![],
            target_branch: "main".into(),
            state: state.into(),
            created_at: Some("2024-01-01T00:00:00Z".into()),
            merged_at: (trigger == SnapshotTrigger::OnMerge).then(|| "2024-01-01T10:00:00Z".into()),
            updated_at: None,
            ready_at: None,
            files_changed: 1,
            additions: lines,
            deletions: 0,
            commits_count: 1,
            diff_difficulty: None,
            user_notes_count: 2,
            pipeline_count: 0,
            pipeline_failure_count: 0,
        },
    }
}

#[test]
fn same_iid_in_two_projects_counts_twice() {
    use SnapshotTrigger::*;
    let mut other = stored(2, "1", OnMerge, "merged", 10);
    other.snapshot.project_id = "q".into();
    other.snapshot.merged_at = Some(chrono::Utc::now().to_rfc3339());
    let mut here = stored(1, "1", OnMerge, "merged", 10);
    here.snapshot.merged_at = other.snapshot.merged_at.clone();
    let snapshots = vec![here, other];
    let metrics: Vec<_> = snapshots.iter().map(PerMrMetrics::from_snapshot).collect();
    let stats = compute_stats(&snapshots, &metrics, &QueryFilter::default());
    assert_eq!(
        stats.merged_count, 2,
        "MR !1 of project p and MR !1 of project q"
    );
    assert_eq!(stats.merged_last_7_days, 2);
}

#[test]
fn all_time_throughput_runs_from_the_oldest_date_recorded() {
    // Opened 1 January 2024, merged; 14 days later, two merges: one a week.
    let snapshots = vec![
        stored(1, "1", SnapshotTrigger::OnMerge, "merged", 10),
        stored(2, "2", SnapshotTrigger::OnMerge, "merged", 10),
    ];
    let now: DateTime<Utc> = "2024-01-15T00:00:00Z".parse().unwrap();
    let all = QueryFilter::default();
    let per_week = compute_throughput_per_week(&all, 2, &snapshots, now);
    assert_eq!(per_week, Some(1.0));
    // Nothing recorded: no span, no throughput.
    assert_eq!(compute_throughput_per_week(&all, 0, &[], now), None);
}

#[test]
fn calendar_periods_follow_the_time_zone_of_now() {
    let merged_at = |id: i64, at: &str| {
        let mut snap = stored(id, &id.to_string(), SnapshotTrigger::OnMerge, "merged", 10);
        snap.snapshot.merged_at = Some(at.into());
        snap
    };
    // Thursday 1 October 2026, 00:30 in UTC+2 — still 30 September in UTC.
    let snapshots = [
        merged_at(1, "2026-09-30T22:10:00Z"), // 00:10 local: today
        merged_at(2, "2026-09-30T21:50:00Z"), // 23:50 local: yesterday, last month
        merged_at(3, "2026-09-27T23:00:00Z"), // Monday 01:00 local: this week
    ];
    let utc_now: DateTime<Utc> = "2026-09-30T22:30:00Z".parse().unwrap();

    let paris = chrono::FixedOffset::east_opt(2 * 3600).unwrap();
    let local = compute_merged_period_counts(snapshots.iter(), utc_now.with_timezone(&paris));
    assert_eq!((local.today, local.this_week, local.this_month), (1, 3, 1));
    assert_eq!(local.last_7_days, 3);

    let utc = compute_merged_period_counts(snapshots.iter(), utc_now);
    assert_eq!((utc.today, utc.this_week, utc.this_month), (2, 2, 3));
}

#[test]
fn the_last_days_are_whole_days_today_included() {
    let merged_at = |id: i64, at: &str| {
        let mut snap = stored(id, &id.to_string(), SnapshotTrigger::OnMerge, "merged", 10);
        snap.snapshot.merged_at = Some(at.into());
        snap
    };
    // Monday 23 November 2026, 09:00 UTC: the last 7 days are 17 to 23.
    let snapshots = [
        merged_at(1, "2026-11-17T00:05:00Z"), // first of the 7 days, early
        merged_at(2, "2026-11-16T23:55:00Z"), // the day before: out
        merged_at(3, "2026-10-25T00:05:00Z"), // first of the 30 days
        merged_at(4, "2026-10-24T23:55:00Z"), // out of the 30
    ];
    let now: DateTime<Utc> = "2026-11-23T09:00:00Z".parse().unwrap();
    let counts = compute_merged_period_counts(snapshots.iter(), now);
    assert_eq!((counts.last_7_days, counts.last_30_days), (1, 3));
}

#[test]
fn a_reopened_mr_is_no_longer_counted_as_closed() {
    use SnapshotTrigger::*;
    // MR 1: closed, reopened, merged. MR 2: closed, reopened, still open.
    // MR 3: closed for good (seen closed twice).
    let snapshots = vec![
        stored(1, "1", OnClose, "closed", 10),
        stored(2, "2", OnClose, "closed", 10),
        stored(3, "3", OnClose, "closed", 10),
        stored(4, "1", OnRefresh, "opened", 10),
        stored(5, "2", OnRefresh, "opened", 10),
        stored(6, "1", OnMerge, "merged", 10),
        stored(7, "3", OnClose, "closed", 10),
    ];
    let metrics: Vec<_> = snapshots.iter().map(PerMrMetrics::from_snapshot).collect();
    let stats = compute_stats(&snapshots, &metrics, &QueryFilter::default());

    assert_eq!((stats.merged_count, stats.closed_count), (1, 1));
    assert_eq!(stats.abandon_rate, Some(0.5));
    assert_eq!(stats.open_mr_ages_days.len(), 1);
}

#[test]
fn one_point_per_mr_keyed_by_project() {
    use SnapshotTrigger::*;
    // MR 1 refreshed on 3 days, MR 2 once, and another project's MR "1".
    let mut other = stored(5, "1", OnRefresh, "opened", 9);
    other.snapshot.project_id = "q".into();
    let snapshots = vec![
        stored(1, "1", OnRefresh, "opened", 10),
        stored(2, "1", OnRefresh, "opened", 20),
        stored(3, "2", OnRefresh, "opened", 5),
        stored(4, "1", OnRefresh, "opened", 30),
        other,
    ];
    // 3 MRs, not 5 snapshots; MR 1 is represented by its latest snapshot only.
    assert_eq!(latest_per_mr(&snapshots), [2, 3, 4]);
}

#[test]
fn latest_snapshot_per_mr_and_deduplicated_terminal_events() {
    use SnapshotTrigger::*;
    // MR 1: refreshed then merged twice (backfill duplicate). MR 2: refreshed, then closed.
    // MR 3: still open. Latest diff sizes: 1 → 300, 2 → 50, 3 → 2500.
    let snapshots = vec![
        stored(1, "1", OnRefresh, "opened", 100),
        stored(2, "2", OnRefresh, "opened", 50),
        stored(3, "1", OnMerge, "merged", 300),
        stored(4, "1", OnMerge, "merged", 300),
        stored(5, "3", OnRefresh, "opened", 2500),
        stored(6, "2", OnClose, "closed", 50),
    ];
    let metrics: Vec<PerMrMetrics> = snapshots.iter().map(PerMrMetrics::from_snapshot).collect();
    let stats = compute_stats(&snapshots, &metrics, &QueryFilter::default());

    assert_eq!(stats.total_mrs, 3);
    assert_eq!(stats.merged_count, 1);
    assert_eq!(stats.closed_count, 1);
    assert_eq!(stats.abandon_rate, Some(0.5));
    assert_eq!(stats.cycle_time_sample_size, 1);
    assert_eq!(stats.cycle_time_median_hours, Some(10.0));
    assert!((stats.avg_diff_size - (300.0 + 50.0 + 2500.0) / 3.0).abs() < 1e-9);
    assert!((stats.reviewer_coverage - 1.0 / 3.0).abs() < 1e-9);
    assert_eq!(stats.open_mr_ages_days.len(), 1);
    let totals: Vec<usize> = stats.size_buckets.iter().map(|b| b.total_mrs).collect();
    assert_eq!(totals, [1, 1, 0, 1]); // Small(50), Medium(300), Large, Huge(2500)
}

#[test]
fn working_days_leave_the_weekend_out_of_the_medians() {
    // Opened Friday 4 December 2026 at 17:00, merged Monday at 09:00.
    let mut merged = stored(1, "1", SnapshotTrigger::OnMerge, "merged", 10);
    merged.snapshot.created_at = Some("2026-12-04T17:00:00Z".into());
    merged.snapshot.ready_at = Some("2026-12-04T17:00:00Z".into());
    merged.snapshot.merged_at = Some("2026-12-07T09:00:00Z".into());
    let snapshots = vec![merged];
    let calendar = QueryFilter {
        calendar: Some(WorkCalendar::default()),
        ..QueryFilter::default()
    };
    let metrics: Vec<_> = snapshots
        .iter()
        .map(|s| PerMrMetrics::with_calendar(s, calendar.calendar.as_ref()))
        .collect();
    let stats = compute_stats(&snapshots, &metrics, &calendar);
    assert_eq!(stats.cycle_time_median_hours, Some(16.0));
    assert_eq!(stats.ready_to_merge_median_hours, Some(16.0));
    // Calendar time: the whole 64 hours.
    let metrics: Vec<_> = snapshots.iter().map(PerMrMetrics::from_snapshot).collect();
    let stats = compute_stats(&snapshots, &metrics, &QueryFilter::default());
    assert_eq!(stats.cycle_time_median_hours, Some(64.0));
}

#[test]
fn the_medians_carry_their_interval() {
    use SnapshotTrigger::*;
    let snapshots: Vec<_> = (1..=12)
        .map(|i| {
            let mut s = stored(i, &i.to_string(), OnMerge, "merged", 10);
            s.snapshot.merged_at = Some(format!("2024-01-{:02}T10:00:00Z", i + 1));
            s
        })
        .collect();
    let metrics: Vec<_> = snapshots.iter().map(PerMrMetrics::from_snapshot).collect();
    let stats = compute_stats(&snapshots, &metrics, &QueryFilter::default());
    let [low, high] = stats.cycle_time_ci_hours.expect("an interval");
    let median = stats.cycle_time_median_hours.expect("a median");
    assert!(low <= median && median <= high, "{low} {median} {high}");
    // No ready time known: no interval.
    assert_eq!(stats.ready_to_merge_ci_hours, None);
}
