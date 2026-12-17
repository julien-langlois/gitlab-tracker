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
