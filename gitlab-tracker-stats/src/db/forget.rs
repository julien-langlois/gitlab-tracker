//! Forgetting a project: its rows go, and the file is compacted so they do not
//! linger in free pages.

use super::{SqliteStatsDb, StatsError};

impl SqliteStatsDb {
    /// Deletes everything recorded for `project_id` (snapshots with their labels
    /// and reviewers, branch arrivals, deployments), then compacts the file.
    /// The number of rows deleted.
    pub async fn forget_project(&self, project_id: &str) -> Result<u64, StatsError> {
        let (_turn, mut tx) = self.begin_write().await?;
        let mut deleted = 0;
        for table in ["mr_snapshots", "mr_branch_arrivals", "deployments"] {
            deleted += sqlx::query(sqlx::AssertSqlSafe(format!(
                "DELETE FROM {table} WHERE project_id = ?"
            )))
            .bind(project_id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        }
        tx.commit().await?;
        // Deleted rows stay readable in free pages and the WAL until overwritten.
        sqlx::query("VACUUM").execute(&self.pool).await?;
        sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
            .execute(&self.pool)
            .await?;
        Ok(deleted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Deployment;
    use crate::db::SnapshotQuery;
    use crate::promotion::{ArrivalKind, BranchArrival};
    use crate::snapshot::MrStatsSnapshot;

    fn snapshot(project_id: &str) -> MrStatsSnapshot {
        MrStatsSnapshot {
            mr_id: "1".into(),
            project_id: project_id.into(),
            title: "t".into(),
            trigger: crate::snapshot::SnapshotTrigger::OnMerge,
            author: "a".into(),
            assignee: None,
            reviewers: vec!["r".into()],
            merged_by: None,
            milestone: None,
            labels: vec!["bug".into()],
            target_branch: "main".into(),
            state: "merged".into(),
            created_at: None,
            merged_at: Some("2026-01-02T00:00:00Z".into()),
            updated_at: None,
            ready_at: None,
            files_changed: 1,
            additions: 1,
            deletions: 1,
            commits_count: 1,
            diff_difficulty: None,
            user_notes_count: 0,
            pipeline_count: 0,
            pipeline_failure_count: 0,
        }
    }

    #[tokio::test]
    async fn forgetting_a_project_leaves_the_others() {
        let db = SqliteStatsDb::open(":memory:").await.unwrap();
        for project in ["1", "2"] {
            db.upsert_snapshot(&snapshot(project)).await.unwrap();
            db.record_branch_arrival(&BranchArrival {
                project_id: project.into(),
                mr_id: "1".into(),
                branch: "production".into(),
                arrived_at: chrono::Utc::now(),
                how: ArrivalKind::Merge,
                merged_at: None,
            })
            .await
            .unwrap();
            db.record_deployments(
                project,
                &[Deployment {
                    environment: "production".into(),
                    reference: "main".into(),
                    sha: "abc".into(),
                    created_at: chrono::Utc::now(),
                    status: "success".into(),
                }],
            )
            .await
            .unwrap();
        }
        assert_eq!(db.forget_project("1").await.unwrap(), 3);
        let left = db.query(&SnapshotQuery::default()).await.unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].snapshot.project_id, "2");
        assert!(db.query_deployments("1", None).await.unwrap().is_empty());
        assert_eq!(db.query_deployments("2", None).await.unwrap().len(), 1);
        let labels: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM mr_labels")
            .fetch_one(&db.pool)
            .await
            .unwrap();
        assert_eq!(labels, 1, "the labels of its snapshots went with them");
    }
}
