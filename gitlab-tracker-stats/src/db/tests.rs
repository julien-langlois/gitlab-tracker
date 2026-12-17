use super::*;
use crate::snapshot::SnapshotTrigger;

fn snap(mr_id: &str, created_at: Option<&str>) -> MrStatsSnapshot {
    MrStatsSnapshot {
        mr_id: mr_id.into(),
        project_id: "p".into(),
        title: "t".into(),
        trigger: SnapshotTrigger::OnMerge,
        author: "a".into(),
        assignee: None,
        reviewers: vec!["r1".into(), "r2".into()],
        merged_by: None,
        milestone: None,
        labels: vec!["bug".into()],
        target_branch: "main".into(),
        state: "merged".into(),
        created_at: created_at.map(Into::into),
        merged_at: Some("2024-01-02T00:00:00Z".into()),
        updated_at: None,
        ready_at: None,
        files_changed: 1,
        additions: 2,
        deletions: 3,
        commits_count: 1,
        diff_difficulty: None,
        user_notes_count: 0,
        pipeline_count: 0,
        pipeline_failure_count: 0,
    }
}

#[tokio::test]
async fn migrations_are_versioned_and_idempotent() {
    let dir = std::env::temp_dir().join(format!("gt-migrate-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("stats.db");
    let path = path.to_str().unwrap();
    let version = |db: &SqliteStatsDb| {
        let pool = db.pool.clone();
        async move {
            sqlx::query_scalar::<_, i64>("PRAGMA user_version")
                .fetch_one(&pool)
                .await
                .unwrap()
        }
    };
    let db = SqliteStatsDb::open(path).await.unwrap();
    assert_eq!(version(&db).await, MIGRATIONS.len() as i64);
    db.upsert_snapshot(&snap("1", None)).await.unwrap();
    drop(db);
    // Reopening applies nothing and keeps the data.
    let db = SqliteStatsDb::open(path).await.unwrap();
    assert_eq!(version(&db).await, MIGRATIONS.len() as i64);
    assert_eq!(db.query(&SnapshotQuery::default()).await.unwrap().len(), 1);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn a_database_from_a_newer_version_is_left_untouched() {
    let dir = std::env::temp_dir().join(format!("gt-newer-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("stats.db");
    let path = path.to_str().unwrap();
    let db = SqliteStatsDb::open(path).await.unwrap();
    let newer = MIGRATIONS.len() as i64 + 1;
    sqlx::query(AssertSqlSafe(format!("PRAGMA user_version = {newer}")))
        .execute(&db.pool)
        .await
        .unwrap();
    drop(db);
    let err = SqliteStatsDb::open(path).await.err().expect("refused");
    assert!(matches!(err, StatsError::NewerSchema { found, .. } if found == newer));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn repair_fixes_legacy_rows_and_throughput() {
    use crate::aggregator::{QueryFilter, TimeWindow};
    // A file database, as in the app (`VACUUM INTO` backs up the real file).
    let dir = std::env::temp_dir().join(format!("gt-repair-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let db = SqliteStatsDb::open(dir.join("stats.db").to_str().unwrap())
        .await
        .unwrap();
    let fmt = |days_ago: i64| {
        crate::snapshot::format_timestamp(chrono::Utc::now() - chrono::Duration::days(days_ago))
    };
    // Legacy bug: a MR merged 60 days ago re-recorded "today" on two refresh days.
    let merged_at = fmt(60); // computed once: `fmt` moves with the clock
    let mut merged = snap("1", None);
    merged.merged_at = Some(merged_at.clone());
    db.upsert_snapshot_at(&merged, &fmt(1)).await.unwrap();
    db.upsert_snapshot_at(&merged, &fmt(0)).await.unwrap();
    // Legacy format: an open-MR refresh stored with `to_rfc3339()`'s offset.
    let mut open = snap("2", None);
    open.trigger = SnapshotTrigger::OnRefresh;
    open.merged_at = None;
    db.upsert_snapshot_at(&open, &fmt(2)).await.unwrap();
    sqlx::query("UPDATE mr_snapshots SET recorded_at = replace(recorded_at, 'Z', '.5+00:00') WHERE mr_id = '2'")
        .execute(&db.pool)
        .await
        .unwrap();

    let last_30_days = QueryFilter {
        window: Some(TimeWindow::LastDays(30)),
        project_id: Some("p".into()),
        ..Default::default()
    };
    let merged_last_30 = || async {
        crate::aggregator::aggregate(&db, &last_30_days)
            .await
            .unwrap()
            .merged_count
    };
    assert_eq!(
        merged_last_30().await,
        1,
        "legacy rows count an old merge as recent"
    );

    let backup = dir.join("stats.db.bak");
    let backup = backup.to_str().unwrap();
    let summary = db.repair_snapshots("p", Some(backup)).await.unwrap();
    assert_eq!(
        (summary.deleted, summary.redated, summary.normalized),
        (1, 1, 1)
    );
    assert!(
        std::path::Path::new(backup).exists(),
        "backup written before repairing"
    );
    std::fs::remove_file(backup).unwrap();

    let rows = db.query(&SnapshotQuery::default()).await.unwrap();
    let merge_rows: Vec<_> = rows.iter().filter(|r| r.snapshot.mr_id == "1").collect();
    assert_eq!(merge_rows.len(), 1);
    assert_eq!(merge_rows[0].recorded_at, merged_at);
    assert!(rows
        .iter()
        .all(|r| r.recorded_at.ends_with('Z') && r.recorded_at.len() == 20));
    assert_eq!(
        merged_last_30().await,
        0,
        "the old merge left the 30-day window"
    );

    // Idempotent: a clean database is only read, no new backup.
    let again = db.repair_snapshots("p", Some(backup)).await.unwrap();
    assert_eq!(again, RepairSummary::default());
    assert!(!std::path::Path::new(backup).exists());

    // And the fixed recorder cannot re-create the bug: re-recording is a no-op.
    assert!(!db.upsert_snapshot(&merged).await.unwrap());
    assert_eq!(merged_last_30().await, 0);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn branch_arrivals_keep_the_first_one_and_fill_the_merge_date() {
    use crate::promotion::{ArrivalKind, BranchArrival};
    let db = SqliteStatsDb::open(":memory:").await.unwrap();
    let arrival = |at: &str, how, merged: Option<&str>| BranchArrival {
        project_id: "p".into(),
        mr_id: "1".into(),
        branch: "preprod".into(),
        arrived_at: at.parse().unwrap(),
        how,
        merged_at: merged.map(str::to_string),
    };
    // Copied before the merge, seen again later (merged by then, by SHA).
    let copy = arrival("2026-09-01T10:00:00Z", ArrivalKind::Copy, None);
    assert!(db.record_branch_arrival(&copy).await.unwrap());
    assert!(
        !db.record_branch_arrival(&copy).await.unwrap(),
        "unchanged: no write"
    );
    let merged = arrival(
        "2026-09-05T10:00:00Z",
        ArrivalKind::Merge,
        Some("2026-09-02T08:00:00.000+02:00"),
    );
    assert!(
        db.record_branch_arrival(&merged).await.unwrap(),
        "merge date filled"
    );
    assert!(!db.record_branch_arrival(&merged).await.unwrap());

    let rows = db.query_branch_arrivals("p", None, None).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].how, ArrivalKind::Copy);
    assert_eq!(rows[0].arrived_at.to_rfc3339(), "2026-09-01T10:00:00+00:00");
    assert_eq!(rows[0].merged_at.as_deref(), Some("2026-09-02T06:00:00Z"));
    let window = db
        .query_branch_arrivals("p", Some("2026-09-02T00:00:00Z"), None)
        .await
        .unwrap();
    assert!(window.is_empty());
    assert!(db
        .query_branch_arrivals("other", None, None)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn backfill_roundtrip_and_created_at_patch() {
    let db = SqliteStatsDb::open(":memory:").await.unwrap();
    let at = "2024-01-02T00:00:00Z".to_string();

    // First run: created_at unknown. Second run: same row (ignored) but created_at patched.
    // `snap` is an OnMerge merged at `at`: the backfill records it at that date.
    db.backfill_snapshots(&[snap("1", None), snap("2", None)])
        .await
        .unwrap();
    db.backfill_snapshots(&[snap("1", Some("2024-01-01T00:00:00Z"))])
        .await
        .unwrap();
    assert!(db
        .query(&SnapshotQuery::default())
        .await
        .unwrap()
        .iter()
        .all(|r| r.recorded_at == at));

    let rows = db.query(&SnapshotQuery::default()).await.unwrap();
    assert_eq!(rows.len(), 2);
    let one = rows.iter().find(|r| r.snapshot.mr_id == "1").unwrap();
    assert_eq!(one.snapshot.labels, vec!["bug".to_string()]);
    assert_eq!(one.snapshot.reviewers.len(), 2);
    assert_eq!(
        one.snapshot.created_at.as_deref(),
        Some("2024-01-01T00:00:00Z")
    );

    let by_reviewer = db
        .query(&SnapshotQuery {
            reviewer: Some("r2".into()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(by_reviewer.len(), 2);
}

#[tokio::test]
async fn ready_at_is_stored_then_filled_on_older_rows_only() {
    let db = SqliteStatsDb::open(":memory:").await.unwrap();
    // Recorded before the move to ready was known, then backfilled.
    db.backfill_snapshots(&[snap("1", None)]).await.unwrap();
    let ready = |at: &str| MrStatsSnapshot {
        ready_at: Some(at.into()),
        ..snap("1", None)
    };
    db.backfill_snapshots(&[ready("2023-12-31T09:00:00Z")])
        .await
        .unwrap();
    // A later read never overwrites a known value.
    db.backfill_snapshots(&[ready("2023-12-31T18:00:00Z")])
        .await
        .unwrap();
    let rows = db.query(&SnapshotQuery::default()).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0].snapshot.ready_at.as_deref(),
        Some("2023-12-31T09:00:00Z")
    );
    let metrics = crate::metrics::PerMrMetrics::from_snapshot(&rows[0]);
    // Merged on 2024-01-02 at midnight: 39 hours after it was ready.
    assert_eq!(metrics.ready_to_merge_hours, Some(39.0));
}

#[tokio::test]
async fn writes_wait_for_another_process_and_leave_connections_to_reads() {
    let dir = std::env::temp_dir().join(format!("gt-busy-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("stats.db");
    let path = path.to_str().unwrap().to_string();
    let db = std::sync::Arc::new(SqliteStatsDb::open(&path).await.unwrap());

    // Another process (a second window, the terminal app) holds the write lock
    // longer than sqlx's default busy timeout (5 s).
    let mut other = SqliteConnection::connect(&path).await.unwrap();
    sqlx::query("BEGIN IMMEDIATE")
        .execute(&mut other)
        .await
        .unwrap();
    let held = std::time::Duration::from_secs(6);
    let release = tokio::spawn(async move {
        tokio::time::sleep(held).await;
        sqlx::query("COMMIT").execute(&mut other).await.unwrap();
    });

    // A refresh records one snapshot per MR at once.
    let started = std::time::Instant::now();
    let writes: Vec<_> = (0..50)
        .map(|i| {
            let db = db.clone();
            tokio::spawn(async move { db.upsert_snapshot(&snap(&i.to_string(), None)).await })
        })
        .collect();
    // Waiting writers hold no connection: a read still gets one meanwhile.
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    db.query(&SnapshotQuery::default()).await.unwrap();
    assert!(started.elapsed() < held, "the read waited for the writers");

    for write in writes {
        assert!(write.await.unwrap().unwrap(), "every snapshot is written");
    }
    release.await.unwrap();
    std::fs::remove_dir_all(&dir).ok();
}
