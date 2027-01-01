mod actions;
mod app;
mod app_event;
mod branch_flow;
mod build_info;
#[cfg(feature = "gui")]
mod changelog;
mod cli;
mod columns_core;
mod config;
mod crash;
#[cfg(feature = "gui")]
mod critical_path;
mod days_off;
mod demo;
mod events;
mod filters_core;
#[cfg(feature = "gui")]
mod freeze;
#[cfg(feature = "gui")]
mod gitlab_detail;
#[cfg(feature = "gui")]
mod gui;
#[cfg(feature = "gui")]
mod holidays;
mod merged_range;
mod models;
#[cfg(feature = "gui")]
mod next_step;
mod notify;
#[cfg(feature = "gui")]
mod owners;
mod saved_views;
mod settings;
mod settings_core;
mod shortcuts_core;
mod status;
mod storage;
#[cfg(feature = "gui")]
mod team_calendar;
mod ui;
#[cfg(feature = "gui")]
mod update_check;
mod utils;

// The MR model and the GitLab client live in `gitlab-tracker-gitlab`, the
// local state in `gitlab-tracker-store`, the translation hook in
// `gitlab-tracker-core`: named here so `crate::gitlab::…`,
// `crate::i18n::…` and the like read the same everywhere.
use gitlab_tracker_core::i18n;
use gitlab_tracker_gitlab::{
    gitlab, gitlab_graphql, gitlab_signatures, sentinel, signatures, snooze,
};
use gitlab_tracker_store::state_db;

use anyhow::Context;
use app::{App, AppInit};
use clap::Parser;
use crossterm::event::{Event, EventStream, KeyEventKind};
use events::{handle_key_event, handle_mouse_event};
use futures::StreamExt;
use gitlab::MAX_CONCURRENT_REQUESTS;
use models::AppEvent;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;
use storage::{
    get_or_prompt_token, load_or_create_config_async, load_state_async,
    migrate_legacy_keyring_entry, save_state_async, ProjectEntry,
};
use tokio::sync::Semaphore;

/// Redraw interval while the loading spinner is animating.
const SPINNER_FRAME_INTERVAL: Duration = Duration::from_millis(50);

/// Converts a provider's raw `LabelColorMaps` (String pairs) into the ratatui-typed
/// `TrackerLabelColors` used by the Inspector renderer.
///
/// This is the only place in `gitlab-tracker` that bridges the provider contract
/// (colour-as-String, no ratatui dependency) with the UI layer (ratatui::Color).
/// Every future provider plugin follows the same path — no additional glue needed.
///
/// Compiled only when at least one tracker feature is enabled — the function is
/// unreachable in a vanilla build and would produce a dead-code warning otherwise.
// Extend to `#[cfg(any(feature = "redmine", feature = "jira"))]` when adding a new tracker.
#[cfg(feature = "redmine")]
fn build_tracker_colors(
    provider: &dyn gitlab_tracker_core::TrackerProvider,
) -> ui::tracker::TrackerLabelColors {
    use config::parse_color;
    use ui::tracker::TrackerLabelColors;

    let maps = provider.label_colors();

    let convert = |source: std::collections::HashMap<String, (String, String)>| {
        source
            .into_iter()
            .map(|(k, (bg, fg))| (k, (parse_color(&bg), parse_color(&fg))))
            .collect()
    };

    TrackerLabelColors {
        tracker_type: convert(maps.tracker_type),
        priority: convert(maps.priority),
    }
}

/// Initialises file-based logging (rolling daily, non-blocking).
///
/// Writes to `~/.config/gitlab-tracker/gitlab-tracker.log`.
/// Log level is controlled by the `RUST_LOG` env var (default: `warn`).
/// Returns the `WorkerGuard` that must be kept alive for the duration of the
/// program — dropping it flushes and closes the log file.
fn init_logging() -> Option<tracing_appender::non_blocking::WorkerGuard> {
    let log_dir = storage::get_save_dir()?;
    std::fs::create_dir_all(&log_dir).ok()?;

    let file_appender = tracing_appender::rolling::RollingFileAppender::builder()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix("gitlab-tracker")
        .filename_suffix("log")
        .max_log_files(10)
        .build(&log_dir)
        .ok()?;

    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .with_writer(non_blocking)
        .with_ansi(false)
        .init();

    Some(guard)
}

/// Resolves `refresh_interval_secs` from env var, config file, or default.
fn resolve_refresh_interval(config: &config::AppConfig) -> u64 {
    refresh_interval_from(
        std::env::var("GITLAB_REFRESH_INTERVAL_SECS")
            .ok()
            .as_deref(),
        config,
    )
}

/// `env_value` (`GITLAB_REFRESH_INTERVAL_SECS`, ignored when not a number) wins over
/// the config; 15 minutes when neither is set.
fn refresh_interval_from(env_value: Option<&str>, config: &config::AppConfig) -> u64 {
    env_value
        .and_then(|v| v.parse::<u64>().ok())
        .or(config.refresh_interval_secs)
        .unwrap_or(900)
}

/// Resolves `sentinel_interval_secs` from env var, config file, or default.
fn resolve_sentinel_interval(config: &config::AppConfig) -> u64 {
    sentinel_interval_from(
        std::env::var("GITLAB_SENTINEL_INTERVAL_SECS")
            .ok()
            .as_deref(),
        config,
    )
}

/// `env_value` (`GITLAB_SENTINEL_INTERVAL_SECS`, ignored when not a number) wins
/// over the config; 2 minutes when neither is set. `0` turns the sentinel off.
fn sentinel_interval_from(env_value: Option<&str>, config: &config::AppConfig) -> u64 {
    env_value
        .and_then(|v| v.parse::<u64>().ok())
        .or(config.sentinel_interval_secs)
        .unwrap_or(config::DEFAULT_SENTINEL_INTERVAL_SECS)
}

/// Applies project-scoped overrides from `projects.toml` onto the global `AppConfig`.
///
/// Priority: `projects.toml` entry > `config.json` value > compiled-in default
/// (`GITLAB_TRACKER_*` variables are applied on top afterwards).
/// Only fields explicitly set in the `ProjectEntry` override the config — `None`
/// means "use whatever config.json / the default says".
fn apply_project_overrides(config: &mut config::AppConfig, project: &ProjectEntry) {
    if let Some(branches) = &project.default_branches {
        config.default_branches = branches.clone();
    }
    if let Some(prefixes) = &project.table_label_prefixes {
        config.table_label_prefixes = prefixes.clone();
    }
    if let Some(profile) = &project.complexity_profile {
        config.complexity_profile = profile.clone();
    }
    if let Some(secs) = project.refresh_interval_secs {
        config.refresh_interval_secs = Some(secs);
    }
    if let Some(secs) = project.sentinel_interval_secs {
        config.sentinel_interval_secs = Some(secs);
    }
    if let Some(days) = project.activity_stale_days {
        config.activity_stale_days = days;
    }
    if let Some(days) = project.activity_recent_days {
        config.activity_recent_days = days;
    }
    if let Some(hours) = project.review_reminder_hours {
        config.review_reminder_hours = hours;
    }
    if let Some(patterns) = &project.hotfix_branches {
        config.hotfix_branches = patterns.clone();
    }
    if let Some(tickets) = project.release_note_tickets {
        config.release_note_tickets = tickets;
    }
    if let Some(on) = project.gitlab_status_absences {
        config.gitlab_status_absences = on;
    }
    if let Some(on) = project.use_absences {
        config.use_absences = on;
    }
    if let Some(words) = &project.away_words {
        config.away_words = words.clone();
    }
    if let Some(place) = &project.public_holidays {
        config.public_holidays = place.clone();
    }
    if let Some(periods) = &project.freeze_periods {
        config.freeze_periods = periods.clone();
    }
    if let Some(show_cockpit) = project.show_cockpit {
        config.show_cockpit = show_cockpit;
    }
    if let Some(hide_merged) = project.hide_merged {
        config.hide_merged = hide_merged;
    }
    if let Some(thresholds) = &project.cockpit_thresholds {
        config.cockpit_thresholds = thresholds.clone();
    }
    if let Some(cols) = &project.visible_columns {
        config.visible_columns = cols.clone();
    }
    if let Some(colors) = &project.label_colors {
        config.label_colors = colors.clone();
    }
    // Propagate the per-project GitLab username — drives the "Assigned to me" and
    // "Reviewer: me" filter visibility in the picker popup.
    config.gitlab_username = project.gitlab_username.clone();
    config.signed_commits = project
        .signed_commits
        .as_ref()
        .and_then(crate::storage::SignedCommitsConfig::policy);
}

/// Long-lived values shared by every project session.
#[derive(Clone)]
struct Shared {
    palette: crate::ui::theme::Palette,
    #[cfg(feature = "stats")]
    stats_db: Option<Arc<gitlab_tracker_stats::SqliteStatsDb>>,
}

/// Everything bound to one loaded project: switching project builds a new one.
/// The fresh channel drops the events of the previous project's in-flight tasks
/// (their `tx.send` fails once the old receiver is gone).
struct Session {
    app: App,
    tx: tokio::sync::mpsc::UnboundedSender<AppEvent>,
    rx: tokio::sync::mpsc::UnboundedReceiver<AppEvent>,
    api_semaphore: Arc<Semaphore>,
    last_known_branches: HashMap<String, HashSet<String>>,
}

/// Loads `project` on top of `global_config` (config.json + defaults): settings,
/// token (keyring or prompt — the terminal must be in cooked mode), tracker,
/// saved state, then spawns the startup fetches and the tick timer.
/// The window's error for `main`: eframe's is not `Send`, which `anyhow` needs,
/// so its message is taken here, at the very end.
#[cfg(feature = "gui")]
fn window_failed(error: gui::WindowError) -> anyhow::Error {
    error.report();
    anyhow::anyhow!("{error}")
}

/// Why a project's session could not be set up (the window shows it on the tab).
#[derive(Debug, thiserror::Error)]
pub(crate) enum SessionError {
    #[error("GitLab token lookup task failed: {0}")]
    TokenTask(tokio::task::JoinError),
    #[error("A GitLab Personal Access Token is required (GITLAB_TOKEN, OS keyring or prompt)")]
    NoToken,
    #[cfg(feature = "redmine")]
    #[error("Redmine setup task failed: {0}")]
    TrackerTask(tokio::task::JoinError),
}

async fn build_session(
    global_config: &config::AppConfig,
    project: ProjectEntry,
    shared: &Shared,
) -> Result<Session, SessionError> {
    let mut config = global_config.clone();
    apply_project_overrides(&mut config, &project);
    // GITLAB_TRACKER_* variables win over projects.toml too.
    let config = storage::apply_env_overrides(config);

    let project_settings = project.clone();

    // Extract tracked_branches before moving project fields.
    let project_tracked_branches = project.tracked_branches.clone();
    // Extract stats settings before the project fields are partially moved below.
    #[cfg(feature = "stats")]
    let stats_retention_days = project
        .stats
        .as_ref()
        .and_then(|s| s.retention_days)
        .unwrap_or(gitlab_tracker_stats::settings::DEFAULT_RETENTION_DAYS);
    #[cfg(feature = "stats")]
    let stats_sprint_weeks = project
        .stats
        .as_ref()
        .and_then(|s| s.sprint_weeks)
        .unwrap_or(gitlab_tracker_stats::settings::DEFAULT_SPRINT_WEEKS);
    // Discovery lives at the project level — independent of the stats feature.
    // Any reviewer can opt in to automatic MR population without enabling analytics.
    let discover_new_mrs = project.discover_new_mrs.unwrap_or(false);
    let base_url = project.gitlab_url;
    let project_name = project.name.clone();
    let project_id = project.project_id;
    let refresh_interval_secs = resolve_refresh_interval(&config);
    let sentinel_interval_secs = resolve_sentinel_interval(&config);

    // Keyring (D-Bus) and prompt (stdin) calls block: run them off the async runtime.
    // 1. One-time silent migration: move any token stored under legacy keyring keys
    //    (service rename + flat account → per-instance URL account) to the current
    //    multi-tenant key, then delete orphaned legacy entries.
    // 2. `get_or_prompt_token` returns a `Zeroizing<String>` that wipes the secret
    //    from memory when dropped. It is shared as-is (behind an `Arc`) by the app
    //    and every fetch, so no plain-`String` copy of the token is ever made.
    let token_url = base_url.clone();
    let token = tokio::task::spawn_blocking(move || {
        migrate_legacy_keyring_entry(&token_url);
        get_or_prompt_token(&token_url)
    })
    .await
    .map_err(SessionError::TokenTask)?
    .ok_or(SessionError::NoToken)?;
    let token = Arc::new(token);

    // ── Optional tracker integration ──────────────────────────────────────────
    // The tracker config lives inside the active `ProjectEntry` under the generic
    // `[project.tracker]` key. The `provider` field selects the plugin at runtime;
    // all provider-specific fields are forwarded via `extra: toml::Table`.
    //
    // This block maps a provider name to a concrete plugin crate (with its twin in
    // `cli.rs`); the plugin owns its setup (`RedmineProvider::from_tracker_section`).
    // Adding a provider (Jira, Linear, …) means one branch here and a new
    // feature-gated crate.
    #[cfg(feature = "redmine")]
    let redmine_provider: Option<(app::TrackerHandle, app::TicketTransitionHandle)> = {
        use std::sync::Arc;

        // Extract the generic tracker config from the active project entry.
        // If absent or pointing to a different provider, the Redmine integration
        // stays inactive without any error.
        let tracker_cfg = project
            .tracker
            .as_ref()
            .filter(|t| t.provider.eq_ignore_ascii_case("redmine"));

        match tracker_cfg {
            None => {
                // No [project.tracker] section configured — integration is opt-in,
                // so we stay silent and inactive. The user enables Redmine by adding
                // the section manually to projects.toml (or via a future setup command).
                // We never prompt here to avoid asking on every startup.
                tracing::info!("No [project.tracker] section found — tracker integration disabled");
                None
            }
            Some(cfg) => {
                // Token resolution may hit the keyring and a prompt: off the runtime.
                let (url, extra) = (cfg.url.clone(), cfg.extra.clone());
                let setup = tokio::task::spawn_blocking(move || {
                    gitlab_tracker_redmine::RedmineProvider::from_tracker_section(&url, extra)
                })
                .await
                .map_err(SessionError::TrackerTask)?;
                match setup {
                    Ok(provider) => {
                        let provider = Arc::new(provider);
                        Some((
                            Arc::clone(&provider) as Arc<dyn gitlab_tracker_core::TrackerProvider>,
                            provider as Arc<dyn gitlab_tracker_core::TicketTransitionProvider>,
                        ))
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "Redmine integration disabled");
                        None
                    }
                }
            }
        }
    };

    let (
        saved_mrs,
        migrated_branches,
        last_known_branches,
        saved_discovery_started_at,
        dismissed_mr_ids,
    ) = load_state_async(&base_url, &project_id).await;

    let mut app = App::new(AppInit {
        token,
        project_id: project_id.clone(),
        base_url: base_url.clone(),
        project_name,
        refresh_interval_secs,
        sentinel_interval_secs,
        config,
        theme: shared.palette,
        project_settings,
    });
    if let Some(notice) = crash::notice() {
        app.flash(notice, true);
    }

    // Branch resolution priority:
    //   1. tracked_branches in projects.toml (canonical source after migration)
    //   2. branches from tracker_state.json (legacy — one-shot migration done in load_state_async)
    //   3. default_branches from config (first run)
    app.branches = if let Some(ref tb) = project_tracked_branches {
        if tb.is_empty() {
            app.config.default_branches.clone()
        } else {
            tb.clone()
        }
    } else if !migrated_branches.is_empty() {
        migrated_branches
    } else {
        app.config.default_branches.clone()
    };

    // Inject the discovery flag unconditionally — independent of the stats feature.
    app.discovery_enabled = discover_new_mrs;
    // Restore the discovery anchor timestamp from the state file so newly created
    // MRs are filtered correctly across restarts.
    app.discovery_started_at = saved_discovery_started_at;
    // Restore manually dismissed MRs so discovery does not re-add them after restart.
    app.dismissed_mr_ids = dismissed_mr_ids;
    // The tickets chosen by hand over the detected ones.
    app.ticket_choices = crate::storage::load_ticket_choices_async(&base_url, &project_id).await;
    app.visits = crate::storage::load_visits_async(&base_url, &project_id).await;

    let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<AppEvent>();
    // One limit per GitLab instance, shared by every project (tab) open on it.
    let api_semaphore =
        gitlab_tracker_core::pacing::permits(&app.base_url, MAX_CONCURRENT_REQUESTS);

    // Inject the tracker provider and derive colour maps from it.
    // Each provider owns its config and exposes `label_colors()` — main.rs only
    // converts the raw (String, String) pairs to ratatui::Color via `parse_color`.
    // This block is generic: any future provider (Jira, Linear, …) gets wired here
    // under its own feature flag without touching the logic below.
    #[cfg(feature = "redmine")]
    if let Some((provider, transitioner)) = redmine_provider {
        app.tracker_colors = build_tracker_colors(provider.as_ref());
        app.tracker = Some(provider);
        app.ticket_transitioner = Some(transitioner);
    }

    // The tickets the tracker could not give, under a day ago: the MRs naming
    // them fall back at once, without asking it again.
    if let Some(tracker) = app.tracker.as_ref().map(|t| t.name().to_string()) {
        let misses = storage::load_ticket_misses_async(&base_url, &project_id, &tracker).await;
        app.restore_ticket_misses(misses, chrono::Utc::now());
    }

    #[cfg(feature = "stats")]
    {
        app.stats_db = shared.stats_db.clone();
        app.stats_view.sprint_weeks = stats_sprint_weeks;
    }

    // Restore previously tracked MRs from disk, spawning background fetches as needed.
    app.restore_from_saved(saved_mrs, api_semaphore.clone(), tx.clone());

    // Runs after `restore_from_saved` so the backfill reads the same `TrackedMr`s as
    // the live recorder (`TrackedMr::stats_snapshot`). No `MrLoaded` has been applied
    // yet — the event loop has not started — so these are exactly the persisted MRs.
    #[cfg(feature = "stats")]
    if let Some(db) = app.stats_db.clone() {
        // ── Stats backfill from the restored MRs ──────────────────────────────────
        // On first run (or after a gap), seed the DB with the MRs
        // already persisted on disk so stats are immediately useful
        // without waiting for live merge/close events.
        //
        // Merged/closed MRs → OnMerge / OnClose, open MRs → OnRefresh. Each snapshot
        // is dated by `MrStatsSnapshot::event_recorded_at` (real merge / close time,
        // or now), exactly like the live recorder, so all upserts are idempotent.
        {
            use crate::models::GitlabMrState;
            use gitlab_tracker_stats::snapshot::SnapshotTrigger;

            let backfill: Vec<_> = app
                .mrs
                .iter()
                .map(|mr| {
                    let trigger = match &mr.state {
                        GitlabMrState::Merged => SnapshotTrigger::OnMerge,
                        GitlabMrState::Closed => SnapshotTrigger::OnClose,
                        GitlabMrState::Opened => SnapshotTrigger::OnRefresh,
                    };
                    mr.stats_snapshot(trigger, &project_id, &app.config.complexity_profile)
                })
                .collect();
            // Written before the repair modifies anything (only when it has to).
            let backup_path = storage::get_save_dir()
                .map(|d| d.join("stats.db.bak"))
                .and_then(|p| p.to_str().map(str::to_string));

            // Purge, repair and backfill run in the background so the UI shows up
            // immediately; the report is refreshed once they are done
            // (StatsSnapshotRecorded → next Tick).
            let db = Arc::clone(&db);
            let project_id = project_id.clone();
            let tx = tx.clone();
            tokio::spawn(async move {
                db.startup_maintenance(
                    &project_id,
                    stats_retention_days,
                    backup_path.as_deref(),
                    &backfill,
                )
                .await;
                let _ = tx.send(AppEvent::StatsSnapshotRecorded);
            });
        }
    }

    // Warm the shared stats report on startup so cockpit release data is reconciled
    // before the user opens the fullscreen stats overlay.
    #[cfg(feature = "stats")]
    crate::ui::stats::trigger_background_stats_refresh(&mut app, &tx);

    // Fetch active milestones on startup so the autocomplete is ready immediately.
    gitlab::spawn_milestones_fetch(app.fetch_context(), tx.clone());

    // Fetch project label colours on startup so chip badges reflect GitLab colours
    // for labels not overridden in config.json.
    gitlab::spawn_gitlab_labels_fetch(app.fetch_context(), tx.clone());

    // Spawn the 1-second tick timer that drives the refresh countdown.
    let tx_timer = tx.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(1));
        loop {
            interval.tick().await;
            // Stops once the session's receiver is gone (project switch).
            if tx_timer.send(AppEvent::Tick).is_err() {
                break;
            }
        }
    });

    Ok(Session {
        app,
        tx,
        rx,
        api_semaphore,
        last_known_branches,
    })
}

/// `checklist` subcommand: loads the project like the TUI does, waits for every
/// MR fetch and branch scan, then prints the Markdown checklist on stdout.
/// Read-only: no state file, stats snapshot or tracker status transition is written.
async fn run_checklist(
    global_config: &config::AppConfig,
    project: ProjectEntry,
    milestone: Option<&str>,
    absent_from: Option<&str>,
) -> anyhow::Result<()> {
    let shared = Shared {
        palette: ui::theme::Palette::for_mode(ui::theme::ThemeMode::Dark),
        #[cfg(feature = "stats")]
        stats_db: None,
    };
    let Session {
        mut app,
        tx,
        mut rx,
        api_semaphore,
        mut last_known_branches,
    } = build_session(global_config, project, &shared).await?;
    app.tracker = None;
    app.ticket_transitioner = None;
    app.config.hide_merged = false;

    if let Some(branch) = absent_from {
        if !app.branches.iter().any(|b| b.eq_ignore_ascii_case(branch)) {
            anyhow::bail!(
                "branch '{branch}' is not tracked (tracked: {})",
                app.branches.join(", ")
            );
        }
        let index = app
            .filter_defs
            .iter()
            .position(|d| d.id == "absent_from_branch")
            .context("the absent_from_branch filter is not registered")?;
        app.active_filter = app::ActiveFilter {
            index,
            query: branch.to_string(),
        };
    }

    if let Some(title) = milestone {
        let ids = gitlab::fetch_milestone_mr_ids(&app.fetch_context(), title).await;
        if ids.is_empty() {
            anyhow::bail!("no MR found for milestone '{title}'");
        }
        app.mrs.retain(|mr| ids.contains(&mr.id));
        let event = AppEvent::MilestoneMrsLoaded {
            milestone_title: title.to_string(),
            mr_ids: ids,
        };
        app.apply_event(event, api_semaphore.clone(), &tx, &mut last_known_branches);
    }

    // Every MR first, then the branch scans their branch status calls for.
    let mut scans_spawned = false;
    loop {
        let loading = !app.pending_initial_fetches.is_empty()
            || !app.pending_refresh_fetches.is_empty()
            || app
                .mrs
                .iter()
                .any(|mr| mr.status == models::MrStatus::Loading);
        if !loading && !scans_spawned {
            app.spawn_branch_scans(&api_semaphore, &tx);
            scans_spawned = true;
        }
        if scans_spawned && app.pending_branch_scans == 0 {
            break;
        }
        let event = rx.recv().await.context("event channel closed")?;
        // Ticks would start refresh cycles: this run is a single snapshot.
        if !matches!(event, AppEvent::Tick) {
            app.apply_event(event, api_semaphore.clone(), &tx, &mut last_known_branches);
        }
    }

    print!("{}", app.markdown_checklist());
    Ok(())
}

/// Opens the stats database shared by every project (rows are keyed by project id);
/// `None` disables stats when it cannot be opened.
#[cfg(feature = "stats")]
async fn open_stats_db() -> Option<Arc<gitlab_tracker_stats::SqliteStatsDb>> {
    // sqlx SqliteConnectOptions accepts either a plain path or a `sqlite:<path>` URI.
    // We pass the plain absolute path — `create_if_missing(true)` handles file creation.
    let path = storage::get_save_dir()
        .map(|d| d.join(gitlab_tracker_stats::db::DB_FILE))
        .and_then(|p| p.to_str().map(|s| s.to_string()))?;
    match gitlab_tracker_stats::SqliteStatsDb::open(&path).await {
        Ok(db) => Some(Arc::new(db)),
        Err(e) => {
            tracing::warn!(error = %e, path, "Failed to open stats DB — stats disabled");
            None
        }
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args = cli::Args::parse();
    #[cfg(feature = "gui")]
    let args = cli::window_without_terminal(args);
    #[cfg(all(feature = "gui", windows))]
    if matches!(args.command, Some(cli::Command::Gui)) {
        cli::release_own_console();
    }

    crash::install();

    // Load .env before anything else so that all std::env::var() calls below
    // (including inside load_or_create_config_async) already see the env vars.
    // Only the one in the config directory: a `.env` in the current directory (or a
    // parent, as `dotenvy::dotenv()` searches) could come with a cloned repository
    // and point GITLAB_URL / REDMINE_URL at a server that would receive the token.
    if let Some(config_dir) = storage::get_save_dir() {
        storage::restrict_to_owner(&config_dir);
        let _ = dotenvy::from_path(config_dir.join(".env"));
    }

    // Initialise logging right after .env (which may set RUST_LOG) so that config
    // loading, project resolution and tracker wiring below are logged too.
    // The guard must stay alive for the duration of the program.
    let _log_guard = init_logging();

    let global_config = load_or_create_config_async().await;

    if args.demo {
        #[cfg(feature = "gui")]
        if matches!(args.command, Some(cli::Command::Gui)) {
            return gui::run_demo(global_config).await.map_err(window_failed);
        }
        return demo::run_demo_mode(global_config).await;
    }

    // The window asks for the first project itself, rather than the terminal,
    // then how its MRs come in.
    #[cfg(feature = "gui")]
    let mut track_open_mrs = false;
    #[cfg(feature = "gui")]
    if matches!(args.command, Some(cli::Command::Gui))
        && args.project.is_none()
        && storage::needs_first_project().await
    {
        let end = gui::first_run().await.map_err(window_failed)?;
        if !end.saved {
            return Ok(());
        }
        track_open_mrs = end.track_open_mrs;
    }

    // Resolve the selected project from CLI flags, projects.toml, env vars, or prompt.
    let project = cli::resolve_project(&args).await;
    if let Some(cli::Command::Checklist {
        milestone,
        absent_from,
    }) = &args.command
    {
        return run_checklist(
            &global_config,
            project,
            milestone.as_deref(),
            absent_from.as_deref(),
        )
        .await;
    }
    #[cfg(feature = "gui")]
    if matches!(args.command, Some(cli::Command::Gui)) {
        return gui::run(global_config, project, track_open_mrs)
            .await
            .map_err(window_failed);
    }
    if cli::run_command(args.command.as_ref(), &project, args.project.is_some()).await? {
        return Ok(());
    }

    // Detect the terminal colour scheme BEFORE ratatui::init() takes ownership of
    // the terminal (raw mode). terminal-colorsaurus sends an OSC 11 query and reads
    // back the background colour; it must run while the terminal is still in cooked
    // mode. Falls back to Dark when the terminal does not respond (TTY, tmux, etc.).
    let theme_mode = {
        use terminal_colorsaurus::{theme_mode, QueryOptions};
        match theme_mode(QueryOptions::default()) {
            Ok(terminal_colorsaurus::ThemeMode::Light) => crate::ui::theme::ThemeMode::Light,
            _ => crate::ui::theme::ThemeMode::Dark,
        }
    };
    let palette = crate::ui::theme::Palette::for_mode(theme_mode);
    crate::ui::theme::set_light(matches!(theme_mode, crate::ui::theme::ThemeMode::Light));
    tracing::info!(mode = ?theme_mode, "Terminal theme detected");

    // One stats file for every project, opened before the first session so its
    // very first MrLoaded events can record snapshots.
    #[cfg(feature = "stats")]
    let stats_db = open_stats_db().await;
    let shared = Shared {
        palette,
        #[cfg(feature = "stats")]
        stats_db,
    };

    // Built before ratatui::init(): the token lookup may prompt on stdin.
    let Session {
        mut app,
        mut tx,
        mut rx,
        mut api_semaphore,
        mut last_known_branches,
    } = build_session(&global_config, project, &shared).await?;

    // Enable mouse capture so we can detect hover and scroll events per pane.
    crossterm::execute!(std::io::stdout(), crossterm::event::EnableMouseCapture)
        .context("Failed to enable mouse capture")?;

    let mut terminal = ratatui::init();
    let _terminal_guard = crate::utils::TerminalGuard;

    // ── Main event loop ───────────────────────────────────────────────────────
    // The loop sleeps until terminal input, an async event, or (only while the
    // loading spinner is visible) the next spinner frame — no fixed-rate polling.
    // It redraws only when something changed, so an idle tracker costs ~0 CPU.
    let mut dirty = true;
    let mut last_title = String::new();
    let mut terminal_events = EventStream::new();
    let mut pending_event: Option<AppEvent> = None;
    loop {
        // Drain all pending async events before rendering. State is persisted and
        // the MR list re-sorted once per drain rather than once per event: at
        // startup N `MrLoaded` events would otherwise mean N full JSON rewrites.
        let mut needs_save = false;
        app.release_kept();
        let selected = app.selected_id();
        while let Some(event) = pending_event.take().or_else(|| rx.try_recv().ok()) {
            dirty = true;
            needs_save |=
                app.apply_event(event, api_semaphore.clone(), &tx, &mut last_known_branches);
        }
        app.flush_pending_sort();
        app.keep_selection(selected);
        app.ensure_time_entries(&tx);
        if needs_save {
            save_state_async(
                &app.mrs,
                &last_known_branches,
                app.discovery_started_at.as_deref(),
                &app.dismissed_mr_ids,
                &app.base_url,
                &app.project_id,
                app.ticket_misses(),
            )
            .await;
        }

        let spinner_visible =
            !app.pending_initial_fetches.is_empty() || !app.pending_refresh_fetches.is_empty();
        if dirty || spinner_visible {
            // Update the terminal window title with live stats (OSC 0), only when
            // it actually changes.
            let mode_label = match app.input_mode {
                app::InputMode::Editing => "✏️  Editing",
                app::InputMode::ColumnPicker => "⚙️  Columns",
                app::InputMode::Settings => "⚙️  Settings",
                app::InputMode::FilterPicker => "🔍 Filter",
                app::InputMode::LogTime => "⏱️  Log Time",
                app::InputMode::Help => "❓ Help",
                app::InputMode::ProjectPicker => "📁 Projects",
                app::InputMode::TicketPicker => "📌 Ticket",
                app::InputMode::Normal => "Normal",
                #[cfg(feature = "stats")]
                app::InputMode::Stats => "📊 Stats",
            };
            let filter_label = app.active_filter.label(&app.filter_defs);
            let window_title = format!(
                "GitLab Tracker │ {} MRs │ {} │ {}",
                app.mrs.len(),
                mode_label,
                filter_label,
            );
            if window_title != last_title {
                crossterm::execute!(
                    std::io::stdout(),
                    crossterm::terminal::SetTitle(&window_title)
                )
                .context("Failed to set the terminal title")?;
                last_title = window_title;
            }

            terminal
                .draw(|f| ui::render_ui(f, &mut app))
                .context("Failed to draw the terminal")?;
            dirty = false;
        }

        tokio::select! {
            input = terminal_events.next() => {
                // `None`: the terminal input stream is closed — nothing left to drive the UI.
                let Some(input) = input else { break };
                dirty = true;
                match input.context("Failed to read terminal input")? {
                    Event::Mouse(mouse) => {
                        handle_mouse_event(mouse, &mut app);
                    }
                    Event::Key(key) if key.kind == KeyEventKind::Press => {
                        let quit = handle_key_event(
                            key,
                            &mut app,
                            &api_semaphore,
                            &tx,
                            &mut last_known_branches,
                        )
                        .await;
                        if quit {
                            break;
                        }
                        if let Some(next) = app.switch_to.take() {
                            save_state_async(
                                &app.mrs,
                                &last_known_branches,
                                app.discovery_started_at.as_deref(),
                                &app.dismissed_mr_ids,
                                &app.base_url,
                                &app.project_id,
                                app.ticket_misses(),
                            )
                            .await;
                            // Leave raw mode while loading: the token lookup may prompt.
                            // The input stream is replaced first so it cannot read stdin.
                            terminal_events = EventStream::new();
                            utils::restore_terminal();
                            let built = build_session(&global_config, next, &shared).await;
                            crossterm::execute!(
                                std::io::stdout(),
                                crossterm::event::EnableMouseCapture
                            )
                            .context("Failed to enable mouse capture")?;
                            terminal = ratatui::init();
                            match built {
                                Ok(session) => {
                                    app = session.app;
                                    // The next launch opens the project picked here.
                                    storage::set_active_project_async(
                                        &app.base_url,
                                        &app.project_id,
                                    )
                                    .await;
                                    let name = app.project_name.clone();
                                    app.flash(
                                        format!(
                                            "✔ Switched to {}",
                                            name.as_deref().unwrap_or(&app.project_id)
                                        ),
                                        false,
                                    );
                                    tx = session.tx;
                                    rx = session.rx;
                                    api_semaphore = session.api_semaphore;
                                    last_known_branches = session.last_known_branches;
                                    pending_event = None;
                                }
                                Err(e) => {
                                    tracing::warn!(
                                        error = %e,
                                        "Project switch failed — staying on the current project"
                                    );
                                    app.flash(format!("✘ Project switch failed: {e:#}"), true);
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            // `main` keeps a sender alive, so `recv` never yields `None` here.
            Some(event) = rx.recv() => pending_event = Some(event),
            () = tokio::time::sleep(SPINNER_FRAME_INTERVAL), if spinner_visible => {}
        }
    }

    // `_terminal_guard` disables mouse capture and restores the terminal on drop.
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use config::AppConfig;

    #[test]
    fn refresh_interval_env_beats_config_beats_default() {
        let unset = AppConfig {
            refresh_interval_secs: None,
            ..AppConfig::default()
        };
        let configured = AppConfig {
            refresh_interval_secs: Some(300),
            ..AppConfig::default()
        };
        assert_eq!(refresh_interval_from(None, &unset), 900);
        assert_eq!(refresh_interval_from(None, &configured), 300);
        assert_eq!(refresh_interval_from(Some("60"), &configured), 60);
        // Not a number: ignored rather than fatal.
        assert_eq!(refresh_interval_from(Some("5m"), &configured), 300);
        assert_eq!(refresh_interval_from(Some(""), &unset), 900);
    }

    #[test]
    fn sentinel_interval_env_beats_config_beats_default() {
        let unset = AppConfig {
            sentinel_interval_secs: None,
            ..AppConfig::default()
        };
        let off = AppConfig {
            sentinel_interval_secs: Some(0),
            ..AppConfig::default()
        };
        assert_eq!(sentinel_interval_from(None, &unset), 120);
        assert_eq!(sentinel_interval_from(None, &off), 0);
        assert_eq!(sentinel_interval_from(Some("60"), &off), 60);
        assert_eq!(sentinel_interval_from(Some("2m"), &off), 0);
    }

    #[test]
    fn project_overrides_replace_only_the_fields_the_entry_sets() {
        let base = AppConfig {
            default_branches: vec!["main".into()],
            activity_stale_days: 7,
            activity_recent_days: 2,
            refresh_interval_secs: Some(900),
            show_cockpit: true,
            hide_merged: false,
            gitlab_username: Some("stale".into()),
            ..AppConfig::default()
        };

        // An entry with nothing set keeps config.json / the defaults…
        let mut config = base.clone();
        apply_project_overrides(&mut config, &ProjectEntry::default());
        assert_eq!(config.default_branches, ["main"]);
        assert_eq!(config.activity_stale_days, 7);
        assert_eq!(config.refresh_interval_secs, Some(900));
        assert!(config.show_cockpit && !config.hide_merged);
        // …except the username, which is per project: never inherited.
        assert_eq!(config.gitlab_username, None);

        let project = ProjectEntry {
            default_branches: Some(vec!["develop".into(), "prod".into()]),
            table_label_prefixes: Some(vec!["deploy::".into()]),
            refresh_interval_secs: Some(120),
            sentinel_interval_secs: Some(60),
            activity_stale_days: Some(21),
            review_reminder_hours: Some(0),
            show_cockpit: Some(false),
            hide_merged: Some(true),
            gitlab_username: Some("jdoe".into()),
            ..ProjectEntry::default()
        };
        let mut config = base.clone();
        apply_project_overrides(&mut config, &project);
        assert_eq!(config.default_branches, ["develop", "prod"]);
        assert_eq!(config.table_label_prefixes, ["deploy::"]);
        assert_eq!(config.refresh_interval_secs, Some(120));
        assert_eq!(config.sentinel_interval_secs, Some(60));
        assert_eq!(config.activity_stale_days, 21);
        assert_eq!(config.activity_recent_days, 2, "not set by the entry");
        assert_eq!(config.review_reminder_hours, 0);
        assert!(!config.show_cockpit && config.hide_merged);
        assert_eq!(config.gitlab_username.as_deref(), Some("jdoe"));
    }
}
