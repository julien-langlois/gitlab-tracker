//! The bevel kit's controls where the window uses them: what a click and a key do.

use super::*;
use crate::app::InputMode;
use crate::i18n::tl;
use egui::accesskit::Role;
use egui::Key;
use egui_kittest::kittest::{by, NodeT, Queryable};

async fn with(test: impl FnOnce(Harness<'static, GuiApp>)) {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut h = harness(launch);
        h.run_steps(10);
        test(h);
    });
}

fn right_click(h: &mut Harness<'_, GuiApp>, at: egui::Pos2) {
    for pressed in [true, false] {
        h.event(egui::Event::PointerMoved(at));
        h.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: Default::default(),
        });
        h.run_steps(2);
    }
    h.run_steps(3);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_context_menu_opens_at_the_pointer_and_works_with_the_keyboard() {
    with(|mut h| {
        show(&mut h, Page::MergeRequests);
        let mr = h.state().app.visible_mrs().skip(1).find(|mr| !mr.flagged);
        let (id, title) = mr.map(|mr| (mr.id.clone(), mr.title.clone())).unwrap();
        let at = h.get_by_label(&format!("!{id}")).rect().center();
        right_click(&mut h, at);
        let item = |label: &'static str| by().role(Role::MenuItem).label(label);
        let first = h.get(item(tl("Open in GitLab"))).rect();
        assert!(
            first.left() > at.x - 1.0 && first.top() > at.y,
            "{first:?} {at:?}"
        );
        assert!(
            h.query_all_by_label(&title).count() >= 1,
            "headed by the MR"
        );
        // Its page, GitLab, its link, the clone command, then the flag.
        for _ in 0..4 {
            h.key_press(Key::ArrowDown);
            h.run_steps(2);
        }
        assert!(h.get(item("Flag")).is_focused());
        h.key_press(Key::Enter);
        h.run_steps(4);
        assert!(h.state().app.mrs.iter().any(|mr| mr.id == id && mr.flagged));
        assert!(h.query(item("Flag")).is_none(), "a pick closes it");
        right_click(&mut h, at);
        assert!(h.query(item("Unflag")).is_some());
        h.key_press(Key::Escape);
        h.run_steps(4);
        assert!(h.query(item("Unflag")).is_none());
        // From the keyboard: Tab from the toolbar to the row, then the menu key.
        h.get(by().role(Role::Button).label(tl("Export"))).focus();
        h.step();
        let on_the_row = (0..90).any(|_| {
            h.key_press(Key::Tab);
            h.step();
            let focus = h.ctx.memory(|m| m.focused());
            focus
                .and_then(|id| h.ctx.read_response(id))
                .is_some_and(|r| r.rect.contains(at) && r.rect.width() > 300.0)
        });
        assert!(on_the_row, "Tab reaches the row");
        h.key_press_modifiers(egui::Modifiers::SHIFT, Key::F10);
        h.run_steps(4);
        assert!(h.query(item("Unflag")).is_some(), "Shift+F10 opens it");
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_settings_cancel_with_escape_the_cross_and_the_button() {
    with(|mut h| {
        for how in ["Escape", "Close", "Cancel"] {
            h.state_mut().app.input_mode = InputMode::Settings;
            h.run_steps(4);
            match how {
                "Escape" => h.key_press(Key::Escape),
                name => h.get(by().role(Role::Button).label(tl(name))).click(),
            }
            h.run_steps(4);
            assert_eq!(h.state().app.input_mode, InputMode::Normal, "{how}");
        }
        h.state_mut().app.input_mode = InputMode::Settings;
        h.run_steps(4);
        h.get(by().role(Role::Button).label(tl("Save"))).click();
        h.run_steps(4);
        assert_eq!(h.state().app.input_mode, InputMode::Normal, "Save");
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_mr_pages_tabs_follow_a_click_and_the_arrows() {
    with(|mut h| {
        h.set_size(egui::vec2(1600.0, 4000.0));
        show(&mut h, Page::Mr);
        let tab = |label: &'static str| by().role(Role::Tab).label(label);
        h.get(tab(tl("Commits"))).click();
        h.run_steps(4);
        assert_eq!(h.state().mr_tab, mr_page::Tab::Commits);
        h.get(tab(tl("Commits"))).focus();
        h.run_steps(2);
        h.key_press(Key::ArrowRight);
        h.run_steps(4);
        assert_eq!(h.state().mr_tab, mr_page::Tab::Pipelines);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_stand_ups_chevron_opens_its_panel_and_its_main_half_copies() {
    with(|mut h| {
        show(&mut h, Page::Today);
        let chevron = tl("Pick the period, the sections and the format");
        let periods = h.query_all_by_label(tl("Plain text")).count();
        h.get(by().role(Role::Button).label(chevron)).click();
        h.run_steps(4);
        assert!(
            h.query_all_by_label(tl("Plain text")).count() > periods,
            "the panel is open"
        );
        h.key_press(Key::Escape);
        h.run_steps(4);
        assert_eq!(h.query_all_by_label(tl("Plain text")).count(), periods);
        assert!(h.state().standup.last_copied.is_none());
        h.get(by().role(Role::Button).label(tl("Copy my stand-up")))
            .click();
        h.run_steps(4);
        assert!(h.state().standup.last_copied.is_some());
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_side_rows_check_box_and_switch_flip_from_the_keyboard_too() {
    with(|mut h| {
        show(&mut h, Page::Journal);
        let pipelines = by().role(Role::CheckBox).label(tl("Pipelines"));
        h.get(pipelines).click();
        h.run_steps(4);
        assert_eq!(h.state().journal.hidden.len(), 1);
        h.get(by().role(Role::CheckBox).label(tl("Pipelines")))
            .focus();
        h.run_steps(2);
        h.key_press(Key::Space);
        h.run_steps(4);
        assert!(h.state().journal.hidden.is_empty());
        h.get(by().role(Role::Switch).label(tl("Hide the bots")))
            .click();
        h.run_steps(4);
        let on = h.get(by().role(Role::Switch).label(tl("Hide the bots")));
        assert_eq!(
            on.accesskit_node().toggled(),
            Some(egui::accesskit::Toggled::True)
        );
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_branchs_role_badge_opens_its_menu() {
    with(|mut h| {
        h.state_mut().app.read_only = false;
        h.set_size(egui::vec2(1600.0, 2000.0));
        show(&mut h, Page::MergeRequests);
        h.get(by().role(Role::Button).label(tl("Production")))
            .click();
        h.run_steps(4);
        let role = by().role(Role::MenuItemRadio).label(tl("Production"));
        assert!(h.query(role).is_some());
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_steps_of_a_stack_are_copied_whole() {
    with(|mut h| {
        h.set_size(egui::vec2(1600.0, 3000.0));
        show(&mut h, Page::Stacks);
        let steps = h
            .query_all(by().role(Role::Button).label(tl("Copy")))
            .next();
        steps.expect("the commands of a stack").click();
        // The press and the release may land in two frames.
        let copied = (0..4).find_map(|_| {
            h.step();
            let commands = &h.output().platform_output.commands;
            commands.iter().find_map(|c| match c {
                egui::OutputCommand::CopyText(text) => Some(text.clone()),
                _ => None,
            })
        });
        let copied = copied.expect("a click copies");
        assert!(copied.starts_with("git fetch origin") && copied.lines().count() > 3);
    })
    .await;
}
