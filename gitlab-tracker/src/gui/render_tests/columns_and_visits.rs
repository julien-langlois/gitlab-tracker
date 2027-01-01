//! The table's columns moved and resized, an MR taken off the list and back,
//! and what is new since the last visit.

use super::hovering::{drawn, on_the_table};
use super::*;
use crate::i18n::tl;
use egui::accesskit::Role;
use egui::{Event, Modifiers, PointerButton};
use egui_kittest::kittest::{by, Queryable};

fn head(h: &Harness<'_, GuiApp>, name: &'static str) -> egui::Rect {
    h.get(by().role(Role::Button).label(tl(name))).rect()
}

fn drag(h: &mut Harness<'_, GuiApp>, from: egui::Pos2, to: egui::Pos2) {
    let press = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    h.event(Event::PointerMoved(from));
    h.run_steps(1);
    h.event(press(from, true));
    h.run_steps(1);
    for step in 1..=4 {
        h.event(Event::PointerMoved(
            from + (to - from) * (step as f32 / 4.0),
        ));
        h.run_steps(1);
    }
    h.event(press(to, false));
    h.run_steps(3);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_column_follows_its_edge_and_its_name() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let (mut h, _) = on_the_table(launch);
        h.set_size(egui::vec2(2400.0, 900.0));
        h.run_steps(4);
        let before = head(&h, "Effort");
        let edge = before.left_center() - egui::vec2(4.0, 0.0);
        drag(&mut h, edge, edge - egui::vec2(40.0, 0.0));
        let wider = head(&h, "Effort");
        assert!(
            (wider.width() - before.width() - 40.0).abs() <= 1.0,
            "{wider:?}"
        );
        assert_eq!(wider.right(), before.right(), "the title gives the room");
        // However far, the title keeps its room and no column goes.
        let shown = h.state().shown_columns.clone();
        let edge = wider.left_center() - egui::vec2(4.0, 0.0);
        drag(&mut h, edge, egui::pos2(20.0, edge.y));
        assert_eq!(h.state().shown_columns, shown);
        let edge = head(&h, "Effort").left_center() - egui::vec2(4.0, 0.0);
        h.event(Event::PointerMoved(edge));
        h.run_steps(1);
        // The steps are a quarter of a second apart.
        h.ctx
            .options_mut(|o| o.input_options.max_double_click_delay = 2.0);
        for pressed in [true, false, true, false] {
            h.event(Event::PointerButton {
                pos: edge,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
        h.run_steps(3);
        assert_eq!(head(&h, "Effort").width(), before.width(), "double click");

        let to = head(&h, "Next step").left_center() + egui::vec2(6.0, 0.0);
        let from = head(&h, "Effort").center();
        drag(&mut h, from, to);
        assert!(head(&h, "Effort").left() < head(&h, "Next step").left());
        // And back, from the menu, with the keyboard.
        h.get(by().role(Role::Button).label(tl("Effort"))).focus();
        h.run_steps(2);
        h.key_press(egui::Key::Enter);
        h.run_steps(3);
        h.get(by().role(Role::MenuItem).label(tl("Reset every column")))
            .click();
        h.run_steps(4);
        assert!(h.state().column_layout.is_default());
        assert_eq!(head(&h, "Effort"), before);
    });
}

#[tokio::test(flavor = "multi_thread")]
async fn an_mr_taken_off_the_list_comes_back_where_it_was() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let (mut h, _) = on_the_table(launch);
        let order = |h: &Harness<'_, GuiApp>| -> Vec<String> {
            h.state().app.mrs.iter().map(|m| m.id.clone()).collect()
        };
        let before = order(&h);
        let gone: Vec<String> = [3, 1, 6].iter().map(|i| before[*i].clone()).collect();
        h.state_mut()
            .pending
            .push(crate::actions::Action::StopTracking(gone.clone()));
        h.run_steps(5);
        assert_eq!(order(&h).len(), before.len() - 3);
        h.get_by_label(tl("Undo")).click();
        h.run_steps(5);
        assert_eq!(order(&h), before);
        assert!(h.state().app.dismissed_mr_ids.is_empty());
        assert!(
            !drawn(&h).iter().any(|t| t == tl("Undo")),
            "nothing left to undo"
        );

        h.key_press(egui::Key::Delete);
        h.run_steps(5);
        assert_eq!(order(&h).len(), before.len() - 1);
        h.key_press_modifiers(Modifiers::COMMAND, egui::Key::Z);
        h.run_steps(5);
        assert_eq!(order(&h), before);
    });
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_new_is_said_while_the_page_is_open_and_seen_afterwards() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let (mut h, _) = on_the_table(launch);
        let news = |h: &Harness<'_, GuiApp>, id: &str| {
            let app = &h.state().app;
            app.news(app.mrs.iter().find(|m| m.id == id).unwrap())
                .is_some()
        };
        let id = {
            let app = &h.state().app;
            let mut mrs = app.visible_mrs();
            mrs.find(|m| app.news(m).is_some()).unwrap().id.clone()
        };
        let banner = |h: &Harness<'_, GuiApp>| {
            let start = tl("Since your last visit, {when}:");
            let start = start.split('{').next().unwrap();
            drawn(h).iter().any(|t| t.starts_with(start))
        };
        h.state_mut().open_mr(&id);
        h.run_steps(5);
        assert!(!news(&h, &id), "opening it is a visit");
        assert!(banner(&h), "and what was new stays said");
        show(&mut h, Page::MergeRequests);
        h.run_steps(3);
        h.state_mut().open_mr(&id);
        h.run_steps(5);
        assert!(!banner(&h), "nothing since");
    });
}
