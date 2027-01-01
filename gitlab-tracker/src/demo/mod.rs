//! The demo (`--demo`): two projects of a parcel-delivery company, read-only,
//! with no token, no network and no disk writes.
//!
//! Each project is written as what happened to it ([`orbit_api`],
//! [`orbit_mobile`]): its MRs as GitLab records them (opened, pushed, reviewed,
//! approved, merged…), its promotions, copies and deployments. [`engine`] plays
//! that history back once, and everything the app shows is read from it: the
//! list, the branches, the pipelines and their logs, the MR pages, the
//! deployments, the stats, the tickets. So the pages agree with each other,
//! and the dates follow the day the demo runs.

#![cfg_attr(
    not(feature = "gui"),
    allow(dead_code, reason = "the window reads the rest of the history")
)]

mod clock;
mod engine;
#[cfg(feature = "gui")]
mod gitlab;
#[cfg(feature = "gui")]
mod logs;
mod model;
pub mod orbit_api;
pub mod orbit_mobile;
#[cfg(feature = "stats")]
mod stats;
pub(crate) mod tracker;

pub(crate) use tracker::DemoTracker;

use crate::app::{App, AppInit};
use crate::config::{AppConfig, VisibleColumns};
use crate::events::{handle_key_event, handle_mouse_event};
use crate::models::{AppEvent, GitLabMilestone};
use crate::ui;
use crossterm::event::{self, Event, KeyEventKind};
use engine::World;
use std::sync::OnceLock;
use std::time::Duration;

const GITLAB_URL: &str = "https://gitlab.orbit-logistics.dev";

/// The two projects, played once.
fn worlds() -> &'static [World] {
    static WORLDS: OnceLock<Vec<World>> = OnceLock::new();
    WORLDS.get_or_init(|| {
        vec![
            World::build(orbit_api::spec()),
            World::build(orbit_mobile::spec()),
        ]
    })
}

fn world(project_id: &str) -> Option<&'static World> {
    worlds().iter().find(|w| w.spec.id == project_id)
}

/// The world and index of an MR, by its URL.
fn find(web_url: &str) -> Option<(&'static World, usize)> {
    worlds().iter().find_map(|w| {
        w.mrs
            .iter()
            .position(|mr| w.web_url(&mr.iid) == web_url)
            .map(|i| (w, i))
    })
}

/// The iid the demo gave to the MR named `key` (tests).
#[cfg(test)]
pub fn iid(key: &str) -> String {
    worlds()
        .iter()
        .find_map(|w| w.mr(key).map(|i| w.mrs[i].iid.clone()))
        .unwrap_or_else(|| panic!("no demo MR {key}"))
}

/// The main project: the back end, with the stats.
pub async fn demo_app(config: AppConfig) -> App {
    app_for(&worlds()[0], config, 1_904_000).await
}

/// The second project, in a tab of its own: the Android app.
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub async fn mobile_app(config: AppConfig) -> App {
    app_for(&worlds()[1], config, 1_917_500).await
}

/// Where the demo's team takes its public holidays from.
const DEMO_HOLIDAYS: &str = "fr";

async fn app_for(world: &'static World, config: AppConfig, first_time_entry: u64) -> App {
    let spec = &world.spec;
    let config = AppConfig {
        visible_columns: {
            let mut columns = VisibleColumns::default();
            columns.set_visible("activity", true);
            columns.set_visible("milestone", true);
            columns.set_visible("notes", true);
            columns
        },
        gitlab_username: Some(orbit_api::ME.into()),
        complexity_profile: spec.profile.clone(),
        // The demo's team signs its commits: the check shows what it reports.
        signed_commits: Some(crate::signatures::Policy::default()),
        // The draft release notes name each MR's ticket, as a team on a
        // tracker would set it.
        release_note_tickets: true,
        freeze_periods: spec.freeze_setting.unwrap_or_default().into(),
        // The team works from France, whatever the machine's region: the
        // Availability page shows the same holidays everywhere.
        public_holidays: DEMO_HOLIDAYS.into(),
        ..config
    };
    let project = crate::storage::ProjectEntry {
        name: Some(spec.name.into()),
        gitlab_url: GITLAB_URL.into(),
        project_id: spec.id.into(),
        active: true,
        tracked_branches: Some(spec.branches.iter().map(|b| b.to_string()).collect()),
        branch_flow: spec.flow.clone(),
        complexity_profile: Some(spec.profile.clone()),
        refresh_interval_secs: Some(900),
        activity_stale_days: Some(7),
        activity_recent_days: Some(2),
        show_cockpit: Some(true),
        gitlab_username: Some(orbit_api::ME.into()),
        release_note_tickets: Some(true),
        freeze_periods: spec.freeze_setting.map(String::from),
        public_holidays: Some(DEMO_HOLIDAYS.into()),
        signed_commits: Some(crate::storage::SignedCommitsConfig {
            enforce: true,
            ..Default::default()
        }),
        views: demo_views(spec.id == worlds()[0].spec.id),
        ..Default::default()
    };
    let mut app = App::new(AppInit {
        token: std::sync::Arc::new("demo-token".to_string().into()),
        project_id: spec.id.into(),
        base_url: GITLAB_URL.into(),
        project_name: Some(spec.name.into()),
        refresh_interval_secs: 900,
        sentinel_interval_secs: crate::config::DEFAULT_SENTINEL_INTERVAL_SECS,
        config,
        // The demo always uses the dark palette: no terminal query needed.
        theme: crate::ui::theme::Palette::for_mode(crate::ui::theme::ThemeMode::Dark),
        project_settings: project,
    });

    let tickets = tracker::Tickets::new(spec.tickets.clone());
    app.branches = spec.branches.iter().map(|b| b.to_string()).collect();
    app.mrs = (0..world.mrs.len())
        .map(|i| world.tracked_mr(i, &tickets))
        .collect();
    app.branch_arrivals = world.branch_arrivals();
    app.branch_commits = world.branch_commits();
    app.milestones = spec
        .milestones
        .iter()
        .map(|m| GitLabMilestone {
            title: m.title.into(),
            due_date: m.due.map(|due| clock::date(clock::clock().at(due))),
            description: Some(m.description.into()),
            state: Some("active".into()),
            start_date: None,
        })
        .collect();

    // What changed since the app was last closed.
    let last = clock::clock().at(spec.last_session);
    let before = (0..world.mrs.len())
        .filter_map(|i| {
            let (state, branches, pipeline) = world.as_of(i, last)?;
            Some((world.mrs[i].iid.clone(), state, branches, pipeline))
        })
        .collect();
    app.changes_since(before);

    #[cfg(feature = "stats")]
    {
        app.stats_db = stats::seed(world, &app.mrs, spec.id, &spec.profile).await;
        // Read up front, as the report's refresh would: the Delivery trend.
        if let Some(db) = &app.stats_db {
            let production = app
                .branch_flow()
                .in_order()
                .last()
                .map(|b| b.name.clone())
                .unwrap_or_default();
            app.dora_months =
                gitlab_tracker_stats::dora::load(db, spec.id, &production, 12, clock::clock().now)
                    .await
                    .unwrap_or_default();
        }
    }

    // The tracker's data is loaded up front: the demo drops fetch results.
    app.tracker = Some(std::sync::Arc::new(DemoTracker));
    app.activities = tracker::activities();
    app.time_entries = tickets.time_entries(first_time_entry);
    // A ticket chosen by hand: the audit finding's number is not a ticket.
    if let Some(mr) = app
        .mrs
        .iter()
        .find(|mr| mr.title == "feat(auth): Revoke API keys from the dashboard")
    {
        app.ticket_choices.insert(
            mr.id.clone(),
            crate::app::TicketChoice {
                tracker: "Redmine".into(),
                ticket: Some("4290".into()),
                chosen_at: clock::clock().now.to_rfc3339(),
            },
        );
    }
    // Opened two days ago: what came since is marked in the table and said on
    // the MRs' pages.
    let visited = clock::clock().now - chrono::Duration::days(2);
    for mr in &app.mrs {
        if mr.state == crate::models::GitlabMrState::Opened {
            // Two commits short of the head, where there are more.
            let head = mr.commits.get(2).or(mr.commits.first());
            let visit = crate::app::Visit {
                at: visited.to_rfc3339(),
                seen_until: visited.to_rfc3339(),
                head: head.map(|c| c.sha.clone()),
            };
            app.visits.insert(mr.id.clone(), visit);
        }
    }
    // What the demo's Redmine cannot give: the audit's finding numbers (#5 gives
    // way to the MR's real ticket), and a ticket of a partner's project the key
    // may not read.
    let now = clock::clock().now;
    let miss = |ticket: &str, no_access: bool| crate::state_db::TicketMiss {
        ticket: ticket.into(),
        no_access,
        checked_at: now.to_rfc3339(),
    };
    app.restore_ticket_misses(
        vec![miss("3", false), miss("5", false), miss("4066", true)],
        now,
    );
    app.refresh_ticket_troubles();
    app.sort_mrs();
    app.table_state.select(Some(0));
    // The demo runs the real key handler; this flag turns off its disk writes
    // and network requests.
    app.read_only = true;
    app
}

/// The stats database of the main project, recorded under `project_id`
/// (the stats tests).
#[cfg(all(feature = "stats", test))]
pub(crate) async fn seed_demo_stats_db(
    project_id: &str,
) -> Option<std::sync::Arc<gitlab_tracker_stats::SqliteStatsDb>> {
    let world = &worlds()[0];
    let tickets = tracker::Tickets::new(world.spec.tickets.clone());
    let mrs: Vec<_> = (0..world.mrs.len())
        .map(|i| world.tracked_mr(i, &tickets))
        .collect();
    stats::seed(world, &mrs, project_id, &world.spec.profile).await
}

/// Applies `event` to the demo app: only the clock and the stats results, since
/// every other event (add / remove MR…) would mutate or fetch.
pub fn apply_demo_event(app: &mut App, event: AppEvent) {
    match event {
        AppEvent::Tick => {
            app.tick_flash();
            if app.time_left > 0 {
                app.time_left -= 1;
            } else {
                app.time_left = app.refresh_interval_secs;
            }
            if app.sentinel_left > 0 {
                app.sentinel_left -= 1;
            } else {
                app.sentinel_left = app.sentinel_interval_secs;
            }
        }
        // In memory only, as the demo writes nothing: the undo is there to see.
        AppEvent::MrRemovedById(id) => {
            app.stop_tracking(&id);
        }
        AppEvent::RemovalUndone => {
            app.undo_removal();
            app.flush_pending_sort();
        }
        // The ticket picker's lookups (the demo tracker has no other ticket).
        AppEvent::TicketLookedUp { id, result } => {
            app.on_ticket_looked_up(&id, result);
            app.refresh_ticket_troubles();
        }
        // Route stats results into app state so the overlay re-renders.
        #[cfg(feature = "stats")]
        AppEvent::StatsReportLoaded { generation, result } => {
            app.stats_view.apply_result(generation, result);
        }
        #[cfg(feature = "stats")]
        AppEvent::StatsCockpitLoaded { generation, result } => {
            app.stats_view.apply_cockpit_result(generation, result);
        }
        _ => {}
    }
}

/// The terminal demo.
pub async fn run_demo_mode(config: AppConfig) -> anyhow::Result<()> {
    use anyhow::Context;

    let mut app = demo_app(config).await;

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<AppEvent>();
    // Required by the key handler's signature; unused in read-only mode.
    let api_semaphore = std::sync::Arc::new(tokio::sync::Semaphore::new(1));
    let mut last_known_branches = std::collections::HashMap::new();
    let tx_timer = tx.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(1));
        loop {
            interval.tick().await;
            let _ = tx_timer.send(AppEvent::Tick);
        }
    });

    // Enable mouse capture so VHS scroll simulation works in demo mode.
    crossterm::execute!(std::io::stdout(), crossterm::event::EnableMouseCapture)
        .context("Failed to enable mouse capture")?;

    let mut terminal = ratatui::init();
    let _terminal_guard = crate::utils::TerminalGuard;

    loop {
        while let Ok(event) = rx.try_recv() {
            apply_demo_event(&mut app, event);
        }

        terminal
            .draw(|f| ui::render_ui(f, &mut app))
            .context("Failed to draw the terminal")?;

        if event::poll(Duration::from_millis(50)).context("Failed to poll terminal input")? {
            match event::read().context("Failed to read terminal input")? {
                Event::Mouse(mouse) => {
                    handle_mouse_event(mouse, &mut app);
                }
                // Repeat too, so held keys scroll smoothly in recordings.
                Event::Key(key)
                    if key.kind == KeyEventKind::Press || key.kind == KeyEventKind::Repeat =>
                {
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
                }
                _ => {}
            }
        }
    }

    // `_terminal_guard` disables mouse capture and restores the terminal on drop.
    Ok(())
}

// ── What the window reads from "GitLab" ──────────────────────────────────────

/// What an MR's page reads when it opens.
#[cfg(feature = "gui")]
pub fn demo_page_data(mr: &crate::models::TrackedMr) -> crate::gitlab_detail::PageData {
    find(&mr.web_url).map_or_else(
        || crate::gitlab_detail::PageData {
            overview: None,
            conflicts: None,
            rules: None,
            threads: Ok(Vec::new()),
            deployments: Vec::new(),
            behind: None,
        },
        |(world, i)| world.page_data(i),
    )
}

/// The project's deployments and branch pipelines.
#[cfg(feature = "gui")]
pub fn demo_project_overview(app: &App) -> crate::gitlab_detail::ProjectOverview {
    world(&app.project_id)
        .map(World::overview)
        .unwrap_or_default()
}

/// The back end's saved views, to show them (the Android app has none, to
/// import them into).
fn demo_views(back_end: bool) -> Vec<crate::saved_views::SavedView> {
    use crate::saved_views::{Filter, Filters, Order, SavedView};
    if !back_end {
        return Vec::new();
    }
    let updated = |group: &str| Order {
        sort: "updated".into(),
        descending: true,
        group: group.into(),
    };
    vec![
        SavedView {
            name: "Not shipped".into(),
            filters: Some(Filters {
                filter: "all".into(),
                // Absent from staging and from production: two filters at once.
                and: ["production", "staging"]
                    .map(|branch| Filter {
                        filter: "absent_from_branch".into(),
                        value: branch.into(),
                    })
                    .to_vec(),
                hide_merged: false,
                ..Filters::default()
            }),
            search: Some(String::new()),
            order: Some(updated("next_step")),
            columns: None,
        },
        SavedView {
            name: "My reviews".into(),
            filters: Some(Filters {
                filter: "all".into(),
                // `Bucket::OnMe.key()` (the window's "Waiting on me").
                focus: Some("next:me".into()),
                hide_merged: true,
                ..Filters::default()
            }),
            search: Some(String::new()),
            order: Some(updated("none")),
            columns: None,
        },
        SavedView {
            name: "By status".into(),
            filters: None,
            search: None,
            order: Some(updated("status")),
            columns: None,
        },
        // Its filters alone: the table keeps its columns and its order.
        SavedView {
            name: "Merged by me this week".into(),
            filters: Some(Filters {
                filter: "merged_by_me".into(),
                and: vec![Filter {
                    filter: "merged_between".into(),
                    value: "this_week".into(),
                }],
                hide_merged: false,
                ..Filters::default()
            }),
            search: None,
            order: None,
            columns: None,
        },
    ]
}

/// The merged MRs the reviewer suggestions read: the demo's own, as GitLab
/// would give them.
#[cfg(feature = "gui")]
pub fn demo_owner_history(app: &App) -> crate::owners::History {
    fn login(display: &str) -> String {
        match display.split_once(" (@") {
            Some((_, handle)) => handle.trim_end_matches(')').to_string(),
            None => display.to_string(),
        }
    }
    let mut history = crate::owners::History::default();
    for mr in &app.mrs {
        let (Some(merged_at), Some(stats)) = (&mr.merged_at, &mr.diff_stats) else {
            continue;
        };
        let Ok(iid) = mr.id.parse::<u64>() else {
            continue;
        };
        for display in std::iter::once(&mr.author).chain(&mr.reviewers) {
            if let Some((name, _)) = display.split_once(" (@") {
                history.people.insert(login(display), name.to_string());
            }
        }
        history.merges.insert(
            iid,
            crate::owners::Merge {
                merged_at: merged_at.clone(),
                author: login(&mr.author),
                reviewers: mr.reviewers.iter().map(|r| login(r)).collect(),
                approvers: mr.approved_by.clone(),
                paths: stats.files.iter().map(|f| f.path.clone()).collect(),
            },
        );
    }
    // Older merges of the back end, beyond the tracked MRs: folders only one
    // or two people know, for Team › Code knowledge.
    if matches!(world(&app.project_id), Some(w) if std::ptr::eq(w, &worlds()[0])) {
        let now = chrono::Utc::now();
        let few: &[(&str, &[&str], &str, &[&str])] = &[
            (
                "sarah_code",
                &[],
                "src/billing/invoices/",
                &["pdf.rs", "numbering.rs", "mod.rs"],
            ),
            (
                "alex_dev",
                &[],
                "src/carriers/dhl/",
                &["client.rs", "labels.rs"],
            ),
            (
                "sarah_code",
                &["thomas_db"],
                "src/quotes/",
                &["volumetric.rs", "zones.rs"],
            ),
            (
                "julien_m",
                &["nadia_ok"],
                "src/notify/",
                &["sms.rs", "email.rs"],
            ),
            // Each carrier kept by one person, deeper down: src/carriers/
            // looks shared until it is unfolded.
            (
                "nadia_ok",
                &[],
                "src/carriers/ups/api/",
                &["rates.rs", "pickup.rs"],
            ),
            (
                "julien_m",
                &[],
                "src/carriers/colissimo/",
                &["client.rs", "relay_points.rs"],
            ),
            (
                "thomas_db",
                &["marina_gql"],
                "src/carriers/chronopost/",
                &["client.rs", "labels.rs"],
            ),
        ];
        let mut iid = 9000;
        for (n, (author, reviewers, folder, files)) in few.iter().enumerate() {
            for k in 0..(4 - n % 2) {
                iid += 1;
                history.merges.insert(
                    iid,
                    crate::owners::Merge {
                        merged_at: (now - chrono::Duration::days(10 + 9 * k as i64 + n as i64))
                            .to_rfc3339(),
                        author: (*author).to_string(),
                        reviewers: reviewers.iter().map(|r| (*r).to_string()).collect(),
                        approvers: reviewers.iter().map(|r| (*r).to_string()).collect(),
                        paths: files
                            .iter()
                            .take(k % files.len() + 1)
                            .map(|f| format!("{folder}{f}"))
                            .collect(),
                    },
                );
            }
        }
    }
    history.read_at = Some(chrono::Utc::now().to_rfc3339());
    history
}

/// The back end keeps a `CODEOWNERS` (its billing owner never seen there, to
/// show an owner out of date);
/// the Android app has none: its owners are deduced.
#[cfg(feature = "gui")]
pub fn demo_codeowners(app: &App) -> crate::owners::Declared {
    const ORBIT_API: &str = "\
# Orbit API: who answers for what.

[Backend]
/src/api/ @marina_gql
/src/labels/ @marina_gql
/src/auth/ @alex_dev
/src/pricing/ @sarah_code
/src/db/ @nadia_ok
/migrations/ @nadia_ok
/src/notify/ @julien_m
/src/billing/ @thomas_db

[Docs] @thomas_db
*.md
";
    match world(&app.project_id) {
        Some(w) if std::ptr::eq(w, &worlds()[0]) => crate::owners::Declared::Found(
            crate::owners::CodeOwners::parse(".gitlab/CODEOWNERS", ORBIT_API),
        ),
        _ => crate::owners::Declared::Absent,
    }
}

/// The commits of a range of the Releases page (`v2.3.2..v2.3.3`), and
/// whether there were more (never, in the demo).
#[cfg(feature = "gui")]
pub fn demo_range(app: &App, range: &str) -> (Vec<crate::changelog::ApiCommit>, bool) {
    (
        world(&app.project_id)
            .map(|w| w.range_commits(range))
            .unwrap_or_default(),
        false,
    )
}

/// The files an MR changes, with their patches.
#[cfg(feature = "gui")]
pub fn demo_file_diffs(app: &App, mr_id: &str) -> Vec<crate::gitlab::FileDiff> {
    world(&app.project_id)
        .and_then(|w| w.mrs.iter().position(|m| m.iid == mr_id).map(|i| (w, i)))
        .map(|(w, i)| w.file_diffs(i))
        .unwrap_or_default()
}

/// The end of a job's log.
#[cfg(feature = "gui")]
pub fn demo_job_log(app: &App, job_id: u64) -> String {
    world(&app.project_id)
        .and_then(|w| w.job_log(job_id))
        .unwrap_or_else(|| "The job's log is no longer kept.".into())
}

/// What a notification in the bell is about.
#[cfg(feature = "gui")]
pub enum Notice {
    PipelineFailed,
    PipelinePassed,
    Merged,
    Closed,
}

/// The notifications the window showed this morning: the MRs' pipelines that
/// ended, the merges and the closes of the last hours, newest last. Those older
/// than an hour and a half were seen already.
#[cfg(feature = "gui")]
pub fn demo_notifications(
    app: &App,
) -> Vec<(String, String, Notice, chrono::DateTime<chrono::Utc>, bool)> {
    use crate::models::PipelineState;
    let Some(world) = world(&app.project_id) else {
        return Vec::new();
    };
    let since = world.now - chrono::Duration::hours(8);
    let seen = world.now - chrono::Duration::minutes(90);
    let mut list = Vec::new();
    for (i, mr) in world.mrs.iter().enumerate() {
        if mr.spec.fetch == model::Fetch::Loading {
            continue;
        }
        let title = mr.spec.title.to_string();
        for p in world.pipelines_of(i) {
            let Some(done) = p.finished.filter(|at| *at >= since) else {
                continue;
            };
            let kind = match p.status {
                PipelineState::Failed => Notice::PipelineFailed,
                PipelineState::Success => Notice::PipelinePassed,
                _ => continue,
            };
            list.push((mr.iid.clone(), title.clone(), kind, done, done < seen));
        }
        if let Some((at, _)) = mr.merged.filter(|(at, _)| *at >= since) {
            list.push((mr.iid.clone(), title.clone(), Notice::Merged, at, at < seen));
        }
        if let Some((at, _)) = mr.closed.filter(|(at, _)| *at >= since) {
            list.push((mr.iid.clone(), title.clone(), Notice::Closed, at, at < seen));
        }
    }
    list.sort_by_key(|n| n.3);
    list
}

/// The release notes' input: the tag of the last release, and the MRs merged
/// into the default branch since.
#[cfg(feature = "gui")]
pub fn demo_changelog(app: &App) -> (String, Vec<String>) {
    let Some(world) = world(&app.project_id) else {
        return (String::new(), Vec::new());
    };
    // The last milestone delivered: its due date is the release.
    let released = world
        .spec
        .milestones
        .iter()
        .filter_map(|m| Some((m.title, clock::clock().at(m.due?))))
        .filter(|(title, due)| {
            *due < world.now && title.starts_with(|c: char| c == 'v' || c.is_ascii_digit())
        })
        .max_by_key(|(_, due)| *due);
    let (tag, since) = released.unwrap_or(("", world.now - chrono::Duration::days(90)));
    let titles = world
        .mrs
        .iter()
        .filter(|mr| mr.merged.is_some_and(|(at, _)| at > since))
        .filter(|mr| world.spec.branches.first() == Some(&mr.spec.target))
        .map(|mr| mr.spec.title.to_string())
        .collect();
    (tag.to_string(), titles)
}

#[cfg(test)]
mod tests;
