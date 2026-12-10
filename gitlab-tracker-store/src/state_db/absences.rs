//! The absences added by hand on the Availability page, by project: who, and
//! from which day to which (both included). Never a reason.

use super::*;

/// Someone away, from `first_day` to `last_day` (`YYYY-MM-DD`, both included).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Absence {
    pub login: String,
    pub first_day: String,
    pub last_day: String,
}

impl StateDb {
    /// The project's absences, by first day; none when it has none.
    pub async fn load_absences(
        &self,
        gitlab_url: &str,
        project_id: &str,
    ) -> StoreResult<Vec<Absence>> {
        let Some(key) = self.project_key(gitlab_url, project_id).await? else {
            return Ok(Vec::new());
        };
        let mut absences = Vec::new();
        for row in sqlx::query(
            "SELECT login, first_day, last_day FROM absences WHERE project = ?
             ORDER BY first_day, login",
        )
        .bind(key)
        .fetch_all(&self.pool)
        .await?
        {
            absences.push(Absence {
                login: row.try_get("login")?,
                first_day: row.try_get("first_day")?,
                last_day: row.try_get("last_day")?,
            });
        }
        Ok(absences)
    }

    /// Adds an absence; one of the same person from the same day is replaced.
    pub async fn add_absence(
        &self,
        gitlab_url: &str,
        project_id: &str,
        absence: &Absence,
    ) -> StoreResult<()> {
        let key = self.project_key_or_insert(gitlab_url, project_id).await?;
        sqlx::query(
            "INSERT INTO absences (project, login, first_day, last_day) VALUES (?, ?, ?, ?)
             ON CONFLICT (project, login, first_day) DO UPDATE SET last_day = excluded.last_day",
        )
        .bind(key)
        .bind(&absence.login)
        .bind(&absence.first_day)
        .bind(&absence.last_day)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Removes an absence; whether there was one.
    pub async fn remove_absence(
        &self,
        gitlab_url: &str,
        project_id: &str,
        login: &str,
        first_day: &str,
    ) -> StoreResult<bool> {
        let Some(key) = self.project_key(gitlab_url, project_id).await? else {
            return Ok(false);
        };
        let done =
            sqlx::query("DELETE FROM absences WHERE project = ? AND login = ? AND first_day = ?")
                .bind(key)
                .bind(login)
                .bind(first_day)
                .execute(&self.pool)
                .await?;
        Ok(done.rows_affected() > 0)
    }
}
