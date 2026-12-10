//! The people's GitLab status (`GET /users/:id_or_username/status`), for the
//! Availability page: their availability ("busy"), emoji and message, and when
//! the status clears. Optional: a token without the *Status* permission makes
//! the whole read skipped, never an error.

use super::*;

/// A person's status, as GitLab gives it; every field may be absent.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize)]
pub struct UserStatus {
    /// Its emoji's name, e.g. `palm_tree`.
    #[serde(default)]
    pub emoji: Option<String>,
    /// `busy` or `not_set`.
    #[serde(default)]
    pub availability: Option<String>,
    #[serde(default)]
    pub message: Option<String>,
    /// When GitLab clears it (RFC 3339), if it was set to clear.
    #[serde(default)]
    pub clear_status_at: Option<String>,
}

/// What reading the statuses gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusRead {
    /// The status of each person read, by login (a person whose status could
    /// not be read is left out).
    Read(Vec<(String, UserStatus)>),
    /// GitLab refused the token (`401`/`403`): the source is skipped.
    Refused,
}

/// Reads the status of each of `logins`, one after the other (a team is a
/// handful of people, read every half hour).
pub async fn user_statuses(base_url: &str, token: &str, logins: &[String]) -> StatusRead {
    let base = base_url.trim_end_matches('/');
    let mut read = Vec::new();
    for login in logins {
        let url = format!("{base}/api/v4/users/{}/status", urlencoding::encode(login));
        let res = match http_client()
            .get(&url)
            .header("PRIVATE-TOKEN", token)
            .send_paced()
            .await
        {
            Ok(res) => res,
            Err(e) => {
                tracing::warn!("status of {login} not read: {}", e.without_url());
                continue;
            }
        };
        match res.status() {
            reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN => {
                return StatusRead::Refused;
            }
            s if s.is_success() => match res.json::<UserStatus>().await {
                Ok(status) => read.push((login.clone(), status)),
                Err(e) => tracing::warn!("status of {login} not read: {e}"),
            },
            s => tracing::warn!("status of {login} not read: GitLab answered {s}"),
        }
    }
    StatusRead::Read(read)
}
