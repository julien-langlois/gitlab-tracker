//! What is at the bottom of the window shows whole on a 1600 × 900 one.

use super::*;
use crate::i18n::tl;
use egui::accesskit::Role;
use egui_kittest::kittest::{by, NodeT, Queryable};

#[tokio::test(flavor = "multi_thread")]
async fn the_note_under_the_table_and_the_last_rail_page_are_not_cut() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut h = harness(launch);
        h.set_size(egui::vec2(1600.0, 900.0));
        show(&mut h, Page::MergeRequests);
        h.run_steps(6);
        // The clip a label is drawn in, and the whole of it.
        let cut = |h: &Harness<'_, GuiApp>, text: &str| {
            let painted = h.output().shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == text => {
                    Some((t.visual_bounding_rect(), s.clip_rect))
                }
                _ => None,
            });
            let (rect, clip) = painted.unwrap_or_else(|| panic!("\"{text}\" shows"));
            rect.bottom() > clip.bottom() || rect.top() < clip.top()
        };
        assert!(!cut(&h, tl("Hide the inspector")));

        let button = |h: &Harness<'_, GuiApp>, name: &str| {
            h.get_all(by().role(Role::Button))
                .find(|n| {
                    n.accesskit_node()
                        .label()
                        .is_some_and(|l| l.starts_with(name))
                })
                .map(|n| n.rect())
                .unwrap_or_else(|| panic!("no button named \"{name}\""))
        };
        let last = button(&h, tl("Cockpit"));
        let below = button(&h, tl("Keyboard shortcuts"));
        assert!(last.bottom() + 2.0 <= below.top(), "{last:?} {below:?}");
    });
}
