//! Where people of a project work from when it is not where the team does,
//! for the public holidays of the Availability page: a login and a place
//! (`ma`, `ch/ch-ge`), read by the binary.

use super::*;

impl StateDb {
    /// The project's people working from elsewhere: (login, place), by login.
    pub async fn load_holiday_places(
        &self,
        gitlab_url: &str,
        project_id: &str,
    ) -> StoreResult<Vec<(String, String)>> {
        let Some(key) = self.project_key(gitlab_url, project_id).await? else {
            return Ok(Vec::new());
        };
        let mut places = Vec::new();
        for row in
            sqlx::query("SELECT login, place FROM holiday_places WHERE project = ? ORDER BY login")
                .bind(key)
                .fetch_all(&self.pool)
                .await?
        {
            places.push((row.try_get("login")?, row.try_get("place")?));
        }
        Ok(places)
    }

    /// Sets where `login` works from (replacing what was set).
    pub async fn set_holiday_place(
        &self,
        gitlab_url: &str,
        project_id: &str,
        login: &str,
        place: &str,
    ) -> StoreResult<()> {
        let key = self.project_key_or_insert(gitlab_url, project_id).await?;
        sqlx::query(
            "INSERT INTO holiday_places (project, login, place) VALUES (?, ?, ?)
             ON CONFLICT (project, login) DO UPDATE SET place = excluded.place",
        )
        .bind(key)
        .bind(login)
        .bind(place)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// `login` works from where the team does again; whether they did not.
    pub async fn remove_holiday_place(
        &self,
        gitlab_url: &str,
        project_id: &str,
        login: &str,
    ) -> StoreResult<bool> {
        let Some(key) = self.project_key(gitlab_url, project_id).await? else {
            return Ok(false);
        };
        let done = sqlx::query("DELETE FROM holiday_places WHERE project = ? AND login = ?")
            .bind(key)
            .bind(login)
            .execute(&self.pool)
            .await?;
        Ok(done.rows_affected() > 0)
    }
}
