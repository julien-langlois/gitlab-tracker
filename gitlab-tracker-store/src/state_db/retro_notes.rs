//! The team notes of the Retro page, by project and milestone: what to keep,
//! change or try, in the order they were written.

use super::*;

/// A team note: its kind (`keep`, `change` or `try`) and its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetroNote {
    pub id: i64,
    pub kind: String,
    pub text: String,
}

impl StateDb {
    /// The notes of a milestone, oldest first; none when it has none.
    pub async fn load_retro_notes(
        &self,
        gitlab_url: &str,
        project_id: &str,
        milestone: &str,
    ) -> StoreResult<Vec<RetroNote>> {
        let Some(key) = self.project_key(gitlab_url, project_id).await? else {
            return Ok(Vec::new());
        };
        let mut notes = Vec::new();
        for row in sqlx::query(
            "SELECT id, kind, text FROM retro_notes WHERE project = ? AND milestone = ?
             ORDER BY id",
        )
        .bind(key)
        .bind(milestone)
        .fetch_all(&self.pool)
        .await?
        {
            notes.push(RetroNote {
                id: row.try_get("id")?,
                kind: row.try_get("kind")?,
                text: row.try_get("text")?,
            });
        }
        Ok(notes)
    }

    /// Adds a note to a milestone; its id.
    pub async fn add_retro_note(
        &self,
        gitlab_url: &str,
        project_id: &str,
        milestone: &str,
        kind: &str,
        text: &str,
    ) -> StoreResult<i64> {
        let key = self.project_key_or_insert(gitlab_url, project_id).await?;
        let done = sqlx::query(
            "INSERT INTO retro_notes (project, milestone, kind, text) VALUES (?, ?, ?, ?)",
        )
        .bind(key)
        .bind(milestone)
        .bind(kind)
        .bind(text)
        .execute(&self.pool)
        .await?;
        Ok(done.last_insert_rowid())
    }

    /// Writes a note anew; whether it was there.
    pub async fn edit_retro_note(
        &self,
        gitlab_url: &str,
        project_id: &str,
        id: i64,
        text: &str,
    ) -> StoreResult<bool> {
        let Some(key) = self.project_key(gitlab_url, project_id).await? else {
            return Ok(false);
        };
        let done = sqlx::query("UPDATE retro_notes SET text = ? WHERE project = ? AND id = ?")
            .bind(text)
            .bind(key)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(done.rows_affected() > 0)
    }

    /// Removes a note; whether there was one.
    pub async fn remove_retro_note(
        &self,
        gitlab_url: &str,
        project_id: &str,
        id: i64,
    ) -> StoreResult<bool> {
        let Some(key) = self.project_key(gitlab_url, project_id).await? else {
            return Ok(false);
        };
        let done = sqlx::query("DELETE FROM retro_notes WHERE project = ? AND id = ?")
            .bind(key)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(done.rows_affected() > 0)
    }
}
