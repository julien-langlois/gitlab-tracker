//! The tickets the tracker said it cannot give (none by that number, or out of
//! the key's reach), by project and tracker: the MRs naming them are known at
//! startup without asking it again.

use super::*;

/// A ticket the tracker cannot give.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketMiss {
    pub ticket: String,
    /// It exists, out of the key's reach (else: no ticket by that number).
    pub no_access: bool,
    /// When the tracker said so (RFC 3339).
    pub checked_at: String,
}

impl StateDb {
    /// The project's misses on `tracker`; none when it has none.
    pub async fn load_ticket_misses(
        &self,
        gitlab_url: &str,
        project_id: &str,
        tracker: &str,
    ) -> StoreResult<Vec<TicketMiss>> {
        let Some(key) = self.project_key(gitlab_url, project_id).await? else {
            return Ok(Vec::new());
        };
        let mut misses = Vec::new();
        for row in sqlx::query(
            "SELECT ticket, no_access, checked_at FROM ticket_misses
             WHERE project = ? AND tracker = ? ORDER BY ticket",
        )
        .bind(key)
        .bind(tracker)
        .fetch_all(&self.pool)
        .await?
        {
            misses.push(TicketMiss {
                ticket: row.try_get("ticket")?,
                no_access: row.try_get::<i64, _>("no_access")? != 0,
                checked_at: row.try_get("checked_at")?,
            });
        }
        Ok(misses)
    }

    /// Replaces the project's misses on `tracker` with `misses`.
    pub async fn save_ticket_misses(
        &self,
        gitlab_url: &str,
        project_id: &str,
        tracker: &str,
        misses: &[TicketMiss],
    ) -> StoreResult<()> {
        if misses.is_empty() && self.project_key(gitlab_url, project_id).await?.is_none() {
            return Ok(());
        }
        let key = self.project_key_or_insert(gitlab_url, project_id).await?;
        let mut tx = self.pool.begin().await?;
        sqlx::query("DELETE FROM ticket_misses WHERE project = ? AND tracker = ?")
            .bind(key)
            .bind(tracker)
            .execute(&mut *tx)
            .await?;
        for miss in misses {
            sqlx::query(
                "INSERT INTO ticket_misses (project, tracker, ticket, no_access, checked_at)
                 VALUES (?, ?, ?, ?, ?)",
            )
            .bind(key)
            .bind(tracker)
            .bind(&miss.ticket)
            .bind(i64::from(miss.no_access))
            .bind(&miss.checked_at)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }
}
