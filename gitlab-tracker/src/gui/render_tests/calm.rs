//! What says things once: the statuses' legend folded, the cockpit's counters
//! on its tiles alone.

use super::*;
use crate::i18n::tl;
use egui::accesskit::Role;
use egui_kittest::kittest::{by, Queryable};

/// How many times `text` is drawn.
fn drawn(h: &Harness<'_, GuiApp>, text: &str) -> usize {
    let shapes = h.output().shapes.iter();
    shapes
        .filter(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == text))
        .count()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_statuses_legend_unfolds_from_its_button_and_folds_back() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut h = harness(launch);
        h.set_size(egui::vec2(1600.0, 900.0));
        show(&mut h, Page::MergeRequests);
        h.run_steps(4);
        let name = tl("Sync failed");
        assert_eq!(drawn(&h, name), 0, "folded by default");
        let click = |h: &mut Harness<'_, GuiApp>, label: &str| {
            h.get(by().role(Role::Button).label(tl(label))).click();
            h.run_steps(4);
        };
        click(&mut h, "Show the count of each status");
        assert_eq!(drawn(&h, name), 1);
        assert!(super::prefs::current(h.state()).status_legend, "kept");
        click(&mut h, "Hide the count of each status");
        assert_eq!(drawn(&h, name), 0);
    });
}

#[tokio::test(flavor = "multi_thread")]
async fn the_cockpit_shows_each_counter_once() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut h = harness(launch);
        h.set_size(egui::vec2(1600.0, 2000.0));
        show(&mut h, Page::Cockpit);
        h.run_steps(4);
        // On its tile, not in the Delivery health card again.
        assert_eq!(drawn(&h, tl("Oldest open")), 1);
        assert_eq!(drawn(&h, tl("No milestone")), 1, "the card shows");
    });
}
