//! The tickets chosen by hand for MRs whose detected ticket is wrong (or that
//! have none), by project.

use super::*;

/// The ticket chosen for an MR: `ticket` `None` says it has none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketChoice {
    /// The tracker it was chosen on (`TrackerProvider::name`).
    pub tracker: String,
    pub ticket: Option<String>,
    /// When it was chosen (RFC 3339).
    pub chosen_at: String,
}

impl StateDb {
    /// The project's choices, by MR id; none when it has none.
    pub async fn load_ticket_choices(
        &self,
        gitlab_url: &str,
        project_id: &str,
    ) -> StoreResult<HashMap<String, TicketChoice>> {
        let Some(key) = self.project_key(gitlab_url, project_id).await? else {
            return Ok(HashMap::new());
        };
        let mut choices = HashMap::new();
        for row in sqlx::query(
            "SELECT mr_id, tracker, ticket, chosen_at FROM ticket_choices WHERE project = ?",
        )
        .bind(key)
        .fetch_all(&self.pool)
        .await?
        {
            choices.insert(
                row.try_get("mr_id")?,
                TicketChoice {
                    tracker: row.try_get("tracker")?,
                    ticket: row.try_get("ticket")?,
                    chosen_at: row.try_get("chosen_at")?,
                },
            );
        }
        Ok(choices)
    }

    /// Records the choice for `mr_id`, or forgets it (`None`: the detected
    /// ticket again).
    pub async fn set_ticket_choice(
        &self,
        gitlab_url: &str,
        project_id: &str,
        mr_id: &str,
        choice: Option<&TicketChoice>,
    ) -> StoreResult<()> {
        let Some(choice) = choice else {
            if let Some(key) = self.project_key(gitlab_url, project_id).await? {
                sqlx::query("DELETE FROM ticket_choices WHERE project = ? AND mr_id = ?")
                    .bind(key)
                    .bind(mr_id)
                    .execute(&self.pool)
                    .await?;
            }
            return Ok(());
        };
        let key = self.project_key_or_insert(gitlab_url, project_id).await?;
        sqlx::query(
            "INSERT INTO ticket_choices (project, mr_id, tracker, ticket, chosen_at)
             VALUES (?, ?, ?, ?, ?)
             ON CONFLICT (project, mr_id) DO UPDATE SET
                 tracker = excluded.tracker, ticket = excluded.ticket,
                 chosen_at = excluded.chosen_at",
        )
        .bind(key)
        .bind(mr_id)
        .bind(&choice.tracker)
        .bind(&choice.ticket)
        .bind(&choice.chosen_at)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
