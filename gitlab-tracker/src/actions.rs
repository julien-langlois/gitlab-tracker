//! What the user can ask the app to do, independent of how they asked.
//!
//! The TUI maps keys to an [`Action`] in `events.rs`; another frontend maps its own
//! input (clicks, menus) to the same actions. [`dispatch`] holds the behaviour once,
//! so both frontends stay in step. Moving a cursor inside a popup or editing a text
//! field is input handling, not an action: each frontend keeps that to itself.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use tokio::sync::{mpsc::UnboundedSender, Semaphore};

use crate::app::{App, InputMode, LogTimeField, LogTimeForm};
use crate::gitlab::{spawn_milestone_mrs_fetch, spawn_mr_fetch, spawn_open_mrs_fetch, CachePolicy};
use crate::i18n::tl;
use crate::models::AppEvent;
use crate::storage::{
    save_branch_flow_async, save_branches_async, save_hide_merged_async,
    save_project_settings_async, save_visible_columns_async, ProjectEntry, StateFile, StateWriter,
};
use crate::utils::parse_duration_to_hours;

/// A request from the user, as understood by the app.
#[derive(Debug, Clone)]
pub enum Action {
    /// Parses the text typed in the input field: `123` tracks an MR, `-123` stops
    /// tracking it, `name` tracks a branch and `-name` stops tracking it.
    SubmitInput(String),
    /// Tracks every MR of a milestone (by title).
    TrackMilestone(String),
    /// Tracks every MR open on GitLab, those stopped before included
    /// (Settings › Sync, and the first run's "Everything open").
    #[cfg_attr(
        not(feature = "gui"),
        allow(dead_code, reason = "only the window offers it")
    )]
    TrackOpenMrs,
    /// Refetches every tracked MR and its tracker ticket, bypassing the caches.
    Refresh,
    /// Opens the selected MR in the default browser.
    OpenSelectedMr,
    /// Opens the selected MR's tracker ticket in the default browser.
    OpenSelectedTicket,
    /// Asks the tracker for these tickets (the ticket picker's choices).
    #[cfg_attr(
        not(feature = "gui"),
        allow(dead_code, reason = "only the window picks tickets")
    )]
    LookUpTickets(Vec<String>),
    /// Links an MR to the ticket picked by hand (or back to the detected one),
    /// and keeps the choice on this machine.
    #[cfg_attr(
        not(feature = "gui"),
        allow(dead_code, reason = "only the window picks tickets")
    )]
    SetTicket {
        mr_id: String,
        pick: crate::app::TicketPick,
    },
    /// Copies the git clone command for the selected MR's source branch.
    YankCloneCommand,
    /// Copies the visible MRs as a Markdown release checklist.
    CopyChecklist,
    /// Flags or unflags the selected MR, and saves the state.
    ToggleFlagSelected,
    /// Hides or shows merged MRs, and saves the choice for the project.
    ToggleHideMerged,
    /// Hides the merged MRs or shows them for the time of a saved view: not
    /// saved as the project's setting (window only).
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    SetHideMerged(bool),
    /// Shows only the MRs of the filter at this index in `App::filter_defs`
    /// (`query`: the text of the filters that take one).
    // The TUI applies its filter picker through `App::apply_filter_picker`.
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    SetFilter {
        index: usize,
        query: String,
    },
    /// Sets the filters on top of the active one, all to pass (window only).
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    SetFilters(Vec<crate::app::ActiveFilter>),
    /// Shows only the MRs of one status (or all again), from the status bar.
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    SetStatusPick(Option<crate::status::StatusKind>),
    CycleSortColumn,
    /// Sorts by this column, or reverses the order when it is the current one.
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    SortBy(crate::app::SortColumn),
    ToggleSortOrder,
    /// Stops tracking the selected MR.
    RemoveSelected,
    /// Stops tracking these MRs.
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    StopTracking(Vec<String>),
    /// Puts the MRs last taken off the list back.
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    UndoRemoval,
    /// Moves a tracked branch (its table column) from one place to another.
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    MoveBranch {
        from: usize,
        to: usize,
    },
    /// Sets what a tracked branch is for (its role, its parent) and saves it.
    #[cfg_attr(
        not(feature = "gui"),
        allow(dead_code, reason = "only the window draws the branch flow")
    )]
    SetBranchFlow {
        branch: String,
        setting: crate::branch_flow::BranchSetting,
    },
    /// Opens the Log Time form for the selected MR's ticket, loading the
    /// activities on first use. Does nothing when the MR has no linked ticket.
    OpenLogTime,
    /// Validates the Log Time form and sends the entry to the tracker.
    SubmitLogTime,
    /// Saves the visible columns to `projects.toml`.
    SaveVisibleColumns,
    /// Opens the project settings form.
    OpenSettings,
    /// Saves the project settings form to `projects.toml` and applies it.
    SaveSettings,
    /// Loads `projects.toml` and opens the project picker on the current project.
    OpenProjectPicker,
    /// Opens the terminal's ticket picker on the selected MR.
    OpenTicketPicker,
    /// Switches to another project (ignored when it is the current one).
    SwitchProject(Box<ProjectEntry>),
    /// Opens the stats view and computes a fresh report.
    #[cfg(feature = "stats")]
    OpenStats,
    /// Recomputes the stats report.
    #[cfg(feature = "stats")]
    RefreshStats,
    /// Moves to the next stats time window and recomputes the report.
    #[cfg(feature = "stats")]
    CycleStatsWindow,
}

/// What [`dispatch`] needs beyond the app state: the API semaphore, the event
/// bus and the branches known at the last save.
pub struct ActionContext<'a> {
    pub api_semaphore: &'a Arc<Semaphore>,
    pub tx: &'a UnboundedSender<AppEvent>,
    pub last_known_branches: &'a mut HashMap<String, HashSet<String>>,
    /// Saves the state in the background (the window, which must not wait on the
    /// disk); `None` writes it before returning (the TUI).
    pub state_writer: Option<&'a StateWriter>,
}

/// Saves the tracked MRs: in the background in the window, at once in the TUI.
async fn save_state(app: &App, ctx: &ActionContext<'_>) {
    let file = StateFile::new(
        &app.mrs,
        ctx.last_known_branches,
        app.discovery_started_at.as_deref(),
        &app.dismissed_mr_ids,
        &app.base_url,
        &app.project_id,
    );
    match (
        file.map(|f| f.with_ticket_misses(app.ticket_misses())),
        ctx.state_writer,
    ) {
        (Some(file), Some(writer)) => writer.save(file),
        (Some(file), None) => file.write().await,
        (None, _) => {}
    }
}

/// Records that `!id` was opened (on GitLab when `live`), here and in the
/// database: in the background, as a write can wait for the one of a refresh.
pub(crate) fn visit(app: &mut App, id: &str, live: bool) {
    let visit = app.visit(id, live);
    if let Some(visit) = visit.filter(|_| !app.read_only) {
        let (url, project, id) = (app.base_url.clone(), app.project_id.clone(), id.to_string());
        tokio::spawn(async move {
            crate::storage::save_visit_async(&url, &project, &id, &visit).await;
        });
    }
}

/// Performs `action` on `app`.
pub async fn dispatch(action: Action, app: &mut App, ctx: &mut ActionContext<'_>) {
    let tx = ctx.tx;
    match action {
        Action::SubmitInput(value) => submit_input(app, &value, ctx.api_semaphore, tx).await,

        Action::MoveBranch { from, to } => {
            if from < app.branches.len() && to < app.branches.len() && from != to {
                let branch = app.branches.remove(from);
                app.branches.insert(to, branch);
                if !app.read_only {
                    save_branches_async(&app.branches, &app.base_url, &app.project_id).await;
                }
            }
        }

        Action::SetBranchFlow { branch, setting } => {
            let flow = app.project_settings.branch_flow.get_or_insert_default();
            if setting.is_empty() {
                flow.remove(&branch);
            } else {
                flow.insert(branch, setting);
            }
            if flow.is_empty() {
                app.project_settings.branch_flow = None;
            }
            if !app.read_only {
                save_branch_flow_async(
                    app.project_settings.branch_flow.as_ref(),
                    &app.base_url,
                    &app.project_id,
                )
                .await;
            }
        }

        Action::TrackMilestone(title) => {
            // Filter by milestone title — the GitLab MRs API uses the title,
            // not the numeric milestone ID, for the `milestone` query parameter.
            if !app.read_only {
                spawn_milestone_mrs_fetch(app.fetch_context(), title, tx.clone());
            }
        }

        Action::TrackOpenMrs => {
            if app.read_only {
                // The demo has no GitLab to ask; it tracks all of its MRs.
                app.flash(tl("Every open MR is already tracked"), false);
            } else if !app.open_mrs_reading {
                // One read at a time.
                app.open_mrs_reading = true;
                spawn_open_mrs_fetch(app.fetch_context(), tx.clone());
            }
        }

        Action::Refresh => refresh(app, ctx.api_semaphore, tx),

        Action::OpenSelectedMr => {
            if let Some(mr) = app.selected_mr() {
                let id = mr.id.clone();
                let _ = open::that_detached(app.mr_url(mr));
                visit(app, &id, true);
            }
        }

        Action::OpenSelectedTicket => {
            if let Some(ticket) = app.selected_mr().and_then(|mr| mr.linked_ticket.as_ref()) {
                let _ = open::that_detached(&ticket.url);
            }
        }

        Action::LookUpTickets(ids) => app.look_up_tickets(ids, tx),

        Action::SetTicket { mr_id, pick } => {
            let Some(choice) = app.set_ticket_pick(&mr_id, pick, tx) else {
                return;
            };
            if !app.read_only {
                crate::storage::save_ticket_choice_async(
                    &app.base_url,
                    &app.project_id,
                    &mr_id,
                    choice.as_ref(),
                )
                .await;
                save_state(app, ctx).await;
            }
        }

        Action::YankCloneCommand => app.yank_clone_command(),
        Action::CopyChecklist => app.yank_markdown_checklist(),

        Action::ToggleFlagSelected => {
            if app.toggle_flag_selected().is_some() && !app.read_only {
                save_state(app, ctx).await;
            }
        }

        Action::ToggleHideMerged => {
            let hide = !app.config.hide_merged;
            app.config.hide_merged = hide;
            app.project_settings.hide_merged = Some(hide);
            app.clamp_selection();
            if !app.read_only {
                save_hide_merged_async(hide, &app.base_url, &app.project_id).await;
            }
        }

        Action::SetHideMerged(hide) => {
            app.config.hide_merged = hide;
            app.clamp_selection();
        }

        Action::SetFilter { index, query } => app.set_filter(index, query),
        Action::SetFilters(filters) => app.set_filters(filters),
        Action::SetStatusPick(pick) => app.set_status_pick(pick),
        Action::CycleSortColumn => app.cycle_sort_column(),
        Action::SortBy(column) => app.sort_by(column),
        Action::ToggleSortOrder => app.toggle_sort_order(),

        Action::RemoveSelected => {
            // The selection indexes the visible (filtered) list: resolve the id.
            if let Some(id) = app.selected_mr().map(|mr| mr.id.clone()) {
                let _ = tx.send(AppEvent::MrRemovedById(id));
            }
        }

        Action::StopTracking(ids) => {
            for id in ids {
                let _ = tx.send(AppEvent::MrRemovedById(id));
            }
        }
        Action::UndoRemoval => {
            let _ = tx.send(AppEvent::RemovalUndone);
        }

        Action::OpenLogTime => {
            let has_ticket = app
                .selected_mr()
                .and_then(|mr| mr.linked_ticket.as_ref())
                .is_some();
            if has_ticket {
                app.log_time_form = LogTimeForm::default();
                app.input_mode = InputMode::LogTime;

                // Fetch activities lazily if not yet loaded.
                if app.activities.is_empty() {
                    if let Some(provider) = app.tracker.as_ref().map(Arc::clone) {
                        app.activities_error = None;
                        let tx2 = tx.clone();
                        tokio::spawn(async move {
                            let activities = provider.fetch_activities().await;
                            let _ = tx2.send(AppEvent::ActivitiesLoaded(activities));
                        });
                    }
                }
            }
        }

        Action::SubmitLogTime => submit_log_time(app, tx),

        Action::SaveVisibleColumns => {
            if !app.read_only {
                save_visible_columns_async(
                    &app.config.visible_columns,
                    &app.base_url,
                    &app.project_id,
                )
                .await;
            }
        }

        Action::OpenSettings => {
            app.settings_editor =
                crate::settings::SettingsEditorState::from_project_entry(&app.project_settings);
            app.settings_editor.reset_cursor();
            app.input_mode = InputMode::Settings;
        }

        Action::SaveSettings => {
            let project_table = app.settings_editor.to_project_table();
            if app.read_only {
                app.settings_editor.cancel();
            } else if let Some(project) =
                save_project_settings_async(&project_table, &app.base_url, &app.project_id).await
            {
                app.project_settings = project;
                let editor = std::mem::take(&mut app.settings_editor);
                editor.apply_to_app(app);
                app.settings_editor =
                    crate::settings::SettingsEditorState::from_project_entry(&app.project_settings);
                app.config.signed_commits = app
                    .project_settings
                    .signed_commits
                    .as_ref()
                    .and_then(crate::storage::SignedCommitsConfig::policy);
                app.spawn_signature_checks(ctx.api_semaphore, tx);
            }
        }

        Action::OpenTicketPicker => {
            if let Some(mr_id) = app.selected_mr().map(|mr| mr.id.clone()) {
                app.open_ticket_picker(&mr_id, ctx.tx);
            }
        }

        Action::OpenProjectPicker => {
            // Switching needs the network: not in demo.
            if !app.read_only {
                app.project_picker = crate::storage::load_projects_toml().await.projects;
                app.project_picker_cursor = app
                    .project_picker
                    .iter()
                    .position(|p| {
                        crate::storage::is_same_project(p, &app.base_url, &app.project_id)
                    })
                    .unwrap_or(0);
                app.input_mode = InputMode::ProjectPicker;
            }
        }

        Action::SwitchProject(entry) => {
            if !crate::storage::is_same_project(&entry, &app.base_url, &app.project_id) {
                app.switch_to = Some(*entry);
            }
        }

        #[cfg(feature = "stats")]
        Action::OpenStats => {
            app.input_mode = InputMode::Stats;
            crate::ui::stats::trigger_stats_refresh(app, tx);
        }
        #[cfg(feature = "stats")]
        Action::RefreshStats => crate::ui::stats::trigger_stats_refresh(app, tx),
        #[cfg(feature = "stats")]
        Action::CycleStatsWindow => {
            app.stats_view.window = app.stats_view.window.next();
            crate::ui::stats::trigger_stats_refresh(app, tx);
        }
    }
}

fn refresh(app: &mut App, api_semaphore: &Arc<Semaphore>, tx: &UnboundedSender<AppEvent>) {
    app.time_left = app.refresh_interval_secs;
    app.sentinel_left = app.sentinel_interval_secs;
    if app.read_only {
        return; // demo: only the countdown restarts
    }
    if app.refresh_in_flight() {
        app.flash(tl("Refresh already running — wait for it to finish"), false);
        return;
    }
    app.time_entries.clear();
    // Everything is read again, caches aside: the sentinel need not look at
    // what changed before (an automatic cycle keeps its caches, and counts on
    // the sentinel for what moves without touching them).
    let now = app.sentinel.server_now(chrono::Utc::now());
    app.sentinel.since = app.sentinel.since.max(now - crate::sentinel::OVERLAP);
    app.sentinel.deferred.clear();
    let ctx = app.fetch_context();

    // Run the discovery poller on manual refresh as well, so a manual refresh
    // behaves like the automatic refresh cycle when auto-polling is enabled.
    if app.discovery_enabled {
        app.spawn_discovery(ctx.clone(), tx);
    }

    let mut ticket_links = Vec::new();
    let mut batch = Vec::new();
    for mr in &mut app.mrs {
        let mut cached = mr.begin_fetch();
        // Force a full re-sync on manual refresh: bypass all cache guards
        // so the user always gets an up-to-date snapshot, even for
        // already-merged MRs whose caches would otherwise be permanent.
        cached.cache_policy = CachePolicy::ForceAll;
        batch.push((mr.id.clone(), cached));
        // Track pending fetches to drive the spinner in the table title.
        app.pending_refresh_fetches.insert(mr.id.clone());

        // Re-read the linked ticket so that spent_hours and time entries reflect
        // any change logged since the last refresh, regardless of whether the
        // GitLab MR itself was updated (all tickets in one go, after the loop).
        if let Some(ticket) = &mr.linked_ticket {
            ticket_links.push((ticket.id.clone(), mr.id.clone()));
        }
    }
    // A milestone's due date can move without any of its MRs changing.
    crate::gitlab::spawn_milestones_fetch(ctx.clone(), tx.clone());
    crate::gitlab::spawn_mr_fetches(ctx, batch, api_semaphore.clone(), tx.clone());
    if let Some(provider) = app.tracker.as_ref().map(Arc::clone) {
        crate::app::spawn_tickets_fetch(provider, ticket_links, tx);
    }
    app.scans_due = true;
    app.start_refresh_cycle("manual");
}

fn submit_log_time(app: &mut App, tx: &UnboundedSender<AppEvent>) {
    // Validate duration before submitting.
    let hours = match parse_duration_to_hours(&app.log_time_form.duration_input) {
        Err(e) => {
            app.log_time_form.error = Some(e.translated());
            app.log_time_form.focused_field = LogTimeField::Duration;
            return;
        }
        Ok(h) => h,
    };
    if app.activities.is_empty() {
        app.log_time_form.error = Some(tl("No activities loaded").into());
        return;
    }
    if app.log_time_form.submitting {
        return; // Already in flight — ignore a double submit.
    }

    // Resolve the selected activity, the tracker ticket id, and the parent MR id
    // (needed to route the refresh).
    let activity = app
        .activities
        .get(app.log_time_form.selected_activity_idx)
        .cloned();
    let selected_mr = app.selected_mr();
    let mr_id = selected_mr.map(|mr| mr.id.clone());
    let ticket_id = selected_mr
        .and_then(|mr| mr.linked_ticket.as_ref())
        .map(|t| t.id.clone());

    let (Some(activity), Some(mr_id), Some(ticket_id)) = (activity, mr_id, ticket_id) else {
        app.log_time_form.error = Some(tl("No linked ticket selected").into());
        return;
    };
    if app.read_only {
        // Demo: logging time would write to the tracker.
        app.log_time_form.error = Some(tl("Demo: no time is logged").into());
        return;
    }

    app.log_time_form.submitting = true;
    app.log_time_form.error = None;

    let Some(provider) = app.tracker.as_ref().map(Arc::clone) else {
        return;
    };
    let comment = app.log_time_form.comment_input.clone();
    let spent_on = chrono::Utc::now().format("%Y-%m-%d").to_string();
    let tx = tx.clone();
    tokio::spawn(async move {
        let entry = gitlab_tracker_core::TimeEntryRequest {
            hours,
            activity_id: activity.id,
            comment,
            spent_on,
        };
        match provider.log_time(&ticket_id, entry).await {
            Ok(()) => {
                let _ = tx.send(AppEvent::TimeLogSubmitted { mr_id, ticket_id });
            }
            Err(e) => {
                let _ = tx.send(AppEvent::TimeLogFailed { error: e });
            }
        }
    });
}

/// Parses the input field and dispatches the matching change
/// (add/remove MR, add/remove branch).
async fn submit_input(
    app: &mut App,
    value: &str,
    api_semaphore: &Arc<Semaphore>,
    tx: &UnboundedSender<AppEvent>,
) {
    let value = value.trim().to_string();
    if value.is_empty() || app.read_only {
        // Demo: adding / removing MRs and branches is a mutation — ignore it.
        return;
    }

    if value.starts_with('-') {
        // Remove an MR (numeric) or a branch (text).
        let to_remove = value.trim_start_matches('-').to_string();
        if to_remove.chars().all(|c| c.is_ascii_digit()) {
            // Route through the event bus — apply_event handles the mutation,
            // recomputes the API call estimate, and persists state.
            let _ = tx.send(AppEvent::MrRemovedById(to_remove));
        } else {
            app.branches.retain(|b| b != &to_remove);
            // Branches live in projects.toml — persist there, not in tracker_state.json.
            save_branches_async(&app.branches, &app.base_url, &app.project_id).await;
        }
    } else if value.chars().all(|c| c.is_ascii_digit()) {
        // Add a new MR to track — route through the event bus so apply_event
        // handles the push, the fetch spawn, and the estimate recompute atomically.
        if !app.mrs.iter().any(|m| m.id == value) {
            let _ = tx.send(AppEvent::MrAdded(value.clone()));
        }
    } else if !app.branches.contains(&value) {
        // Add a new branch to track.
        app.branches.push(value.clone());
        // MRs already on it did not just arrive there (no toast, no arrival).
        app.just_added_branches.insert(value.clone());
        // Branches live in projects.toml — persist there, not in tracker_state.json.
        save_branches_async(&app.branches, &app.base_url, &app.project_id).await;

        // Every MR is read again for the new branch, even one being read: that
        // read did not look for it. Then the new branch is scanned.
        app.scans_due = !app.mrs.is_empty();
        let ctx = app.fetch_context();
        for mr in &mut app.mrs {
            let cached = mr.begin_fetch();
            app.pending_refresh_fetches.insert(mr.id.clone());
            spawn_mr_fetch(
                ctx.clone(),
                mr.id.clone(),
                cached,
                api_semaphore.clone(),
                tx.clone(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_manual_refresh_moves_the_sentinel_past_what_it_reads_again() {
        let mut app = crate::app::tests::test_app();
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let now = chrono::Utc::now();
        app.sentinel.since = now - chrono::TimeDelta::minutes(5);
        app.sentinel
            .deferred
            .insert("1".into(), crate::sentinel::Force::default());
        refresh(&mut app, &Arc::new(Semaphore::new(0)), &tx);
        assert!(app.sentinel.since >= now - crate::sentinel::OVERLAP);
        assert!(app.sentinel.deferred.is_empty());
    }
}
