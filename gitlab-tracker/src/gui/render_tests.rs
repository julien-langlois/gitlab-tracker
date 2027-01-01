//! The window, rendered headless (egui_kittest: no display, no GPU) on the
//! demo's two projects: every page is opened and drawn for several frames, in
//! the dark and the light theme. A panic while drawing — an index out of
//! range, a slice cut inside a character, an `expect` that does not hold on
//! real-looking data — fails here instead of closing someone's window.

use super::*;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use std::collections::BTreeSet;
use std::sync::Mutex;

mod calm;
mod clicks;
mod columns_and_visits;
mod dialog_shell;
mod fitting;
mod hovering;
mod kit_controls;
mod menus;
mod rail;
mod settings_form;
mod tab_order;
mod ticket;

/// The characters no bundled font could draw: shown as a box ("tofu") on a
/// machine whose system fonts lack them too.
static MISSING: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// A harness of `size` whose missing glyphs are drawn as tofu and listed in
/// [`MISSING`], instead of the system fonts silently filling in for them.
fn builder(size: egui::Vec2) -> egui_kittest::HarnessBuilder<GuiApp> {
    Harness::builder()
        .with_size(size)
        .allow_missing_glyphs()
        .with_context_setup(|ctx| {
            ctx.add_font_provider(Arc::new(
                |request: &egui::epaint::text::FallbackRequest<'_>| {
                    let c = request.cluster.chars().next().unwrap_or(' ');
                    MISSING
                        .lock()
                        .unwrap()
                        .insert(format!("{c} U+{:04X} in {:?}", c as u32, request.family));
                    None
                },
            ));
        })
}

/// Every page the icon rail and the shortcuts lead to.
pub(super) const PAGES: &[Page] = &[
    Page::Today,
    Page::MergeRequests,
    Page::Mr,
    Page::Cockpit,
    Page::Promote,
    Page::Tracker,
    #[cfg(feature = "stats")]
    Page::Stats,
    Page::Team,
    Page::Person,
    Page::Journal,
    Page::Environments,
    Page::Ci,
    Page::Milestones,
    Page::Overlaps,
    Page::Delivery,
    Page::Releases,
    Page::Stacks,
    Page::Portfolio,
    Page::Availability,
    Page::Retro,
];

/// The demo window, as `gitlab-tracker --demo gui` opens it.
pub(super) async fn demo_launch() -> Launch {
    let config = AppConfig::default();
    let first = crate::demo::demo_app(config.clone()).await;
    let second = crate::demo::mobile_app(config.clone()).await;
    Launch {
        session: demo_session(first),
        more: vec![demo_session(second)],
        global_config: config,
        shared: Shared {
            palette: crate::ui::theme::Palette::for_mode(crate::ui::theme::ThemeMode::Dark),
            #[cfg(feature = "stats")]
            stats_db: None,
        },
        demo: true,
    }
}

pub(super) fn harness(launch: Launch) -> Harness<'static, GuiApp> {
    builder(egui::vec2(1440.0, 900.0))
        .build_eframe(move |cc| GuiApp::new(cc, launch, bevel_window::Frame::Desktop))
}

/// Opens `page` (with what it needs: a selected MR, a selected person) and
/// draws a few frames, for the layout to settle and the events to land.
pub(super) fn show(harness: &mut Harness<'_, GuiApp>, page: Page) {
    let gui = harness.state_mut();
    if gui.app.selected_mr().is_none() {
        gui.app.table_state.select(Some(0));
    }
    if page == Page::Person && gui.team.selected.is_none() {
        gui.team.selected = gui.app.selected_mr().map(|mr| mr.data.author.clone());
    }
    gui.open_page(page);
    harness.run_steps(6);
}

#[tokio::test(flavor = "multi_thread")]
async fn every_page_draws_on_the_demo_data_in_both_themes() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = harness(launch);
        harness.run_steps(10);
        assert!(
            !harness.state().app.mrs.is_empty(),
            "the demo project has MRs"
        );
        // Availability over four weeks: past the year's end holidays in December.
        harness.state_mut().availability.period = super::availability::Period::FourWeeks;
        for dark in [true, false] {
            harness.ctx.set_theme(if dark {
                egui::Theme::Dark
            } else {
                egui::Theme::Light
            });
            for &page in PAGES {
                show(&mut harness, page);
                assert_eq!(
                    harness.state().page(),
                    page,
                    "{page:?} fell back to another page (its prerequisites are missing)"
                );
            }
        }
    });
    let missing = MISSING.lock().unwrap().clone();
    assert!(
        missing.is_empty(),
        "characters no bundled font draws (a box on a machine without them; bundle a \
         font that has them, see `install_symbol_font`, or use another character):\n{}",
        missing.into_iter().collect::<Vec<_>>().join("\n")
    );
}

/// Every page draws in every well-known scheme's theme (Nord, Dracula…), as
/// the theme picker applies it.
#[tokio::test(flavor = "multi_thread")]
async fn every_page_draws_in_every_scheme() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = harness(launch);
        harness.run_steps(10);
        for theme in super::themes::ThemeId::schemes() {
            harness.state_mut().set_theme(theme);
            assert_eq!(harness.state().theme_id, theme);
            for &page in PAGES {
                show(&mut harness, page);
                assert_eq!(harness.state().page(), page, "{page:?} in {theme:?}");
            }
        }
    });
}

/// Every tab of the Statistics page, on the demo's report, in working days
/// and in calendar time, in both themes.
#[cfg(feature = "stats")]
#[tokio::test(flavor = "multi_thread")]
async fn every_stats_tab_draws_on_the_demo_report() {
    use crate::app::StatsTab;
    use gitlab_tracker_stats::{QueryFilter, StatReport, TimeWindow, WorkCalendar};
    let db = crate::demo::seed_demo_stats_db("1")
        .await
        .expect("stats DB");
    let mut reports = Vec::new();
    for calendar in [None, Some(WorkCalendar::default())] {
        let filter = QueryFilter {
            window: Some(TimeWindow::LastDays(30)),
            project_id: Some("1".into()),
            calendar,
            ..QueryFilter::default()
        };
        reports.push(StatReport::load(&db, &filter).await.expect("a report"));
    }
    assert!(
        !reports[0].cumulative.is_empty(),
        "the cumulative flow has days"
    );
    assert!(!reports[0].by_type.is_empty(), "the merged MRs have types");
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = harness(launch);
        harness.run_steps(10);
        for dark in [true, false] {
            harness.ctx.set_theme(if dark {
                egui::Theme::Dark
            } else {
                egui::Theme::Light
            });
            for report in &reports {
                for tab in [
                    StatsTab::Overview,
                    StatsTab::Flow,
                    StatsTab::Quality,
                    StatsTab::Forecasts,
                    StatsTab::Correlations,
                ] {
                    let gui = harness.state_mut();
                    gui.app.stats_view.report = Some(report.clone());
                    gui.app.stats_view.loading = false;
                    gui.app.stats_view.error = None;
                    gui.app.stats_view.tab = tab;
                    show(&mut harness, Page::Stats);
                    assert_eq!(harness.state().page(), Page::Stats);
                    if dark && std::ptr::eq(report, &reports[0]) {
                        sweep(&mut harness);
                    }
                }
            }
        }
    });
}

/// The pointer swept over the page, a frame at each stop: every chart's
/// tooltip is laid out and drawn on the way.
#[cfg(feature = "stats")]
fn sweep(harness: &mut Harness<'_, GuiApp>) {
    for y in (60..900).step_by(45) {
        for x in (300..1440).step_by(80) {
            harness.hover_at(egui::pos2(x as f32, y as f32));
            harness.step();
        }
    }
    harness.event(egui::Event::PointerGone);
    harness.step();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_merge_requests_page_lists_the_demo_mrs() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = harness(launch);
        harness.run_steps(10);
        show(&mut harness, Page::MergeRequests);
        // The first rows' titles, as far as a narrow column shows them.
        let titles: Vec<String> = harness
            .state()
            .app
            .visible_mrs()
            .take(3)
            .map(|mr| mr.data.title.chars().take(12).collect())
            .collect();
        assert!(!titles.is_empty(), "the demo lists MRs");
        for title in titles {
            assert!(
                harness.query_all_by_label_contains(&title).next().is_some(),
                "a demo MR ({title}…) is on the page"
            );
        }
    });
}

#[tokio::test(flavor = "multi_thread")]
async fn a_narrow_window_draws_every_page_too() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        // The smallest size the window allows (`with_min_inner_size`).
        let mut harness = builder(egui::vec2(960.0, 600.0))
            .build_eframe(move |cc| GuiApp::new(cc, launch, bevel_window::Frame::Desktop));
        harness.run_steps(10);
        for &page in PAGES {
            show(&mut harness, page);
        }
    });
}

/// What a screen reader would announce as a nameless control: a node that
/// takes a click (or focus) but has neither a label nor a value. Per page,
/// with its role and where it is drawn.
fn nameless_controls(harness: &Harness<'_, GuiApp>) -> Vec<String> {
    use egui::accesskit::{Action, Role};
    use egui_kittest::kittest::{by, NodeT};
    harness
        .query_all(by().predicate(move |n| {
            let d = n.data();
            let interactive = d.supports_action(Action::Click);
            let named = n.label().is_some_and(|l| !l.trim().is_empty())
                || n.value().is_some_and(|v| !v.trim().is_empty());
            interactive && !named && !n.is_hidden() && n.role() != Role::Window
        }))
        .map(|node| {
            let n = node.accesskit_node();
            let at = n.bounding_box().map(|r| (r.x0 as i32, r.y0 as i32));
            format!("{:?} at {at:?}", n.role())
        })
        .collect()
}

/// Every page's nameless controls, with those of the shell (on every page:
/// rail, title bar, tabs) apart.
fn nameless_audit(harness: &mut Harness<'_, GuiApp>) -> (Vec<String>, Vec<(Page, Vec<String>)>) {
    let per_page: Vec<(Page, Vec<String>)> = PAGES
        .iter()
        .map(|&page| {
            show(harness, page);
            (page, nameless_controls(harness))
        })
        .collect();
    let shell: Vec<String> = per_page[0]
        .1
        .iter()
        .filter(|c| per_page.iter().all(|(_, cs)| cs.contains(c)))
        .cloned()
        .collect();
    let per_page = per_page
        .into_iter()
        .map(|(page, cs)| {
            (
                page,
                cs.into_iter().filter(|c| !shell.contains(c)).collect(),
            )
        })
        .collect();
    (shell, per_page)
}

/// A screen reader names every control of the shell: the rail's pages, the
/// title bar's buttons, the project tabs.
#[tokio::test(flavor = "multi_thread")]
async fn the_shell_names_every_control_for_a_screen_reader() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = harness(launch);
        harness.run_steps(10);
        let (shell, _) = nameless_audit(&mut harness);
        assert!(
            shell.is_empty(),
            "nameless controls in the shell:\n{}",
            shell.join("\n")
        );
    });
}

/// The screen-reader report of the pages' own controls (rows, chips, cards):
/// `cargo test --all-features nameless_controls_per_page -- --ignored --nocapture`.
/// A report, not a gate yet: most list rows have no accessible name so far.
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn nameless_controls_per_page() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = harness(launch);
        harness.run_steps(10);
        let (shell, per_page) = nameless_audit(&mut harness);
        let mut total = shell.len();
        for (page, controls) in &per_page {
            total += controls.len();
            println!("{page:?}: {}", controls.len());
            for c in controls.iter().take(4) {
                println!("    {c}");
            }
        }
        println!("total: {total}");
    });
}

/// The analyses are kept between frames: a change made in the window without
/// an event (a snooze, here) must still show at once, not when they expire.
#[tokio::test(flavor = "multi_thread")]
async fn a_snooze_shows_at_once_on_the_kept_counts() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = harness(launch);
        harness.run_steps(10);
        let gui = harness.state_mut();
        let before = super::today::waiting_count(gui);
        let item = super::today::collect(gui)
            .0
            .iter()
            .find(|i| {
                i.snoozed.is_none()
                    && matches!(i.kind, super::today::Kind::Review | super::today::Kind::Fix)
            })
            .map(|i| (i.tab, i.id.clone()))
            .expect("the demo has an MR waiting on me");
        gui.edit_tab(item.0, |app| {
            let mr = app
                .mrs
                .iter_mut()
                .find(|m| m.id == item.1)
                .expect("in its tab");
            mr.snooze = Some(crate::snooze::Snooze::new(mr, None));
        });
        assert_eq!(super::today::waiting_count(harness.state()), before - 1);
    });
}

/// Settings › Sync: the way new MRs come in as two choices, and "Track every
/// open MR" asking GitLab at once (the demo answers with its own open MRs).
#[tokio::test(flavor = "multi_thread")]
async fn settings_sync_picks_how_mrs_come_in_and_tracks_the_open_ones() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::by;
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = harness(launch);
        harness.run_steps(10);
        {
            let g = harness.state_mut();
            g.app.input_mode = crate::app::InputMode::Settings;
            g.settings_tab = "Sync".into();
        }
        harness.run_steps(4);
        harness
            .get(
                by().role(Role::Button)
                    .label(crate::i18n::tl("Track every open MR")),
            )
            .click();
        harness.run_steps(6);
        let flash = harness.state().app.flash.as_ref().map(|f| f.text.clone());
        assert_eq!(
            flash.as_deref(),
            Some(crate::i18n::tl("Every open MR is already tracked"))
        );
    });
}

/// Settings › Availability: the absences added, each with its Remove, the
/// form, then the GitLab status source and what its last read found (the
/// demo's statuses: one says away).
#[tokio::test(flavor = "multi_thread")]
async fn settings_availability_lists_the_absences_and_says_what_the_statuses_tell() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::by;
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = harness(launch);
        harness.run_steps(10);
        {
            let g = harness.state_mut();
            g.app.input_mode = crate::app::InputMode::Settings;
            g.settings_tab = super::availability::SETTINGS_TAB.into();
        }
        harness.run_steps(6);
        let read = format!(
            "{} · {}",
            crate::i18n::tf("Read {n} min ago", &[("n", "0")]),
            crate::i18n::tn(1, "{n} status says away", "{n} statuses say away"),
        );
        harness.get(by().label(&read));
        // The demo's team calendar: one absence found, one event naming nobody.
        let calendar = format!(
            "{} · {}",
            crate::i18n::tf("Read {n} min ago", &[("n", "0")]),
            crate::i18n::tn(1, "{n} absence found", "{n} absences found"),
        );
        harness.get(by().label(&calendar));
        let here =
            |h: &egui_kittest::Harness<'_, GuiApp>| super::availability::absences_here(h.state());
        let before = here(&harness);
        assert!(before >= 4, "{before}");
        harness
            .get_all(by().role(Role::Button).label(crate::i18n::tl("Remove")))
            .next()
            .expect("a Remove per absence")
            .click();
        harness.run_steps(4);
        assert_eq!(here(&harness), before - 1);
        // Public holidays: the demo's team in France, one of them in Morocco;
        // the last Remove sends them back to the team's.
        harness.get(by().label("Morocco"));
        let places =
            |h: &egui_kittest::Harness<'_, GuiApp>| super::availability::places_here(h.state());
        assert_eq!(places(&harness), 1);
        harness
            .get_all(by().role(Role::Button).label(crate::i18n::tl("Remove")))
            .last()
            .expect("a Remove for the person working from elsewhere")
            .scroll_to_me();
        harness.run_steps(4);
        harness
            .get_all(by().role(Role::Button).label(crate::i18n::tl("Remove")))
            .last()
            .expect("a Remove for the person working from elsewhere")
            .click();
        harness.run_steps(4);
        assert_eq!(here(&harness), before - 1, "the absences stay");
        assert_eq!(places(&harness), 0);
    });
}

/// Settings › Availability › Team calendar: a keyring that does not answer is
/// said (not "No calendar linked."), and so is a link read over plain http,
/// typed or kept.
#[tokio::test(flavor = "multi_thread")]
async fn settings_availability_says_a_silent_keyring_and_a_link_in_clear() {
    use super::availability::{set_read, CalendarRead};
    use egui::accesskit::Role;
    use egui_kittest::kittest::by;
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = harness(launch);
        harness.run_steps(10);
        {
            let g = harness.state_mut();
            g.app.input_mode = crate::app::InputMode::Settings;
            g.settings_tab = super::availability::SETTINGS_TAB.into();
        }
        harness.run_steps(6);
        let warning = crate::i18n::tl("This link uses http://: it crosses the network unencrypted, and whoever has it reads the calendar. Prefer https://.");
        assert!(harness.query(by().label(warning)).is_none());

        let silent = || CalendarRead::NoKeyring("keyring: locked".into());
        set_read(
            harness.state_mut(),
            silent(),
            "http://cal.example.org/x.ics",
        );
        harness.run_steps(4);
        let not_read = crate::i18n::tf("Not read: {error}", &[("error", "keyring: locked")]);
        harness.get(by().label(&not_read));
        harness.get(by().label(warning));
        let no_link = crate::i18n::tl("No calendar linked.");
        assert!(harness.query(by().label(no_link)).is_none());

        let read = |in_clear| CalendarRead::Read {
            events: Vec::new(),
            in_clear,
        };
        set_read(harness.state_mut(), read(true), "");
        harness.run_steps(4);
        harness.get(by().label(warning));
        set_read(
            harness.state_mut(),
            read(true),
            "https://cal.example.org/x.ics",
        );
        harness.run_steps(4);
        assert!(harness.query(by().label(warning)).is_none());

        // Retry reads again: the demo's calendar answers.
        set_read(harness.state_mut(), silent(), "");
        harness.run_steps(4);
        // The last one: the title bar behind has its own.
        let retry = || by().role(Role::Button).label(crate::i18n::tl("Retry"));
        let last = harness.get_all(retry()).last().expect("a Retry");
        last.scroll_to_me();
        harness.run_steps(4);
        let last = harness.get_all(retry()).last().expect("a Retry");
        last.click();
        harness.run_steps(6);
        assert!(harness.query(by().label(&not_read)).is_none());
    });
}

/// Retro's team notes: "+ Add" opens a field, Enter keeps the note, its ×
/// removes it (the demo's stay in memory).
#[tokio::test(flavor = "multi_thread")]
async fn retro_team_notes_are_added_with_enter_and_removed_with_their_cross() {
    use super::retro::{written, Kind};
    use egui::accesskit::Role;
    use egui_kittest::kittest::by;
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = builder(egui::vec2(1440.0, 1300.0))
            .build_eframe(move |cc| GuiApp::new(cc, launch, bevel_window::Frame::Desktop));
        harness.run_steps(10);
        harness.state_mut().open_page(Page::Retro);
        harness.run_steps(6);
        assert_eq!(written(harness.state(), "v2.3.0").len(), 3);
        let add = format!("+ {}", crate::i18n::tl("Add"));
        harness
            .get_all(by().label(&add))
            .next()
            .expect("an Add per column")
            .click();
        harness.run_steps(3);
        harness
            .get(by().label(crate::i18n::tl("A note, then Enter")))
            .type_text("Demo on Friday");
        harness.run_steps(1);
        harness.key_press(egui::Key::Enter);
        harness.run_steps(3);
        let notes = written(harness.state(), "v2.3.0");
        assert!(
            notes.contains(&(Kind::Keep, "Demo on Friday".to_string())),
            "{notes:?}"
        );
        harness
            .get_all(
                by().role(Role::Button)
                    .label(crate::i18n::tl("Remove the note")),
            )
            .next()
            .expect("a cross per note")
            .click();
        harness.run_steps(3);
        assert_eq!(written(harness.state(), "v2.3.0").len(), 3);
    });
}

/// Settings › About: reached from its entry at the foot of the settings' side,
/// drawn in both themes; "Copy details" says it copied.
#[tokio::test(flavor = "multi_thread")]
async fn settings_about_shows_the_build_and_copies_the_details() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::by;
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = harness(launch);
        harness.run_steps(10);
        {
            let g = harness.state_mut();
            g.app.input_mode = crate::app::InputMode::Settings;
            g.settings_tab = "Sync".into();
        }
        harness.run_steps(4);
        harness
            .get(by().label(crate::i18n::tl("About")).role(Role::Tab))
            .click();
        harness.run_steps(6);
        assert_eq!(harness.state().settings_tab, dialogs::about::ABOUT);
        for theme in super::themes::ThemeId::all() {
            harness.state_mut().set_theme(theme);
            harness.run_steps(4);
        }
        harness
            .get(
                by().role(Role::Button)
                    .label(crate::i18n::tl("Copy details")),
            )
            .click();
        harness.run_steps(4);
        let flash = harness.state().app.flash.as_ref().map(|f| f.text.clone());
        assert_eq!(flash.as_deref(), Some(crate::i18n::tl("Details copied")));
    });
}

/// GitLab and the ticket tracker refusing their keys: a banner each over the
/// table, and "Replace the token" opens the form to type a new one.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_key_says_so_and_opens_the_form_to_replace_it() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::by;
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = harness(launch);
        harness.run_steps(10);
        {
            let g = harness.state_mut();
            g.app.token_refused = true;
            g.app.tracker_key_refused = true;
        }
        show(&mut harness, Page::MergeRequests);
        for theme in super::themes::ThemeId::all() {
            harness.state_mut().set_theme(theme);
            harness.run_steps(4);
        }
        harness
            .get(
                by().role(Role::Button)
                    .label(crate::i18n::tl("Replace the token")),
            )
            .click();
        harness.run_steps(6);
        let mode = harness.state().wizard.as_ref().map(|f| f.mode().clone());
        assert!(matches!(
            mode,
            Some(setup::Mode::Replace {
                kind: setup::Kind::Gitlab,
                ..
            })
        ));
    });
}

/// The project picker: a row shows Edit and Remove under the pointer; Remove
/// asks first, saying the local data goes for good (the demo deletes nothing).
#[tokio::test(flavor = "multi_thread")]
async fn a_project_is_edited_or_removed_from_the_picker_after_a_confirmation() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::by;
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = harness(launch);
        harness.run_steps(10);
        let billing = crate::storage::ProjectEntry {
            name: Some("Billing API".into()),
            gitlab_url: "https://gitlab.example.com".into(),
            project_id: "billing/api".into(),
            ..Default::default()
        };
        {
            let g = harness.state_mut();
            g.app.project_picker = vec![g.app.project_settings.clone(), billing];
            g.app.input_mode = crate::app::InputMode::ProjectPicker;
        }
        harness.run_steps(4);
        harness
            .get(by().role(Role::Button).label("Billing API"))
            .hover();
        harness.run_steps(4);
        harness
            .get(by().role(Role::Button).label(crate::i18n::tl("Remove")))
            .click();
        harness.run_steps(4);
        assert!(harness.state().removing.is_some());
        // The token no other project uses: a box, off, that a click ticks.
        harness
            .get(
                by().role(Role::CheckBox)
                    .label(crate::i18n::tl("Also delete the GitLab token")),
            )
            .click();
        harness.run_steps(2);
        assert!(harness
            .state()
            .removing
            .as_ref()
            .is_some_and(|r| r.forget.gitlab));
        harness
            .get(
                by().role(Role::Button)
                    .label(crate::i18n::tl("Remove for good")),
            )
            .click();
        harness.run_steps(4);
        assert!(harness.state().removing.is_none());
        let flash = harness.state().app.flash.as_ref().map(|f| f.text.clone());
        assert_eq!(
            flash.as_deref(),
            Some(crate::i18n::tl("The demo changes nothing on disk."))
        );

        harness
            .get(by().role(Role::Button).label("Billing API"))
            .hover();
        harness.run_steps(4);
        harness
            .get(by().role(Role::Button).label(crate::i18n::tl("Edit")))
            .click();
        harness.run_steps(6);
        let mode = harness.state().wizard.as_ref().map(|f| f.mode().clone());
        assert!(matches!(mode, Some(setup::Mode::Edit { .. })));
    });
}

#[tokio::test(flavor = "multi_thread")]
async fn the_tracker_page_draws_each_milestone_and_the_board() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = harness(launch);
        harness.run_steps(10);
        show(&mut harness, Page::Tracker);
        // A ticket's line is named for screen readers: its id and subject.
        assert!(
            harness.query_by_label_contains("#4350").is_some(),
            "the journey names its tickets"
        );
        let milestones: Vec<String> = {
            let app = &harness.state().app;
            let mut found: Vec<String> = app
                .mrs
                .iter()
                .filter(|mr| mr.linked_ticket.is_some())
                .filter_map(|mr| mr.milestone.clone())
                .collect();
            found.sort();
            found.dedup();
            found
        };
        assert!(!milestones.is_empty(), "the demo's tickets have milestones");
        let mut scopes: Vec<tracker::Scope> = milestones
            .into_iter()
            .map(tracker::Scope::Milestone)
            .collect();
        scopes.push(tracker::Scope::NoMilestone);
        scopes.push(tracker::Scope::All);
        // Wide, then narrow: the band's rings go under its text, the time card
        // under the band.
        for size in [egui::vec2(1440.0, 900.0), egui::vec2(760.0, 700.0)] {
            harness.set_size(size);
            for board in [false, true] {
                for scope in &scopes {
                    let gui = harness.state_mut();
                    gui.tracker_board = board;
                    gui.tracker_scope = scope.clone();
                    harness.run_steps(3);
                    assert_eq!(harness.state().page(), Page::Tracker);
                }
            }
        }
    });
}

/// The Environments page's "Delivery note" opens its panel: the branch named,
/// every period and choice drawn, and Copy puts the note on the clipboard.
#[tokio::test(flavor = "multi_thread")]
async fn the_delivery_note_opens_from_environments_and_copies() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::{by, NodeT};
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = harness(launch);
        harness.run_steps(10);
        show(&mut harness, Page::Environments);
        harness
            .get(
                by().role(Role::Button)
                    .label(crate::i18n::tl("Delivery note")),
            )
            .click();
        harness.run_steps(6);
        // Another branch is picked from the list inside the panel, which stays
        // open (the list's popup used to take the panel's place and close it).
        harness
            .get(by().role(Role::ComboBox).label(crate::i18n::tl("Branch")))
            .click();
        harness.run_steps(4);
        let option = harness
            .get_all(by().role(Role::ListBoxOption))
            .find(|o| !o.accesskit_node().is_selected().unwrap_or(false))
            .expect("another branch to pick");
        let picked = option.accesskit_node().label().unwrap_or_default();
        option.click();
        harness.run_steps(4);
        assert_eq!(
            harness.state().delivery_note.branch.as_deref(),
            Some(picked.as_str())
        );
        harness.get(by().role(Role::Button).label(crate::i18n::tl("Copy")));
        for period in delivery_note::Period::ALL {
            harness.state_mut().delivery_note.settings.period = period;
            harness.run_steps(2);
        }
        harness.state_mut().delivery_note.settings.grouping = delivery_note::Grouping::TicketType;
        harness.run_steps(2);
        harness
            .get(by().role(Role::Button).label(crate::i18n::tl("Copy")))
            .click();
        harness.run_steps(4);
        let flash = harness.state().app.flash.as_ref().map(|f| f.text.clone());
        assert_eq!(
            flash.as_deref(),
            Some(crate::i18n::tl("Delivery note copied as Markdown"))
        );
    });
}

/// Team › Code knowledge lists the demo's folders by how many people know
/// them, names each row for screen readers, and a click shows the folder.
#[tokio::test(flavor = "multi_thread")]
async fn team_code_knowledge_lists_the_folders_few_people_know() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::by;
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = harness(launch);
        harness.run_steps(10);
        show(&mut harness, Page::Team);
        harness.state_mut().team.view = team::View::Knowledge;
        harness.run_steps(8);
        harness
            .get(
                by().role(Role::Button)
                    .label_contains("src/billing/invoices/ ·"),
            )
            .click();
        harness.run_steps(4);
        assert_eq!(
            harness.state().team.area.as_deref(),
            Some("src/billing/invoices/")
        );
        // The demo opens with its carriers unfolded: fold them, then unfold.
        let project = harness.state().app.project_id.clone();
        harness.get_by_label("Fold src/carriers/").click();
        harness.run_steps(3);
        assert!(harness
            .query(
                by().role(Role::Button)
                    .label_contains("src/carriers/dhl/ ·")
            )
            .is_none());
        let unfolded = |h: &Harness<'_, GuiApp>| h.state().team.unfolded.get(&project).cloned();
        assert!(!unfolded(&harness).unwrap().contains("src/carriers/"));
        harness.get_by_label("Unfold src/carriers/").click();
        harness.run_steps(3);
        harness.get(
            by().role(Role::Button)
                .label_contains("src/carriers/dhl/ ·"),
        );
        // Folding src/ folds what is under it too.
        harness.get_by_label("Fold src/").click();
        harness.run_steps(3);
        assert!(unfolded(&harness).unwrap().is_empty());
        // Where to dig: the way to the folders few people know, unfolded.
        harness.state_mut().team.at_risk = true;
        harness.run_steps(4);
        harness.get(
            by().role(Role::Button)
                .label_contains("src/carriers/dhl/ ·"),
        );
        assert!(harness
            .query(by().role(Role::Button).label_contains("src/api/ ·"))
            .is_none());
        for theme in super::themes::ThemeId::all() {
            harness.state_mut().set_theme(theme);
            harness.run_steps(3);
        }
    });
}

/// Retro › F5 presents the retro full screen: the arrows move, N goes to the
/// team notes, Esc gives the page back.
#[tokio::test(flavor = "multi_thread")]
async fn a_retro_is_presented_slide_by_slide_with_its_team_notes() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = harness(launch);
        harness.run_steps(10);
        show(&mut harness, Page::Retro);
        harness.key_press(egui::Key::F5);
        harness.run_steps(4);
        assert_eq!(harness.state().retro.show, Some(0));
        harness.get_by_label("v2.3.0");
        harness.key_press(egui::Key::ArrowRight);
        harness.run_steps(3);
        assert_eq!(harness.state().retro.show, Some(1));
        harness.event(egui::Event::Text("n".into()));
        harness.run_steps(3);
        assert_eq!(harness.state().retro.show, Some(3));
        harness.get_by_label("Merge approved MRs the same day");
        for theme in super::themes::ThemeId::all() {
            harness.state_mut().set_theme(theme);
            harness.run_steps(3);
        }
        harness.key_press(egui::Key::Escape);
        harness.run_steps(3);
        assert!(harness.state().retro.show.is_none());
        harness.get_by_label("Present");
    });
}

/// Milestones › Present shows the milestone full screen: the arrows move
/// between its slides, N hides the notes, Esc gives the page back.
#[tokio::test(flavor = "multi_thread")]
async fn a_milestone_is_presented_slide_by_slide() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = harness(launch);
        harness.run_steps(10);
        harness.state_mut().milestones.selected = Some("Security audit".into());
        show(&mut harness, Page::Milestones);
        harness.get_by_label("Present").click();
        harness.run_steps(4);
        let shown = harness.state().present.show.clone();
        assert_eq!(
            shown.map(|s| (s.milestone, s.slide)),
            Some(("Security audit".to_string(), 0))
        );
        harness.get_by_label_contains("ticket delivered to");
        // The branch counted can be picked: an earlier one, then back.
        harness.get_by_label("development").click();
        harness.run_steps(3);
        let branch = harness
            .state()
            .present
            .show
            .as_ref()
            .map(|s| s.branch.clone());
        assert_eq!(branch.as_deref(), Some("main"));
        harness.get_by_label("production").click();
        harness.run_steps(3);
        harness.key_press(egui::Key::ArrowRight);
        harness.run_steps(3);
        assert_eq!(
            harness.state().present.show.as_ref().map(|s| s.slide),
            Some(1)
        );
        harness.get_by_label("Notes");
        harness.event(egui::Event::Text("n".into()));
        harness.run_steps(3);
        assert!(!harness.state().present.notes_shown);
        assert!(harness.query_by_label("Notes").is_none());
        for theme in super::themes::ThemeId::all() {
            harness.state_mut().set_theme(theme);
            harness.run_steps(3);
        }
        harness.key_press(egui::Key::Escape);
        harness.run_steps(3);
        assert!(harness.state().present.show.is_none());
        harness.get_by_label("Present");
    });
}

/// A dialog opened over the stats (settings, help…) leaves them behind it, and closing it
/// brings them back; closing the stats still goes back to the page under them.
#[cfg(feature = "stats")]
#[tokio::test(flavor = "multi_thread")]
async fn a_dialog_over_the_stats_keeps_them_behind_it() {
    use crate::app::InputMode;
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = harness(launch);
        harness.run_steps(4);
        harness.state_mut().open_page(Page::Cockpit);
        harness.state_mut().open_page(Page::Stats);
        harness.run_steps(2);
        assert_eq!(harness.state().page(), Page::Stats);
        harness
            .state_mut()
            .pending
            .push(crate::actions::Action::OpenSettings);
        harness.run_steps(2);
        assert_eq!(harness.state().app.input_mode, InputMode::Settings);
        assert_eq!(
            harness.state().page(),
            Page::Stats,
            "the stats stay behind the settings"
        );
        harness.state_mut().app.input_mode = InputMode::Normal;
        harness.run_steps(2);
        assert_eq!(
            harness.state().app.input_mode,
            InputMode::Stats,
            "back on the stats"
        );
        harness.state_mut().app.input_mode = InputMode::Normal;
        harness.run_steps(2);
        assert_eq!(
            harness.state().page(),
            Page::Cockpit,
            "closing the stats goes back"
        );
        // Both in one frame (`g` then `,`).
        harness
            .state_mut()
            .pending
            .push(crate::actions::Action::OpenStats);
        harness
            .state_mut()
            .pending
            .push(crate::actions::Action::OpenSettings);
        harness.run_steps(2);
        assert_eq!(harness.state().page(), Page::Stats, "in one frame too");
    });
}
