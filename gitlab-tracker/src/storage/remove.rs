//! Removing a project from the window: out of `projects.toml`, and everything
//! this computer kept of it deleted (the user's choice, for privacy).

use super::*;

/// Which keys a removal also deletes from the OS keyring (the last project
/// using them, and asked for).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ForgetKeys {
    pub gitlab: bool,
    pub tracker: bool,
}

/// Removes `entry` from `projects.toml` and deletes what was kept of it: its
/// MRs and their history in `tracker.db`, its statistics in `stats.db` (unless
/// a project of another instance shares its id there), the JSON files of
/// before, and the keys of `keys` when no other project uses them.
/// Best-effort: a step that fails is logged and the others still run.
pub async fn remove_project(
    entry: &ProjectEntry,
    keys: ForgetKeys,
    #[cfg(feature = "stats")] stats: Option<std::sync::Arc<gitlab_tracker_stats::SqliteStatsDb>>,
) {
    let (url, id) = (entry.gitlab_url.trim_end_matches('/'), &entry.project_id);
    let mut cfg = load_projects_toml().await;
    let was_active = cfg
        .projects
        .iter()
        .any(|p| is_same_project(p, url, id) && p.active);
    cfg.projects.retain(|p| !is_same_project(p, url, id));
    if was_active {
        if let Some(first) = cfg.projects.first_mut() {
            first.active = true;
        }
    }
    save_projects_toml(&cfg).await;
    let others = &cfg.projects;

    let Some(dir) = get_save_dir() else {
        return;
    };
    match crate::state_db::open_in(&dir).await {
        Ok(db) => {
            if let Err(error) = db.forget_project(url, id).await {
                tracing::warn!(%error, "Could not delete the project's MRs from tracker.db");
            }
        }
        Err(error) => tracing::warn!(%error, "Could not open tracker.db to delete the project"),
    }
    for prefix in ["tracker_", "merges_", "owners_"] {
        let name = tracker_state_file_name(url, id).replacen("tracker_", prefix, 1);
        for file in [dir.join(&name), dir.join(format!("{name}.imported"))] {
            if let Err(error) = tokio::fs::remove_file(&file).await {
                if error.kind() != std::io::ErrorKind::NotFound {
                    tracing::warn!(%error, path = ?file, "Could not delete a file of the project");
                }
            }
        }
    }

    // stats.db knows projects by id only: one of another instance with the same
    // id would lose its figures too, so they are kept then.
    #[cfg(feature = "stats")]
    if let Some(stats) = stats {
        if others.iter().any(|p| &p.project_id == id) {
            tracing::warn!("Statistics kept: another project has the same id");
        } else if let Err(error) = stats.forget_project(id).await {
            tracing::warn!(%error, "Could not delete the project's statistics");
        }
    }

    let gitlab = keys.gitlab
        && !others
            .iter()
            .any(|p| p.gitlab_url.trim_end_matches('/') == url);
    let tracker = entry
        .tracker
        .as_ref()
        .map(|t| t.url.trim_end_matches('/').to_string())
        .filter(|t| {
            keys.tracker
                && !others.iter().any(|p| {
                    p.tracker
                        .as_ref()
                        .is_some_and(|o| o.url.trim_end_matches('/') == t)
                })
        });
    let url = url.to_string();
    #[cfg(feature = "gui")]
    let project = id.to_string();
    let deleted = tokio::task::spawn_blocking(move || {
        // The project's team calendar link is its own: it goes with it.
        #[cfg(feature = "gui")]
        if let Err(error) = crate::team_calendar::delete_link(&url, &project) {
            tracing::warn!(%error, "Could not delete the team calendar link from the keyring");
        }
        if gitlab {
            if let Err(error) =
                gitlab_tracker_core::secrets::delete_secret(KEYRING_SERVICE, &account_for(&url))
            {
                tracing::warn!(%error, "Could not delete the GitLab token from the keyring");
            }
        }
        #[cfg(feature = "redmine")]
        if let Some(tracker) = tracker {
            gitlab_tracker_redmine::keyring::delete_token(&tracker);
        }
        #[cfg(not(feature = "redmine"))]
        let _ = tracker;
    })
    .await;
    if let Err(error) = deleted {
        tracing::warn!(%error, "Could not delete the keys from the keyring");
    }
}
