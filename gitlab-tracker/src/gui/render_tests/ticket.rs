//! The MR page's ticket tile, rendered headless: a detected ticket the tracker
//! lacks, one chosen by hand, and the picker that changes it.

use super::*;

/// Opens the MR page of demo MR `id`.
fn open_mr(harness: &mut Harness<'_, GuiApp>, id: &str) {
    harness.state_mut().select_id = Some(id.into());
    harness.run_steps(2);
    harness.state_mut().open_page(Page::Mr);
    harness.run_steps(6);
}

/// !185 names "Finding #3 of the audit", which is no ticket: the tile says so
/// and offers the way out. !206 has its ticket chosen by hand; the picker sets
/// "no ticket" instead, and the tile follows.
#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_ticket_is_shown_as_such_and_changed_in_the_tile() {
    use crate::i18n::{tf, tl};
    use egui::accesskit::Role;
    use egui_kittest::kittest::by;
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        // Tall enough for the picker's buttons without scrolling the page.
        let mut harness = builder(egui::vec2(1440.0, 1200.0))
            .build_eframe(move |cc| GuiApp::new(cc, launch, bevel_window::Frame::Desktop));
        harness.run_steps(10);

        open_mr(&mut harness, "185");
        assert_eq!(harness.state().page(), Page::Mr);
        harness.get_by_label(tl("Not found"));
        harness.get(by().role(Role::Button).label(tl("Not a ticket")));

        open_mr(&mut harness, "206");
        harness.get_by_label(tl("Chosen by hand"));
        harness
            .get(by().role(Role::Button).label(tl("Change")))
            .click();
        harness.run_steps(4);
        // The references found, each a choice of one radio group.
        harness.get(by().role(Role::RadioGroup).label(tl("Ticket of this MR")));
        harness
            .get(
                by().role(Role::RadioButton)
                    .label(tl("No ticket for this MR")),
            )
            .click();
        harness.run_steps(2);
        harness
            .get(
                by().role(Role::Button)
                    .label(&tf("Use {what}", &[("what", tl("no ticket"))])),
            )
            .click();
        harness.run_steps(4);
        let g = harness.state();
        let choice = g.app.ticket_choice("206").expect("a choice");
        assert_eq!(choice.ticket, None);
        let mr = g.app.mrs.iter().find(|mr| mr.id == "206").unwrap();
        assert!(mr.linked_ticket.is_none());
        assert!(g.ticket_editor.is_none(), "the picker closes");
        harness.get_by_label(tl("No ticket for this MR, chosen by hand."));
    });
}

/// In the MR table, a ticket chosen by hand carries a pin, named for screen
/// readers; a detected one has none. (The Ticket column is Redmine's.)
#[cfg(feature = "redmine")]
#[tokio::test(flavor = "multi_thread")]
async fn a_ticket_chosen_by_hand_is_pinned_in_the_mr_table() {
    use crate::i18n::tl;
    use egui::accesskit::Role;
    use egui_kittest::kittest::by;
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        // Wide enough for the Ticket column, the side panels folded.
        let mut harness = builder(egui::vec2(1920.0, 900.0))
            .build_eframe(move |cc| GuiApp::new(cc, launch, bevel_window::Frame::Desktop));
        harness.run_steps(10);
        {
            let g = harness.state_mut();
            g.show_views = Some(false);
            g.show_inspector = Some(false);
            g.app.input = "API keys".into();
            g.open_page(Page::MergeRequests);
        }
        harness.run_steps(6);
        let pins: Vec<_> = harness
            .query_all(by().role(Role::Image).label(tl("Chosen by hand")))
            .collect();
        assert_eq!(pins.len(), 1, "only !206's ticket was chosen by hand");
    });
}

/// The demo's Redmine cannot give the tickets of !185 (an audit finding's
/// number) and of the label templates MR (out of the key's reach): the Tracker
/// page lists them, "Not a ticket" takes one off, and the list's view follows.
#[tokio::test(flavor = "multi_thread")]
async fn the_tickets_to_check_are_listed_and_fixed_on_the_tracker_page() {
    use crate::i18n::{tf, tl};
    use egui::accesskit::Role;
    use egui_kittest::kittest::by;
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = builder(egui::vec2(1440.0, 1200.0))
            .build_eframe(move |cc| GuiApp::new(cc, launch, bevel_window::Frame::Desktop));
        harness.run_steps(10);
        let to_check = |g: &GuiApp| {
            g.app
                .ticket_troubles_of(false)
                .iter()
                .map(|(mr, _)| mr.id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(to_check(harness.state()).len(), 2);
        let set_right = harness.state().app.ticket_troubles_of(true).len();
        assert_eq!(set_right, 1, "#5 gave way to the MR's real ticket");

        harness.state_mut().open_page(Page::Tracker);
        harness.run_steps(6);
        harness.get_by_label(&tf("Tickets to check · {n}", &[("n", "2")]));
        harness.get_by_label(tl("No access"));
        let first = to_check(harness.state())[0].clone();
        harness
            .query_all(by().role(Role::Button).label(tl("Not a ticket")))
            .next()
            .expect("a way out per MR")
            .click();
        harness.run_steps(6);
        let g = harness.state();
        assert_eq!(
            g.app.ticket_choice(&first).map(|c| c.ticket.clone()),
            Some(None)
        );
        assert_eq!(to_check(g).len(), 1);

        // The view of the list shows the one left.
        harness
            .get(by().role(Role::Button).label(tl("Show in the list")))
            .click();
        harness.run_steps(6);
        let g = harness.state();
        assert_eq!(g.page(), Page::MergeRequests);
        let ids: Vec<String> = g.app.visible_mrs().map(|mr| mr.id.clone()).collect();
        assert_eq!(ids, to_check(g));
    });
}
