//! The window's menus: what a click on an entry does, and that it closes them.

use super::*;
use crate::app::SortColumn;
use crate::i18n::tl;
use egui::accesskit::{Role, Toggled};
use egui_kittest::kittest::{by, NodeT, Queryable};

/// Opens the display menu from its button, which says `name` ("Updated").
fn open_display(h: &mut Harness<'_, GuiApp>, name: &str) {
    h.get(by().role(Role::Button).label(name)).click();
    h.run_steps(4);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_display_menu_ticks_the_current_choices_and_sets_them() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut h = harness(launch);
        h.run_steps(10);
        show(&mut h, Page::MergeRequests);
        open_display(&mut h, tl("Updated"));
        let radio = |label: &'static str| by().role(Role::MenuItemRadio).label(label);
        let ticked = |h: &Harness<'_, GuiApp>, label| {
            h.get(radio(label)).accesskit_node().toggled() == Some(Toggled::True)
        };
        assert!(ticked(&h, tl("No grouping")) && !ticked(&h, tl("By status")));
        h.get(radio(tl("By status"))).click();
        h.run_steps(4);
        assert_eq!(h.state().group_by, super::super::table::GroupBy::Status);
        assert!(
            h.query(radio(tl("By status"))).is_none(),
            "a pick closes it"
        );

        let name = format!("{} · {}", tl("Updated"), tl("By status"));
        open_display(&mut h, &name);
        assert!(ticked(&h, tl("By status")));
        h.get(radio(tl("Merge date"))).click();
        h.run_steps(4);
        assert_eq!(h.state().app.sort_column, SortColumn::MergedAt);
    });
}

/// The keys are at the right of the entries, not in their names.
#[tokio::test(flavor = "multi_thread")]
async fn a_right_click_on_an_mr_flags_it() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut h = harness(launch);
        h.run_steps(10);
        show(&mut h, Page::MergeRequests);
        let id = h
            .state()
            .app
            .visible_mrs()
            // Not the selected one, which the inspector names too.
            .skip(1)
            .find(|mr| !mr.flagged)
            .unwrap()
            .id
            .clone();
        let name = format!("!{id}");
        let row = h.get_by_label(&name);
        let at = row.rect().center();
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
        h.get(by().role(Role::MenuItem).label("Flag")).click();
        h.run_steps(4);
        let g = h.state();
        assert!(g.app.mrs.iter().find(|mr| mr.id == id).unwrap().flagged);
        assert!(h.query(by().role(Role::MenuItem).label("Flag")).is_none());
    });
}

/// The menu opens on its first entry, the arrows go from one to the next, and
/// Enter picks.
#[tokio::test(flavor = "multi_thread")]
async fn the_arrows_walk_the_display_menu() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut h = harness(launch);
        h.run_steps(10);
        show(&mut h, Page::MergeRequests);
        open_display(&mut h, tl("Updated"));
        for key in [egui::Key::ArrowDown, egui::Key::Enter] {
            h.key_press(key);
            h.run_steps(4);
        }
        assert_eq!(h.state().app.sort_column, SortColumn::Id);
    });
}
