//! What the pointer brings: a row's buttons, the facts of an MR or a person,
//! the same week in every chart.

use super::*;
use crate::i18n::tl;
use egui::accesskit::Role;
use egui_kittest::kittest::{by, Queryable};

/// The texts drawn.
pub(super) fn drawn(h: &Harness<'_, GuiApp>) -> Vec<String> {
    let shapes = h.output().shapes.iter();
    shapes
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect()
}

/// The merge requests, tooltips at once, and the first open MR not selected.
pub(super) fn on_the_table(launch: Launch) -> (Harness<'static, GuiApp>, String) {
    let mut h = harness(launch);
    h.set_size(egui::vec2(1600.0, 900.0));
    h.run_steps(4);
    h.ctx
        .global_style_mut(|s| s.interaction.tooltip_delay = 0.0);
    show(&mut h, Page::MergeRequests);
    let id = h
        .state()
        .app
        .visible_mrs()
        .skip(1)
        .find(|mr| mr.state == crate::models::GitlabMrState::Opened && mr.snooze.is_none())
        .unwrap()
        .id
        .clone();
    (h, id)
}

fn point_at(h: &mut Harness<'_, GuiApp>, id: &str) {
    let at = h.get_by_label(&format!("!{id}")).rect().center();
    h.event(egui::Event::PointerMoved(at));
    h.run_steps(4);
}

fn snoozed(h: &Harness<'_, GuiApp>, id: &str) -> bool {
    let mrs = &h.state().app.mrs;
    mrs.iter().any(|mr| mr.id == id && mr.snooze.is_some())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_row_under_the_pointer_offers_its_link_and_a_snooze() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let (mut h, id) = on_the_table(launch);
        let button = |name: &'static str| by().role(Role::Button).label(tl(name));
        assert!(h.query(button("Copy the link")).is_none(), "calm at rest");
        point_at(&mut h, &id);
        h.get(button("Copy the link")).click();
        h.run_steps(1);
        let url = h
            .state()
            .app
            .mr_url(h.state().app.mrs.iter().find(|mr| mr.id == id).unwrap());
        assert!(url.ends_with(&format!("/merge_requests/{id}")), "{url}");
        h.run_steps(3);
        assert!(drawn(&h).iter().any(|t| t == tl("Link copied")));

        point_at(&mut h, &id);
        h.get(button("Snooze")).click();
        h.run_steps(4);
        h.get(button("Tomorrow morning")).click();
        h.run_steps(4);
        assert!(snoozed(&h, &id));
        point_at(&mut h, &id);
        h.get(button("Wake now")).click();
        h.run_steps(4);
        assert!(!snoozed(&h, &id));
    });
}

fn click(h: &mut Harness<'_, GuiApp>, at: egui::Pos2, button: egui::PointerButton) {
    for pressed in [true, false] {
        h.event(egui::Event::PointerMoved(at));
        h.event(egui::Event::PointerButton {
            pos: at,
            button,
            pressed,
            modifiers: Default::default(),
        });
        h.run_steps(2);
    }
    h.run_steps(3);
}

fn row_at(h: &Harness<'_, GuiApp>, id: &str) -> egui::Pos2 {
    h.get_by_label(&format!("!{id}")).rect().center()
}

fn focus_on_the_row(h: &Harness<'_, GuiApp>, at: egui::Pos2) -> bool {
    let focus = h.ctx.memory(|m| m.focused());
    focus
        .and_then(|id| h.ctx.read_response(id))
        .is_some_and(|r| r.rect.contains(at) && r.rect.width() > 300.0)
}

/// The keyboard alone: the row's menu opens the panel, and the row has the
/// focus again after it, picked or left.
#[tokio::test(flavor = "multi_thread")]
async fn a_row_is_snoozed_with_the_keyboard() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        use egui::{Key, Modifiers};
        let (mut h, id) = on_the_table(launch);
        let at = row_at(&h, &id);
        h.get(by().role(Role::Button).label(tl("Export"))).focus();
        h.step();
        let reached = (0..120).any(|_| {
            h.key_press(Key::Tab);
            h.step();
            focus_on_the_row(&h, at)
        });
        assert!(reached, "Tab reaches the row");
        for pick in [false, true] {
            h.key_press_modifiers(Modifiers::SHIFT, Key::F10);
            h.run_steps(4);
            h.get(by().role(Role::MenuItem).label(tl("Snooze…")))
                .focus();
            h.step();
            h.key_press(Key::Enter);
            h.run_steps(4);
            let choice = by().role(Role::Button).label(tl("In 1 hour"));
            assert!(h.query(choice.clone()).is_some(), "the panel is open");
            if pick {
                h.key_press(Key::Tab);
                h.run_steps(2);
                assert!(h.get(choice).is_focused(), "its choices come next");
                h.key_press(Key::Enter);
            } else {
                h.key_press(Key::Escape);
            }
            h.run_steps(4);
            assert_eq!(snoozed(&h, &id), pick);
            assert!(focus_on_the_row(&h, at), "picked: {pick}");
        }
    });
}

/// What one row shows under the pointer leaves the others' popups alone.
#[tokio::test(flavor = "multi_thread")]
async fn a_snooze_panel_stays_while_the_pointer_crosses_other_rows() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let (mut h, id) = on_the_table(launch);
        let button = |name: &'static str| by().role(Role::Button).label(tl(name));
        point_at(&mut h, &id);
        h.get(button("Snooze")).click();
        h.run_steps(4);
        let first = h.state().app.visible_mrs().next().unwrap().id.clone();
        let above = h
            .query_all_by_label(&format!("!{first}"))
            .map(|n| n.rect().center())
            .min_by(|a, b| a.x.total_cmp(&b.x))
            .unwrap();
        h.event(egui::Event::PointerMoved(above));
        h.run_steps(4);
        assert!(h.query(button("In 1 hour")).is_some());
        // Merged meanwhile: nothing to snooze, and nothing left on the row.
        let mrs = &mut h.state_mut().app.mrs;
        mrs.iter_mut().find(|mr| mr.id == id).unwrap().data.state =
            crate::models::GitlabMrState::Merged;
        super::super::memo::changed();
        h.event(egui::Event::PointerMoved(egui::pos2(5.0, 5.0)));
        h.run_steps(6);
        assert!(h.query(button("In 1 hour")).is_none());
        assert!(h.query(button("Copy the link")).is_none());
    });
}

#[tokio::test(flavor = "multi_thread")]
async fn the_rows_menu_opens_from_its_buttons_too_and_snoozes_nothing_in_bulk() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let (mut h, id) = on_the_table(launch);
        let snooze = || by().role(Role::MenuItem).label(tl("Snooze…"));
        point_at(&mut h, &id);
        let button = by().role(Role::Button).label(tl("Copy the link"));
        let at = h.get(button).rect().center();
        click(&mut h, at, egui::PointerButton::Secondary);
        assert!(h.query(snooze()).is_some());
        h.key_press(egui::Key::Escape);
        h.run_steps(4);
        h.state_mut().bulk_mode = true;
        h.run_steps(2);
        let at = row_at(&h, &id);
        click(&mut h, at, egui::PointerButton::Secondary);
        assert!(h
            .query(by().role(Role::MenuItem).label(tl("Copy the link")))
            .is_some());
        assert!(h.query(snooze()).is_none());
    });
}

#[tokio::test(flavor = "multi_thread")]
async fn a_number_hovered_says_the_mr_s_next_step() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let (mut h, id) = on_the_table(launch);
        h.set_size(egui::vec2(1000.0, 900.0));
        h.run_steps(4);
        let author = tl("Author");
        let count = |h: &Harness<'_, GuiApp>| drawn(h).iter().filter(|t| *t == author).count();
        let before = count(&h);
        point_at(&mut h, &id);
        h.run_steps(4);
        assert_eq!(count(&h), before + 1, "{:?}", drawn(&h));
    });
}

/// Another project's MR of the same number: only what the page says.
#[tokio::test(flavor = "multi_thread")]
async fn the_facts_are_those_of_the_mr_named() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        use super::super::hover_card;
        let (mut h, id) = on_the_table(launch);
        let title = {
            let mrs = &h.state().app.mrs;
            mrs.iter().find(|mr| mr.id == id).unwrap().title.clone()
        };
        let facts = |title: &str| hover_card::mr(&id, title, |card| card.facts.len());
        facts(&title);
        h.run_steps(2);
        assert!(facts(&title).is_some_and(|n| n >= 2));
        assert_eq!(facts("Another one"), None);
    });
}

/// Two people of one name: neither's load under the name alone.
#[tokio::test(flavor = "multi_thread")]
async fn a_name_shared_by_two_people_says_nothing() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        use super::super::hover_card;
        let (mut h, id) = on_the_table(launch);
        let author = {
            let mrs = &h.state().app.mrs;
            mrs.iter().find(|mr| mr.id == id).unwrap().author.clone()
        };
        let name = super::super::widgets::split_person(&author).0.to_string();
        let known = |h: &mut Harness<'_, GuiApp>, who: &str| {
            hover_card::person(who);
            h.run_steps(2);
            hover_card::person(who).is_some()
        };
        assert!(known(&mut h, &name) && known(&mut h, &author));
        let twin = format!("{name} (@another_one)");
        let gui = h.state_mut();
        gui.app
            .mrs
            .iter_mut()
            .find(|mr| mr.state == crate::models::GitlabMrState::Opened && mr.author != author)
            .unwrap()
            .data
            .author = twin.clone();
        super::super::memo::changed();
        assert!(known(&mut h, &twin) && known(&mut h, &author));
        assert!(!known(&mut h, &name));
    });
}

/// The week under the pointer in one of the cockpit's trends, marked in all.
#[tokio::test(flavor = "multi_thread")]
async fn a_week_hovered_in_a_trend_is_marked_in_the_others() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let (mut h, _) = on_the_table(launch);
        h.set_size(egui::vec2(1600.0, 2400.0));
        show(&mut h, Page::Cockpit);
        h.run_steps(4);
        let mark = h.state().theme.palette.text.gamma_multiply(0.14);
        let marks = |h: &Harness<'_, GuiApp>| {
            let shapes = h.output().shapes.iter();
            shapes
                .filter(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.fill == mark))
                .count()
        };
        assert_eq!(marks(&h), 0);
        // The bars, just over the tile's caption.
        let caption = h
            .output()
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == tl("MRs merged per week") => {
                    Some(t.visual_bounding_rect())
                }
                _ => None,
            })
            .expect("the merged trend");
        h.event(egui::Event::PointerMoved(
            caption.left_top() + egui::vec2(10.0, -12.0),
        ));
        h.run_steps(4);
        assert_eq!(marks(&h), 4);
    });
}
