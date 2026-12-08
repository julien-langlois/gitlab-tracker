//! Changing the configured projects from the window: a replaced key reaches
//! every tab that uses it, an edited project's tab reloads, a removed project's
//! tab closes and what this computer kept of it is deleted.

use super::*;

/// The shown tab loading again: its instance, its project, and the load.
pub(super) type Reload = (
    String,
    String,
    std::sync::mpsc::Receiver<Result<Loaded, crate::SessionError>>,
);

/// A project about to be removed: the confirmation dialog's state.
pub(super) struct Removal {
    pub(super) entry: ProjectEntry,
    /// Another project uses the same GitLab instance: its token stays.
    pub(super) token_shared: bool,
    /// Another project uses the same ticket tracker: its key stays.
    pub(super) tracker_shared: bool,
    /// Ticked: the keys no other project uses are deleted too.
    pub(super) forget: crate::storage::ForgetKeys,
}

impl Removal {
    pub(super) fn new(entry: ProjectEntry, projects: &[ProjectEntry]) -> Self {
        let url = |u: &str| u.trim_end_matches('/').to_string();
        let others: Vec<&ProjectEntry> = projects
            .iter()
            .filter(|p| !crate::storage::is_same_project(p, &entry.gitlab_url, &entry.project_id))
            .collect();
        let token_shared = others
            .iter()
            .any(|p| url(&p.gitlab_url) == url(&entry.gitlab_url));
        let tracker_shared = entry.tracker.as_ref().is_some_and(|t| {
            others.iter().any(|p| {
                p.tracker
                    .as_ref()
                    .is_some_and(|o| url(&o.url) == url(&t.url))
            })
        });
        Self {
            entry,
            token_shared,
            tracker_shared,
            forget: crate::storage::ForgetKeys::default(),
        }
    }
}

impl GuiApp {
    /// Every open tab (shown or parked) as its `App`, with its index.
    fn open_apps(&mut self) -> Vec<(usize, &mut App)> {
        let mut apps = Vec::new();
        let mut active = Some(&mut self.app);
        for (index, slot) in self.tabs.iter_mut().enumerate() {
            match &mut slot.state {
                SlotState::Active => {
                    if let Some(app) = active.take() {
                        apps.push((index, app));
                    }
                }
                SlotState::Parked(tab) => apps.push((index, &mut tab.app)),
                _ => {}
            }
        }
        apps
    }

    /// GitLab took the new token of `gitlab_url`: every tab of that instance
    /// uses it from now on, and refreshes at once.
    pub(super) fn token_replaced(&mut self, gitlab_url: &str, token: zeroize::Zeroizing<String>) {
        let url = gitlab_url.trim_end_matches('/').to_string();
        let token: crate::gitlab::ApiToken = Arc::new(token);
        for (_, app) in self.open_apps() {
            if app.base_url.trim_end_matches('/') == url {
                app.token = token.clone();
                app.token_refused = false;
                // A full cycle at the next tick.
                app.time_left = 0;
            }
        }
        self.app
            .flash(format!("✔ {}", tl("Token replaced: refreshing…")), false);
    }

    /// The ticket tracker of `entry` took its new key: the tabs using it reload,
    /// their tracker built again with it.
    pub(super) fn tracker_key_replaced(&mut self, entry: &ProjectEntry) {
        let Some(tracker) = entry.tracker.as_ref() else {
            return;
        };
        let url = tracker.url.trim_end_matches('/').to_string();
        self.skip_redmine.remove(&url);
        let using: Vec<(usize, ProjectEntry)> = self
            .open_apps()
            .into_iter()
            .filter(|(_, app)| {
                app.project_settings
                    .tracker
                    .as_ref()
                    .is_some_and(|t| t.url.trim_end_matches('/') == url)
            })
            .map(|(index, app)| (index, app.project_settings.clone()))
            .collect();
        for (index, project) in using {
            self.reload_tab(index, project);
        }
    }

    /// `entry` was edited: its tab (when open) reloads with it.
    pub(super) fn project_edited(&mut self, entry: ProjectEntry) {
        if let Some(saved) = self
            .app
            .project_picker
            .iter_mut()
            .find(|p| crate::storage::is_same_project(p, &entry.gitlab_url, &entry.project_id))
        {
            *saved = entry.clone();
        }
        match self.tab_of(&entry.gitlab_url, &entry.project_id) {
            Some(index) => self.reload_tab(index, entry),
            None => self.app.flash(format!("✔ {}", tl("Project saved")), false),
        }
    }

    /// Loads the tab `index` again from `entry`, in the background: a parked
    /// tab is replaced at once by its loading one; the shown one stays until
    /// the new one is ready ([`Self::poll_reload`]).
    pub(super) fn reload_tab(&mut self, index: usize, entry: ProjectEntry) {
        if self.demo || index >= self.tabs.len() {
            return;
        }
        let mut slot = self.load_slot(entry, false);
        let name = slot.name.clone();
        if matches!(self.tabs[index].state, SlotState::Active) {
            // What it holds now is on disk before the new one reads it.
            self.save_state();
            block_on(self.state_writer.flush());
            if let SlotState::Loading { rx, .. } =
                std::mem::replace(&mut slot.state, SlotState::Closed)
            {
                self.reloading = Some((slot.url, slot.id, rx));
            }
            self.tabs[index].name = name.clone();
        } else {
            let old = std::mem::replace(&mut self.tabs[index], slot);
            if let SlotState::Parked(tab) = old.state {
                save_state(&tab.app, &tab.last_known_branches, &tab.state_writer);
                block_on(tab.state_writer.flush());
            }
        }
        self.app
            .flash(tf("Reloading {project}…", &[("project", &name)]), false);
    }

    /// Takes the reloaded shown tab once ready, in place of the old one.
    pub(super) fn poll_reload(&mut self) {
        let Some((url, id, rx)) = &self.reloading else {
            return;
        };
        let Ok(result) = rx.try_recv() else {
            return;
        };
        let (url, id) = (url.clone(), id.clone());
        self.reloading = None;
        let Some(index) = self.tab_of(&url, &id) else {
            return;
        };
        match result {
            Ok(Loaded::Session(session)) => {
                let mut tab = Tab::new(*session, &self.ctx);
                tab.app.theme = self.app.theme;
                match &mut self.tabs[index].state {
                    SlotState::Active => {
                        tab.page = self.page;
                        self.swap_tab(&mut tab);
                        self.after_swap();
                    }
                    // Another tab was shown meanwhile: parked, as it would be.
                    state => *state = SlotState::Parked(Box::new(tab)),
                }
                let name = self.tabs[index].name.clone();
                self.app.flash(
                    format!("✔ {}", tf("{project} reloaded", &[("project", &name)])),
                    false,
                );
            }
            Ok(Loaded::NeedsTokens(mode)) => {
                self.wizard = Some(setup::ProjectForm::new(&self.ctx, mode));
            }
            Err(e) => {
                tracing::warn!(error = %e, "Could not reload a project");
                self.app.flash(format!("✘ {e}"), true);
            }
        }
    }

    /// Why `entry` cannot be removed now, if it cannot: the window always shows
    /// a project, so the shown one goes only when another tab can take its place.
    pub(super) fn removal_blocked(&self, entry: &ProjectEntry) -> Option<&'static str> {
        let shown =
            crate::storage::is_same_project(entry, &self.app.base_url, &self.app.project_id);
        let other = self
            .tabs
            .iter()
            .any(|t| matches!(t.state, SlotState::Parked(_)));
        (shown && !other).then(|| tl("Open another project first: the window always shows one."))
    }

    /// Removes the project of `removal`: its tab closes, it leaves
    /// `projects.toml`, and its local data is deleted in the background.
    pub(super) fn remove_project(&mut self, removal: Removal) {
        let Removal { entry, forget, .. } = removal;
        let name = entry
            .name
            .clone()
            .unwrap_or_else(|| entry.project_id.clone());
        if self.demo {
            self.app
                .flash(tl("The demo changes nothing on disk."), false);
            return;
        }
        if let Some(index) = self.tab_of(&entry.gitlab_url, &entry.project_id) {
            // Its last state written and its writer flushed: nothing is saved
            // after the deletion.
            self.close_tab(index);
            if self.tab_of(&entry.gitlab_url, &entry.project_id).is_some() {
                return;
            }
        }
        let key = (
            entry.gitlab_url.trim_end_matches('/').to_string(),
            entry.project_id.clone(),
        );
        self.left_off.remove(&key);
        self.app
            .project_picker
            .retain(|p| !crate::storage::is_same_project(p, &key.0, &key.1));
        #[cfg(feature = "stats")]
        let stats = self.app.stats_db.clone();
        tokio::spawn(async move {
            crate::storage::remove_project(
                &entry,
                forget,
                #[cfg(feature = "stats")]
                stats,
            )
            .await;
        });
        prefs::save(&prefs::current(self));
        self.app.flash(
            format!(
                "✔ {}",
                tf(
                    "{project} removed, its local data deleted",
                    &[("project", &name)]
                )
            ),
            false,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(url: &str, id: &str, tracker: Option<&str>) -> ProjectEntry {
        ProjectEntry {
            gitlab_url: url.into(),
            project_id: id.into(),
            tracker: tracker.map(|t| crate::storage::TrackerConfig {
                provider: "redmine".into(),
                url: t.into(),
                extra: toml::Table::new(),
            }),
            ..ProjectEntry::default()
        }
    }

    #[test]
    fn a_removal_keeps_the_keys_other_projects_use() {
        let gone = project("https://a.example/", "1", Some("https://r.example"));
        let alone = Removal::new(gone.clone(), std::slice::from_ref(&gone));
        assert!(!alone.token_shared && !alone.tracker_shared);
        assert_eq!(
            alone.forget,
            crate::storage::ForgetKeys::default(),
            "nothing ticked"
        );

        let shared = Removal::new(
            gone.clone(),
            &[
                gone.clone(),
                project("https://a.example", "2", None),
                project("https://b.example", "3", Some("https://r.example/")),
            ],
        );
        assert!(shared.token_shared && shared.tracker_shared);
    }
}
