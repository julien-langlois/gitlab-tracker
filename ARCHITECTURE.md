# Architecture internals

> This document is intended for **contributors**. End-user documentation lives in [`README.md`](README.md).

---

## Event bus

All state mutations flow through a single `tokio::mpsc::unbounded_channel::<AppEvent>`.
No code outside of `app::apply_event` is allowed to mutate `app.mrs` directly.

`apply_event` is a dispatcher; the per-concern logic lives in `app/`:

| Module | Role |
| :--- | :--- |
| `app/events.rs` | `apply_event` itself: one arm per `AppEvent` |
| `app/refresh.rs` | Startup restore, fetch completion, refresh cycles, discovery, API call estimates |
| `app/branches.rs` | Branch scans and presence, flow rows, signed-commit checks |
| `app/ticks.rs` | The 1 s tick: countdowns, sentinel, flash messages |
| `app/session.rs` | The "since last session" summary |
| `app/filters.rs` · `app/selection.rs` · `app/clipboard.rs` | The visible list (filters, search, status picks) · selection, navigation, sort · clipboard actions |
| `app/mr_changes.rs` | Change detection on MR loads (branches, `updated_at`, mergeability, milestone, complexity) → log + notifications |
| `app/tracker_sync.rs` | Linked-ticket fetches, automatic status transitions, TimeLog cache |
| `app/ticket_choice.rs` | Tickets chosen by hand (`ticket_ref`: the choice, else detection), the picker's lookups |
| `app/ticket_misses.rs` | The tracker's 404/403 answers (saved with the state, asked again after a day) and the MRs they leave to check |
| `app/removal.rs` | "Stop tracking" and its undo: the last MRs taken off the list, with their place |
| `app/visits.rs` | What is new on an MR since it was last opened (`News`, from the MR's own dates) |
| `app/stats_recorder.rs` | Stats snapshots on MR loads (`stats` feature) |
| `app/stats_view.rs` | Stats overlay state: tab, window, last report, generation guard against late responses |

Renderer-written state (pane areas, scroll offsets, spinner frame) is grouped in
`App::layout` (`UiLayout` / `PaneScroll`): the renderer writes it, key handlers read it.

The demo mode (`--demo`) runs through the same key handler, with network actions
disabled (read-only).

```text
User input / timer tick
    │
    ▼
events.rs  ──tx.send(AppEvent::*)──►  main.rs event loop
                                            │
                                            ▼
                                    app.apply_event()
                                            │
                              ┌─────────────┴──────────────┐
                              ▼                            ▼
                     mutates App state           spawns async tasks
                     returns needs_persist        (fetch, notify, …)
```

---

## Persistence after events

`apply_event` returns whether the state file must be rewritten. The rule lives in
`AppEvent::persists_state()` (`models.rs`): adding, removing or loading a MR changes
the tracked list or its data; a failed fetch does not (errors are never saved).
The main loop saves once per drained batch of events, not once per event.

The previous `MrLifecycleEvent` / `MrEventPolicy` indirection (a trait with a single
implementation, half of whose methods were never called) was removed in the lot 4
refactor.

---

## Data model

`MrData` (`models.rs`) is the single description of a MR's GitLab data. `SavedMr`
(state file) embeds it with `#[serde(flatten)]`, and `TrackedMr` (runtime) exposes it
through `Deref`, so a new field is declared once. Fetch failures are kept in memory
only, as `MrStatus::Error(String)`, and shown in the Inspector.

**Review data** comes with the discussions fetch (`gitlab::fetch_discussions`, no
extra call): `MrData::threads` (resolvable threads, `review_threads`) and
`MrData::review` (`ReviewActivity`: first review, approval, review requests, last
push, last activity per user — `review_activity`, which matches GitLab's English
system notes). `MrData::approved_by` comes from `/approvals`, refetched while the
MR is open. `review: None` means "never fetched" and drives the discussions cache.

**Branch presence** has two sources. `MrStatus::MergedIn` holds the branches that
contain the MR's merge SHA (GitLab `/refs`, `gitlab::branches_containing`; a
transient failure keeps the previous set). For the other branches,
`App::branch_commits` holds one `BranchCommits` index per branch (SHAs, `-x`
trailer sources, `CommitFingerprint`s), rebuilt by `spawn_branch_scans` after each
startup load / refresh cycle and never persisted. `BranchCommits::presence_of`
matches an MR's merge / squash commit (`MrData::sha` + `landed_fingerprint`) and
then its own `MrData::commits` against it. `App::branch_presence` combines both,
and every consumer (table, export, `absent_branches` filter, notifications) goes
through it.

With `stats`, the first arrival of an MR on each branch other than its target is
recorded (`app/stats_recorder.rs`): same-SHA arrivals from `MrLoaded` (branches new
since `last_known_branches`, see `reached_branches`), copies from
`BranchCommitsLoaded` (dated by `BranchCommits::copied_at`). Branches added in the
session are ignored until every MR has been re-fetched (`just_added_branches`).
The project's deployments are kept as read with the project overview
(`gui/details.rs`, `stats_deployments`); the stats refresh reads twelve months of
DORA from them, the snapshots and the arrivals (`gitlab_tracker_stats::dora`) into
`App::dora_months`, which the Delivery page draws (`gui/delivery/trend.rs`).

---

## Error handling

| Where | Type | Rule |
| :--- | :--- | :--- |
| Libraries (`core`, `redmine`, `stats`) | `thiserror` enums: `TrackerError`, `SetupError`, `StatsError` | Typed variants callers can match (`Auth`, `NotFound`, `Network`…); never `Result<_, String>`. |
| Binary, fallible I/O | `thiserror` enums: `GitlabError` (MR fetch), `DurationError` (Log Time input) | Same rule; the `Display` message is what the UI shows. |
| `AppEvent` | Carries the typed error (`MrFailed { error: GitlabError }`, `Result<_, TrackerError>`, `Result<_, StatsError>`) | Conversion to a display `String` happens once, in `apply_event`, when it lands in UI state (`MrStatus::Error`, `activities_error`, `TimeLogState::Failed`…). |
| `main`, `cli`, `demo` | `anyhow::Result` + `.context(…)` | Only at the top, where errors are reported and the process exits. |
| Best-effort enrichments (diff stats, pipelines, notes count, milestones) | `Option` / empty `Vec` + `tracing::warn!` | A missing enrichment must not fail the MR row. |

---

## Desktop window (`gui` feature, on by default)

The window (`gitlab-tracker/src/gui/`) is a second frontend over the same `App`:
no state of its own beyond what the views need (page, panels, text being edited).

* **Same behaviour as the TUI.** Clicks and shortcuts become `Action`s handled by
  `actions::dispatch`, exactly like the TUI's keys; popups follow
  `App::input_mode`. Behaviour belongs in `App` or `dispatch`, never in a view.
* **Frames.** egui redraws on input and on events only: `forward_events` relays
  the session channel and wakes the window per event (the 1 s `Tick` included,
  for the countdown). Each frame applies the pending events, snapshots the
  visible list (`App::begin_render_cache`), draws, then dispatches the actions
  recorded while drawing — views never mutate `App` directly.
* **Per-frame cost.** A frame must not grow with the number of MRs where it can
  avoid it: the table builds only the rows in view (`show_rows`), and
  animations repaint at a bounded rate (`widgets::spinner`, 10 fps) rather than
  at the display rate.
* **Never wait on the UI thread.** The state file is written by a
  `storage::StateWriter` (background, one write at a time, newest last, flushed
  on exit); a project switch runs `build_session` in a task and swaps the session
  in when it is ready. `block_on` is kept for short local steps (small TOML
  saves in `dispatch`).
* **Tabs.** Each open project is a `Session` of its own. The shown tab's state
  lives in `GuiApp`'s fields (so the views read `g.app` as before); the others
  are `Tab`s parked in `GuiApp::tabs`, swapped in by `GuiApp::activate`. Hidden
  tabs still apply their events every frame (`Tab::run_hidden`). Tabs load in
  the background (`load_project`); a project without its token comes back as
  `Loaded::NeedsTokens` and opens the project form (`gui/setup.rs`) instead of
  prompting: the window turns `secrets::set_interactive(false)` on at start.
* **Changing projects** (`gui/project_admin.rs`). A replaced GitLab token is
  set on every open tab of its instance (`App::token`, then a full cycle); a
  replaced tracker key or an edited project reloads the tab (`reload_tab`: a
  parked tab gets a loading slot, the shown one stays until its new session is
  swapped in by `poll_reload`). A removed project's tab closes (its writer
  flushed) before `storage::remove_project` deletes its rows (`tracker.db`,
  `stats.db`, both vacuumed), its JSON files and, when asked, its keys.
  `App::token_refused` / `tracker_key_refused` come from a `401` / an
  `Auth` error; the first pauses the timed refreshes and the sentinel.
* **On-demand reads.** What the refresh cycle does not keep is read when a view
  asks for it and cached per tab in `gui/details.rs`: an MR's diff, a job's log,
  and the MR page's data (`gitlab_detail.rs`: merge checks, approval rules, full
  threads, deployments). The diff is read again when the MR's `updated_at`
  moves; the page's data also when its threads were read again or its
  pipeline moved (`page_version`), and once older than the refresh interval
  (deployments move without the MR), the last data showing meanwhile; a job's
  log when the job changes state. A failed diff, log or threads read stays
  until its Retry button. The demo serves canned answers
  (`demo::demo_*`).
* **Theme.** Colours come from `bevel-theme`; `gui/tones.rs` and `gui/colors.rs`
  map the app's states and the TUI palette onto it. The window never checks a
  contrast itself: a colour of its own (a status's hue, a configured or GitLab
  label colour) goes through `theme.tone` (a badge), `theme.mark` (a swatch, a
  bar), `theme.readable` (text) or `theme.text_on` (text on a fill), which keep
  its hue and make it read at WCAG AA on the active theme;
  `tones::text_and_tones_read_at_aa_in_every_theme` holds every theme to it.
  A chart's data is drawn in the theme's tones (`theme.tones.blue.fg` for the
  main series), never in `palette.accent`: a scheme's accent may be one of its
  tones' hues (Dracula's and Rosé Pine's are purple), and bevel keeps the tones
  apart from each other, not from the accent. The accent stays for the interface:
  links, focus, selection. `gui/themes.rs` lists the
  window's themes (`ThemeId`: an identity, saved by its key in the window's
  preferences, and an appearance, dark or light): the tracker's two, then the
  `bevel-schemes` catalogue (`ThemeId::Scheme(slug)`, the slug as key, made by
  `Theme::from_scheme` once and cached) and what the person picked
  (`ThemeChoice`: a theme, or `System`, resolved each frame from
  `gui/system_theme.rs`: egui's `system_theme()` on Windows and macOS, the XDG
  desktop portal over D-Bus on a thread of its own on Linux).
  `GuiApp::set_theme` / `set_theme_choice` are the only ways to change it. Code reads the active `g.theme`, never `Theme::dark()` /
  `Theme::light()` (tests aside), and asks `theme.mode` only for what depends on
  dark versus light, so a new theme needs no change outside `themes.rs`. Tests
  that cover every theme loop over `ThemeId::all()` (`ThemeId::TRACKER` for the
  tracker's own two).
* **Hairlines.** Separators, rules and 1-point borders go through
  `bevel_widgets::kit::paint::Crisp` (`hairline_h`, `hairline_v`, and `crisp_frame`
  for a fill with its border; `widgets::hairline` / `widgets::card_frame` for an
  `egui::Frame`'s border): one device pixel, snapped to a pixel row, so they stay
  one sharp line at 125 % or 150 % instead of a blurred pair. Panels turn egui's own
  separator off (`show_separator_line(false)`) and draw their edge as a hairline, so
  an edge is never two lines.
* **The bevel kit.** `Theme::apply` installs `bevel_widgets::kit`; the shared
  controls in `gui/widgets.rs` (button, switch, field, badge, chip, bar, avatar,
  spinner, key/value rows, card frame, rule) and the page-level segmented
  controls, stacked bars, legends, keycaps, section headers and the digest
  callout are the kit's, and so are (bevel 0.1.2) the status legend chips, the
  persona choice chips, the presence badges, the Cockpit's metric rows and KPI
  tiles, Flow's trend tiles, the banners (setup, CI, schedules, refresh errors,
  merged-list gap), the empty states and the setup fields. Since bevel 0.1.10, so
  are the tooltips (`gui/tip.rs` lays a `Tip` out as a kit `Tooltip`; only its pair
  and moment layouts are drawn by the app), the context menus (`gui/menus.rs`), the
  settings dialog, an MR page's tabs, the stand-up's split button, the commands to
  copy and the side panels' check and switch rows. The export, snooze, bell and
  delivery note panels keep the app's own surface. Hand-drawn pieces
  remain for charts, the freeze banner (a whole-banner click and a side chip),
  the tables and the page-specific cards.
* **Hover cards.** A `Tip` about one MR (`.mr(id, title)`) or one person
  (`.person(display)`) gets their facts added where it is shown, so a page only
  names them. `gui/hover_card.rs` keeps the facts of the project shown, worked out
  through the memos only while a tooltip asks; the title must match, as the same
  number is another MR in another tab.
* **Visits.** `gui/since_visit.rs` follows the MR page: opening it and leaving it
  are visits (`App::visit`, saved in `mr_visits` with what was known of
  the MR then, not the clock's time); the visit before is kept
  while the page is open, so what was new stays said.
* **Columns.** `gui/table/layout.rs` holds the user's order and widths
  (`ColumnLayout`, in the window's preferences) and the head's handles. The
  optional columns hang from the right: a column is resized by its left edge.
* **Linked charts.** `gui/linked.rs` holds the period under the pointer, by its
  first day: a chart says which one it has (`hover`) and marks the one of another
  (`marked`), a frame later. A `Spark` takes its periods in `keys`.
* **Motion.** `gui/motion.rs` owns the transitions (100 ms, egui's
  `animation_time`): zero with *Reduce motion* and in screenshots.

---

## GitLab and Redmine requests

What keeps the request count low (details, figures and the GraphQL roadmap in
[`GRAPHQL.md`](GRAPHQL.md)):

* **Batched refresh.** `gitlab::spawn_mr_fetches` reads the MRs of a cycle through
  `merge_requests?iids[]=` lists (one request per 100 MRs; a list that fails is
  asked again in halves down to 25 before its MRs are read one by one, and the log
  says why it failed), then the pipelines due through one GraphQL query
  per batch (`gitlab_graphql`), then lets each MR read only what its cache cannot
  vouch for (`fetch_gitlab_data`, fed a `Prefetched`). A single added MR still goes
  through `spawn_mr_fetch`.
* **Review cache.** Discussions and approvals of an open MR are read again only on
  a sign of change in its list entry, and at least every `REVIEW_MAX_AGE`
  (`gitlab::review_stale`).
* **Incremental branch scans.** `gitlab::plan_branch_scan` reads `<old head>..<branch>`
  and `BranchCommits::absorb` merges it; a full scan rebuilds the index daily.
* **Sentinel.** Between two cycles, `sentinel::spawn_check` reads what changed
  since a watermark (server clock, 30 s overlap) in 4 requests; `sentinel::plan`
  picks the MRs to read again (with `CachePolicy::Signals` for a comment, an
  approval or a pipeline), the branch scans and the discovery poll. Milestones
  changed since are merged into `App::milestones`, their due date carried to
  their MRs (a re-dated milestone does not touch them), as the full cycle does
  with the whole list. See
  [`docs/how-it-works.md`](docs/how-it-works.md#sentinel).
* **Tracker bulk reads.** A cycle hands every linked ticket to
  `TrackerProvider::fetch_tickets` at once (`app::spawn_tickets_fetch`).
* **Tickets chosen by hand.** Every reader of an MR's ticket goes through
  `App::ticket_ref` (a `ticket_choices` row of `tracker.db` for this tracker,
  else `App::detected_ticket`: the first of `find_ticket_references` the tracker
  has not answered 404 for), never the detector directly. A 404 makes the MRs
  naming that number read their next one; a ticket found missing (or out of
  reach, 403) is not asked again for a day: the answers are a `ticket_misses`
  row of `tracker.db`, written with the state and read at startup, and the
  refresh cycle drops those a day old. `App::ticket_troubles` (rebuilt in
  `flush_pending_sort` when an event touched MRs or tickets) feeds the
  *Tickets to check* filter (`MrSnapshot::ticket_to_check`), the Tracker
  page's card and both Ticket columns. Both pickers (window, `[#]` in the terminal) share
  `ticket_options` / `usable_pick`. The trait methods have defaults a new
  tracker may refine.
* **Pacing per instance.** Every request goes through
  `gitlab_tracker_core::pacing::SendPaced`; projects on the same server share
  `pacing::permits` and the pauses a `429` sets.
* **Counter.** `App::recompute_api_call_estimate` mirrors these rules: requests of
  the next cycle and those saved (`saved_*`), shown in the status bar.

**Token permissions.** Every GitLab endpoint and GraphQL type the app reads is
listed with its fine-grained permission in [`docs/gitlab-token.md`](docs/gitlab-token.md#permissions).
A change that adds a GitLab call updates that table (and the short list in the
README) in the same commit.

**Contract tests.** `gitlab-tracker-gitlab/tests/contract.rs` replays what real
instances answered to a refresh (`tests/fixtures/<instance>/`: the requests and
answers, anonymized, and what the client made of them) and fails on a request
the recording never saw or on a reading that changed. A change that adds or
alters a request records the instances again: `gitlab.com` with the recorder
(top of `contract.rs`), the GitLab CE versions with
`scripts/record-gitlab-ce.sh <version>` or the **Record GitLab CE** workflow
(Docker, ~6 GB of memory). The fixture is named after the version that
answered (`gitlab-ce-19.6`). Recorded: gitlab.com, the current GitLab CE minor
and the last minor of the previous major (self-managed instances lag behind);
a new major adds its fixture and retires the oldest one.

---

## Code layout

```text
gitlab-tracker/                  # Binary crate — desktop window, terminal UI, event loop
├── build.rs             # Build facts (GT_* env): commit, tag and commits since it, uncommitted changes
│                        # (git, else crates.io's .cargo_vcs_info.json), target, rustc, egui/bevel versions
└── src/
    ├── main.rs          # Entry point: logging, config, project, token, provider wiring, event loop
    ├── build_info.rs    # This build: release / local (`0.6.0-dev · sha`) / source; Settings › About, crash reports
    ├── cli.rs           # clap arguments (--demo, --project) and subcommands (tracker-statuses)
    ├── app.rs           # App state and its types (UiLayout, filters, panes); behaviour in app/
    ├── app/
    │   ├── events.rs         # apply_event: one arm per AppEvent
    │   ├── refresh.rs        # Startup restore, fetch completion, refresh cycles, discovery, API estimates
    │   ├── branches.rs       # Branch scans and presence, flow rows, signed-commit checks
    │   ├── ticks.rs          # The 1 s tick: countdowns, sentinel, flash messages
    │   ├── session.rs        # "Since last session" summary
    │   ├── filters.rs        # Visible list: filters, search ranking, status picks, milestone suggestions
    │   ├── selection.rs      # Selection, row navigation, sort
    │   ├── clipboard.rs      # Clone command, Markdown checklist
    │   ├── tests.rs          # App tests (test_app / app_with_mrs shared with other modules)
    │   ├── mr_changes.rs     # Change detection on MR loads → log + desktop notifications
    │   ├── tracker_sync.rs   # Linked-ticket fetches, status transitions, TimeLog cache
    │   ├── ticket_choice.rs  # Tickets chosen by hand, the picker's lookups (+ tests.rs)
    │   ├── ticket_misses.rs  # 404/403 answers kept in tracker.db, the tickets to check (+ tests.rs)
    │   ├── removal.rs        # "Stop tracking" and its undo
    │   ├── visits.rs         # What is new on an MR since it was last opened
    │   ├── stats_recorder.rs # Stats snapshots on MR loads (feature `stats`)
    │   └── stats_view.rs     # Stats overlay state: tab, window, report, generation guard
    ├── models.rs        # MrData (single MR model), TrackedMr / SavedMr, AppEvent, MrStatus, Effort
    ├── notify.rs        # Desktop notifications: non-blocking notify-rust worker (no-ops without `notifications`)
    ├── sentinel.rs      # Sentinel: light updated_after / events checks between refreshes → targeted re-reads
    ├── events.rs        # Keyboard & mouse dispatch (Normal / Insert / popups), shared with demo mode
    ├── storage.rs       # Configuration types (ProjectEntry…); the rest in storage/:
    ├── storage/         # projects_file, projects (active, add, saves), remove, tokens, config_dir, project_store, state
    ├── owners.rs        # Reviewer suggestions; owners/: codeowners, suggest, knowledge (Team › Code knowledge), read (from GitLab)
    ├── gitlab_detail.rs # On-demand reads' types; gitlab_detail/: mr_reads, project_types, project_reads, history_reads
    ├── config.rs        # AppConfig, label colours & wildcard matching, VisibleColumns, activity badge
    ├── settings.rs      # Settings dashboard editor state ([,])
    ├── settings_core.rs # inventory::submit! — built-in project settings
    ├── team_calendar.rs # The Availability page's team calendar: ICS link in the keyring, read, parse, match
    ├── holidays.rs      # Public holidays (feature `gui`, spatie-holidays, offline): places (country/region),
    │                    # the system's country (bevel-i18n), a project's Calendars (team + people elsewhere); holidays/names.rs
    │                    # the countries and regions (names from bevel-i18n's CLDR table, `territories`)
    ├── utils.rs         # Fuzzy matching, git clone command, terminal restore
    ├── demo/            # Demo mode (--demo): scenarios (orbit_api, orbit_mobile) played by engine/ (play,
    │                    # answers, snapshots) through the real key handler, read-only
    ├── actions.rs       # Action + dispatch: what the user asks for, shared by the TUI and the window
    ├── gui/             # Desktop window (feature `gui`): egui views over the same App and actions;
    │                    # mod.rs: GuiApp and the frame loop; launch, sessions, tabs, navigation, background
    │                    # beside it. Large pages are a file (state, frame) + a folder of their parts:
    │                    # mr_page/, table/, delivery/, team/, stats/, overlaps/, milestones/, ci/, releases/,
    │                    # setup/, environments/, dialogs/, inspector/, details/, shell/, sidebar/, today/,
    │                    # board/ (the pages' shared blocks), journal/, cockpit/, person/, standup/,
    │                    # delivery_note/ (Environments' and Tracker's note: model, Markdown, panel),
    │                    # present/ (Milestones' full-screen presentation: deck model, slides and keys),
    │                    # mr_pipelines/, promote/, stacks/, retro/ (a milestone in facts: model.rs choices, scope from
    │                    # the milestone history, figures, facts; view, markdown, notes.rs the team notes in tracker.db,
    │                    # present.rs its four full-screen slides), availability/ (who is away: model.rs the calendar and the cards
    │                    # from Team's people, Code knowledge and the absences in tracker.db, the GitLab statuses
    │                    # and the team calendar (calendar.rs), timeline, cards),
    │                    # portfolio/ (every open tab side by side:
    │                    # model.rs the rows from each tab's App and project overview, table, lane), persona/ (the rail's pages per role and the
    │                    # start page, the rail's groups by role: persona.rs the model, kept in prefs.rs; view.rs its pieces)
    ├── shortcuts_core.rs# inventory::submit! — built-in keyboard shortcut block (Core section)
    ├── filters_core.rs  # inventory::submit! — built-in filter definitions (state, mergeability, …)
    ├── columns_core.rs  # inventory::submit! — built-in column definitions (activity, labels, …)
    └── ui/
        ├── mod.rs             # Root layout renderer & input bar (mode-aware)
        ├── popups.rs          # Log Time, milestone autocomplete, filter / column pickers, settings
        ├── help_popup.rs      # [?] help popup built from the shortcut registry
        ├── theme.rs           # ThemeMode, Palette — dark/light colour sets (OSC 11 detection in main.rs)
        ├── status_bar.rs      # One-line status bar (project, timer, API counts, sort, filter, spinner)
        ├── table.rs           # Main MR table widget
        ├── cockpit.rs         # Lower-left cockpit pane rendering
        ├── cockpit/summary.rs # Cockpit metrics computed from the visible rows (time-zone aware)
        ├── inspector.rs       # Upper-right pane: MR metadata, fetch errors & pipeline history
        ├── ticket_picker.rs   # The [#] popup: the selected MR's ticket, chosen by hand
        ├── tracker.rs         # Lower-right pane: linked ticket details & time log
        ├── stats.rs           # Stats overlay shell: tabs, status bar, refresh (feature `stats`)
        └── stats/             # common, overview, flow, quality, forecasts, correlations tabs

gitlab-tracker-core/             # Library crate — shared contracts, zero UI dependency
└── src/
    ├── lib.rs           # Re-exports
    ├── provider.rs      # TrackerProvider, TicketTransitionProvider, TrackerError, LinkedTicket, TicketChange
    ├── domain.rs        # GitlabMrState, MergeabilityStatus, PipelineState, Requirement
    ├── filters.rs       # FilterDef + MrSnapshot + inventory registry
    ├── columns.rs       # ColumnDef + inventory registry
    ├── shortcuts.rs     # ShortcutBlock / ShortcutFactory + inventory registry
    ├── settings.rs      # ProjectSettingDef / ProjectSettingFactory + inventory registry
    └── secrets.rs       # (feature `secrets`) resolve_secret: env var → OS keyring → prompt

gitlab-tracker-gitlab/           # Library crate — the MR model and the GitLab client
└── src/
    ├── gitlab.rs        # Errors, HTTP client, project check; the client's parts in gitlab/:
    ├── gitlab/          # fetch (spawning, list reads, settled checks, refs), mr (one MR in full),
    │                    # review, pipelines, diffs, branch_scan, lists, pages, estimate, context, on_demand
    ├── gitlab_graphql.rs · gitlab_signatures.rs · sentinel.rs · signatures.rs · snooze.rs · history.rs
    ├── models.rs        # MrData, TrackedMr, MrStatus, BranchCommits…
    └── events.rs        # GitlabEvent: what the tasks report

gitlab-tracker-store/            # Library crate — tracker.db
├── migrations/          # Numbered SQL files, never edited once shipped
└── src/
    ├── lib.rs           # Re-exports
    └── state_db.rs      # Rows, opening the database, keys, migrations; state_db/: tracked (load, save,
                         # import), caches (merges, owners, settings), events (an MR's history), writes,
                         # absences, retro_notes, holiday_places (Availability's people working from elsewhere)

gitlab-tracker-redmine/          # Library crate — optional Redmine integration plugin
└── src/
    ├── lib.rs           # RedmineProvider (from_tracker_section: config + token): TrackerProvider + TicketTransitionProvider
    ├── client.rs        # Async Redmine REST client (issues, paginated time entries, activities, statuses)
    ├── config.rs        # RedmineConfig ([project.tracker] fields), LabelColorConfig, status transitions
    ├── detector.rs      # Regex-based ticket ID detector (title & description)
    ├── keyring.rs       # Redmine token lookup via core::secrets (REDMINE_TOKEN → keyring → prompt)
    ├── shortcuts.rs     # inventory::submit! — Redmine keyboard shortcut block
    ├── filters.rs       # inventory::submit! — "Has linked ticket" filter definition
    └── columns.rs       # inventory::submit! — "Tracker" column definition

gitlab-tracker-stats/            # Library crate — optional analytics & velocity engine
├── migrations/          # Versioned SQL schema (PRAGMA user_version), embedded with include_str!
└── src/
    ├── lib.rs           # Re-exports + crate architecture documentation
    ├── snapshot.rs      # MrStatsSnapshot + SnapshotTrigger, canonical UTC timestamps
    ├── db.rs            # SqliteStatsDb: migrations, upsert/query, startup maintenance (purge, repair + backup, backfill)
    ├── metrics.rs       # PerMrMetrics: cycle_time, pipeline_failure_rate, comment_density (pure fns)
    ├── aggregator.rs    # TimeWindow (LastDays / Range) + AggregatedStats
    ├── correlation.rs   # Spearman ρ with tie-handling, p-value via t-distribution
    ├── poisson.rs       # Forecasts, flow pressure, pressure signals, baseline anomalies
    ├── report.rs        # StatReport::load / build_with_baseline
    ├── settings.rs      # inventory::submit! — [project.stats] settings dashboard entries
    └── shortcuts.rs     # inventory::submit! — Stats keyboard shortcut block
```

---

## Crate boundaries

```text
gitlab-tracker          (binary — TUI, desktop window (feature `gui`), App state and its
    │                    events, configuration files, notifications)
    │  uses
    ▼
gitlab-tracker-store    (library — tracker.db: tracked MRs, their history, project caches)
    │
gitlab-tracker-gitlab   (library — the MR model, the GitLab REST/GraphQL client, branch
    │                    scans, sentinel, signed commits, merge history)
    ▼
gitlab-tracker-core     (library — domain contracts, zero UI dependency, i18n hook)
    ├── provider: TrackerProvider / TicketTransitionProvider / TrackerError / LinkedTicket
    ├── domain:   GitlabMrState / MergeabilityStatus / PipelineState / Requirement
    ├── registries: FilterDef / ColumnDef / ShortcutBlock / ProjectSettingDef
    └── secrets (feature): env → keyring → prompt token resolution

gitlab-tracker-redmine  (library — Redmine tracker plugin, feature `redmine`)
gitlab-tracker-stats    (library — SQLite snapshots & analytics, feature `stats`)
```

The stats schema is versioned with `PRAGMA user_version`; migrations live in
`gitlab-tracker-stats/migrations/` and are embedded with `include_str!`. Add a new
numbered file and append it to `MIGRATIONS` in `db.rs` (the version is its index) — never edit a shipped migration.

Every write to `stats.db` goes through `SqliteStatsDb::begin_write` (or holds
`write_turn` for a single statement): one writer at a time in the process, waiting
for its turn without a pooled connection, then `BEGIN IMMEDIATE`. A refresh records
up to one snapshot per MR at once; without the turn, the waiting writers held every
connection in SQLite's busy loop and reads timed out. Another process holding the
file (a second window, the terminal app) is waited for up to 30 s (`BUSY_TIMEOUT`).

**Rule:** `gitlab-tracker-core`, `-gitlab` and `-store` never depend on `ratatui`,
`crossterm`, `egui` or the app: they are the boundary that keeps the domain
testable in isolation. The GitLab tasks (`spawn_*`) report a `GitlabEvent`, sent to
any channel whose event type converts from it; the app's `AppEvent` does, variant
by variant (`app_event.rs`). The binary names the moved modules at its root
(`use gitlab_tracker_gitlab::{gitlab, …}`, `models.rs` re-exporting the model and
`AppEvent`), so its code reads `crate::gitlab::…` and `crate::models::…` as before.

All the library crates are internal: published so that `cargo install` builds,
pinned with `=x.y.z` by the binary, no API stability (`docs/stability.md`).

---

## Releasing

Release notes come from the commits (Conventional Commits), through one
`cliff.toml` used in two places, so `CHANGELOG.md` and the GitHub release always
show the same text:

```text
cargo release minor                 # dry run: prints the section that will be added, writes nothing
cargo release minor --execute
  ├─ pre-release hook (gitlab-tracker/Cargo.toml):
  │    git cliff --unreleased --tag vX.Y.Z --prepend CHANGELOG.md
  ├─ commit "chore(release): vX.Y.Z" (version bumps + CHANGELOG.md), signed tag vX.Y.Z
  └─ push
release.yml (on the tag)
  ├─ github-release: git cliff --current --strip header → release body
  │                  (+ "Full Changelog" compare link to the previous tag)
  ├─ publish-crates
  └─ build-release: binaries attached to that release
```

* The commit subject **is** the release note line: write it for readers. Use
  `feat!:` / a `BREAKING CHANGE:` footer for incompatible changes (shown as
  `[**breaking**]`).
* `chore(release)` and `chore(changelog)` commits are skipped.
* Sections older than 0.5.0 were edited by hand; `--prepend` never rewrites them.
