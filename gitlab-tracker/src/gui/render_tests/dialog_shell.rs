//! The dialogs: each is announced by its title, and its buttons close it.

use super::*;
use crate::app::InputMode;
use crate::i18n::tl;
use egui::accesskit::Role;
use egui_kittest::kittest::by;

/// Checks that the dialog named `title` opens at its size, not growing to it, then
/// clicks the footer's `button`: it closes.
fn closes(harness: &mut Harness<'_, GuiApp>, title: &str, button: &str) {
    harness.run_steps(4);
    let dialog = || by().role(Role::Dialog).label(title);
    assert!(harness.query(dialog()).is_some(), "{title} is announced");
    let at = |harness: &Harness<'_, GuiApp>| {
        let found = harness.get_all(by().role(Role::Button).label(button));
        found.last().expect("its button").rect()
    };
    let early = at(harness);
    harness.run_steps(8);
    assert_eq!(early, at(harness), "{title} opens at its size");
    harness
        .get_all(by().role(Role::Button).label(button))
        .last()
        .expect("its button")
        .click();
    harness.run_steps(4);
    assert!(harness.query(dialog()).is_none(), "{button} closes {title}");
}

#[tokio::test(flavor = "multi_thread")]
async fn every_dialog_is_named_and_its_button_closes_it() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = harness(launch);
        harness.run_steps(10);
        show(&mut harness, Page::MergeRequests);
        for (mode, title, button) in [
            (InputMode::ColumnPicker, "Columns", "Done"),
            (InputMode::ProjectPicker, "Projects", "Close"),
            (InputMode::Help, "Keyboard shortcuts", "Close"),
            (InputMode::LogTime, "Log time", "Cancel"),
        ] {
            harness.state_mut().app.input_mode = mode;
            closes(&mut harness, tl(title), tl(button));
        }
        views::ask_to_save(harness.state_mut());
        closes(&mut harness, tl("Save as a view"), tl("Cancel"));
        views::ask_to_import(harness.state_mut());
        closes(&mut harness, tl("Import views"), tl("Cancel"));
        let ctx = harness.ctx.clone();
        let config = crate::changelog::demo_config();
        changelog::open(harness.state_mut(), &ctx, config, "2.5.0");
        closes(&mut harness, tl("Changelog"), tl("Close"));
    });
}

/// A name typed and Enter: the view is saved, with what the dialog holds.
#[tokio::test(flavor = "multi_thread")]
async fn a_view_is_saved_from_its_dialog_with_enter() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = harness(launch);
        harness.run_steps(10);
        show(&mut harness, Page::MergeRequests);
        views::ask_to_save(harness.state_mut());
        harness.run_steps(4);
        harness.event(egui::Event::Text("Payments".into()));
        harness.run_steps(2);
        harness.key_press(egui::Key::Enter);
        harness.run_steps(4);
        let saved = harness.state().app.project_settings.views.clone();
        assert!(saved.iter().any(|v| v.name == "Payments"), "{saved:?}");
        let title = by().role(Role::Dialog).label(tl("Save as a view"));
        assert!(harness.query(title).is_none(), "saved, it closes");
    });
}
