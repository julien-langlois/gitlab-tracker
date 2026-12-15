//! The rail, rendered headless: its pages per persona, its expanded form,
//! and how it fits a short window.

use super::*;

/// A persona shapes the rail; Settings › Pages shows a page on top of it (not
/// hiding the start page, greyed), Save applies it, and Ctrl+K shows a hidden
/// page in the rail again.
#[tokio::test(flavor = "multi_thread")]
async fn a_persona_shapes_the_rail_and_its_pages_change_from_the_settings_and_ctrl_k() {
    use super::persona::{Persona, Rail, Start};
    use egui::accesskit::Role;
    use egui_kittest::kittest::by;
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = harness(launch);
        harness.run_steps(10);
        let rail = Rail {
            persona: Persona::ReleaseManager,
            start: Start::Persona,
            ..Rail::default()
        };
        {
            let g = harness.state_mut();
            g.rail = rail.clone();
            g.rail_draft = rail;
            g.app.input_mode = crate::app::InputMode::Settings;
            g.settings_tab = "Pages".into();
        }
        harness.run_steps(4);
        // By their names in the window's language, as a screen reader reads them.
        let page = |key| super::persona::page_label(key);
        harness
            .get(by().role(Role::CheckBox).label(page("overlaps")))
            .click();
        // The start page's switch is greyed: a click leaves it on.
        harness
            .get(by().role(Role::CheckBox).label(page("cockpit")))
            .click();
        harness.run_steps(3);
        assert!(harness.state().rail_draft.shows("overlaps"));
        assert!(harness.state().rail_draft.shows("cockpit"));
        assert!(
            !harness.state().rail.shows("overlaps"),
            "applied on Save only"
        );
        harness
            .get(by().role(Role::Button).label(crate::i18n::tl("Save")))
            .click();
        harness.run_steps(3);
        assert!(harness.state().rail.shows("overlaps"));
        assert!(harness.state().rail.customised());

        // Hidden again, then shown from Ctrl+K.
        {
            let g = harness.state_mut();
            g.rail.toggle("overlaps");
            g.rail_draft = g.rail.clone();
            g.palette = Some(super::palette::Palette::with_query(crate::i18n::tl(
                "Overlaps",
            )));
        }
        harness.run_steps(3);
        harness
            .get(
                by().role(Role::Button)
                    .label(crate::i18n::tl("Show in the rail")),
            )
            .click();
        harness.run_steps(3);
        assert!(harness.state().rail.shows("overlaps"));
    });
}

/// The rail's button at the bottom expands it: each page's name beside its
/// icon and each role's full name on its band, on a window too short for the
/// narrow rail's captions; Ctrl+B brings it back to its icons.
#[tokio::test(flavor = "multi_thread")]
async fn the_rail_expands_from_its_button_and_collapses_with_ctrl_b() {
    use super::persona::{Persona, Rail, Start};
    use egui::accesskit::Role;
    use egui_kittest::kittest::by;
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = builder(egui::vec2(1280.0, 900.0))
            .build_eframe(move |cc| GuiApp::new(cc, launch, bevel_window::Frame::Desktop));
        harness.run_steps(10);
        {
            let g = harness.state_mut();
            g.rail = Rail {
                persona: Persona::Everything,
                start: Start::Persona,
                ..Rail::default()
            };
            g.rail_draft = g.rail.clone();
        }
        harness.run_steps(4);
        assert!(!harness.state().rail.expanded, "collapsed by default");
        harness
            .get(
                by().role(Role::Button)
                    .label(crate::i18n::tl("Expand the rail")),
            )
            .click();
        harness.run_steps(4);
        assert!(harness.state().rail.expanded);
        assert!(harness.state().rail_draft.expanded, "kept by the settings");
        // Its button now collapses it; every page stays one click away.
        assert!(harness
            .query_by_label(crate::i18n::tl("Collapse the rail"))
            .is_some());
        harness
            .get(
                by().role(Role::Button)
                    .label(super::shell::rail_name(Page::Cockpit)),
            )
            .click();
        harness.run_steps(4);
        assert_eq!(harness.state().page(), Page::Cockpit);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::B);
        harness.run_steps(4);
        assert!(!harness.state().rail.expanded);
        assert!(harness
            .query_by_label(crate::i18n::tl("Expand the rail"))
            .is_some());
    });
}

/// Every page in a short window, names asked for: the rail falls back to
/// icons, then scrolls; its last page and the settings stay one click away.
#[tokio::test(flavor = "multi_thread")]
async fn a_full_rail_on_a_short_window_scrolls_and_keeps_every_page() {
    use super::persona::{Persona, Rail, Start};
    use egui::accesskit::Role;
    use egui_kittest::kittest::by;
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = builder(egui::vec2(960.0, 600.0))
            .build_eframe(move |cc| GuiApp::new(cc, launch, bevel_window::Frame::Desktop));
        harness.run_steps(10);
        {
            let g = harness.state_mut();
            g.rail = Rail {
                persona: Persona::Everything,
                start: Start::Persona,
                names: true,
                ..Rail::default()
            };
            g.rail_draft = g.rail.clone();
        }
        harness.run_steps(4);
        // The last group's page, below the fold, is reached from the keyboard.
        harness
            .get(
                by().role(Role::Button)
                    .label(super::shell::rail_name(Page::Cockpit)),
            )
            .focus();
        harness.run_steps(2);
        harness.key_press(egui::Key::Enter);
        harness.run_steps(4);
        assert_eq!(harness.state().page(), Page::Cockpit);
        assert!(harness
            .query_by_label(crate::i18n::tl("Settings"))
            .is_some());
    });
}
