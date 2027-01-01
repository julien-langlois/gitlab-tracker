//! When each MR was last opened, by project: what is new since is told from it.

use super::*;

/// The last time an MR was opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Visit {
    /// RFC 3339, in UTC with milliseconds: compared as text.
    pub at: String,
    /// What happened up to there was known then.
    pub seen_until: String,
    /// The MR's head commit then.
    pub head: Option<String>,
}

impl StateDb {
    /// The project's visits, by MR id; none when it has none.
    pub async fn load_visits(
        &self,
        gitlab_url: &str,
        project_id: &str,
    ) -> StoreResult<HashMap<String, Visit>> {
        let Some(key) = self.project_key(gitlab_url, project_id).await? else {
            return Ok(HashMap::new());
        };
        let mut visits = HashMap::new();
        for row in sqlx::query(
            "SELECT mr_id, visited_at, seen_until, head FROM mr_visits WHERE project = ?",
        )
        .bind(key)
        .fetch_all(&self.pool)
        .await?
        {
            visits.insert(
                row.try_get("mr_id")?,
                Visit {
                    at: row.try_get("visited_at")?,
                    seen_until: row.try_get("seen_until")?,
                    head: row.try_get("head")?,
                },
            );
        }
        Ok(visits)
    }

    /// Records the last visit of `mr_id`; an older one than what is there is left
    /// out (the writes may come out of order).
    pub async fn save_visit(
        &self,
        gitlab_url: &str,
        project_id: &str,
        mr_id: &str,
        visit: &Visit,
    ) -> StoreResult<()> {
        let key = self.project_key_or_insert(gitlab_url, project_id).await?;
        sqlx::query(
            "INSERT INTO mr_visits (project, mr_id, visited_at, seen_until, head)
             VALUES (?, ?, ?, ?, ?)
             ON CONFLICT (project, mr_id) DO UPDATE SET
                 visited_at = excluded.visited_at,
                 seen_until = excluded.seen_until,
                 head = excluded.head
             WHERE excluded.visited_at >= visited_at",
        )
        .bind(key)
        .bind(mr_id)
        .bind(&visit.at)
        .bind(&visit.seen_until)
        .bind(&visit.head)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
