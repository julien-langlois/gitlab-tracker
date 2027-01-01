//! The keyboard focus stays on what it is given to, so that Tab goes through a
//! whole page.

use super::*;
use crate::i18n::tl;
use egui::accesskit::Role;
use egui_kittest::kittest::{by, Queryable};
use std::collections::HashSet;

/// Everything that takes a click on the page shown gets the focus in turn: where
/// those that lose it at once are.
///
/// egui takes it back from a widget first declared under the same id without a
/// click (`frame.response.interact(Sense::click())`): Tab then starts again
/// from the window's first button.
fn losing_the_focus(h: &mut Harness<'_, GuiApp>, seen: &mut HashSet<String>) -> Vec<String> {
    let widgets: Vec<(egui::Id, egui::Rect)> = h.ctx.viewport(|viewport| {
        let widgets = &viewport.prev_pass.widgets;
        let all = widgets.layers().flat_map(|(_, layer)| layer.iter());
        all.filter(|w| w.enabled && w.sense.is_focusable())
            .map(|w| (w.id, w.rect))
            .collect()
    });
    let mut lost = Vec::new();
    for (id, rect) in widgets {
        // The title bar and the rail are on every page.
        if !seen.insert(format!("{id:?} {rect:?}")) {
            continue;
        }
        h.ctx.memory_mut(|m| m.request_focus(id));
        h.step();
        let there = h.ctx.read_response(id).is_some();
        if there && h.ctx.memory(|m| m.focused()) != Some(id) {
            lost.push(format!("{rect:?}"));
        }
    }
    h.ctx.memory_mut(|m| m.stop_text_input());
    lost
}

#[tokio::test(flavor = "multi_thread")]
async fn every_control_keeps_the_focus_it_is_given() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut h = harness(launch);
        h.set_size(egui::vec2(1600.0, 3000.0));
        h.run_steps(10);
        let mut seen = HashSet::new();
        let mut lost = Vec::new();
        let mut check = |h: &mut Harness<'_, GuiApp>, what: &str| {
            h.run_steps(4);
            let found = losing_the_focus(h, &mut seen);
            lost.extend(found.into_iter().map(|at| format!("{what}: {at}")));
        };
        for &page in PAGES {
            show(&mut h, page);
            check(&mut h, &format!("{page:?}"));
        }
        // The inspector of an MR with open threads, and the tickets' board.
        let mrs = &h.state().app.mrs;
        let threads = mrs
            .iter()
            .position(|m| m.threads.iter().any(|t| !t.resolved));
        let row = h
            .state()
            .app
            .visible_mrs()
            .position(|m| Some(&m.id) == threads.map(|i| &mrs[i].id));
        assert!(row.is_some(), "the demo has one");
        h.state_mut().app.table_state.select(row);
        show(&mut h, Page::MergeRequests);
        check(&mut h, "an MR with open threads");
        show(&mut h, Page::Tracker);
        h.get(by().role(Role::Button).label(tl("Board"))).click();
        check(&mut h, "the tickets' board");
        assert!(
            lost.is_empty(),
            "lose the keyboard focus at once:\n{}",
            lost.join("\n")
        );
    });
}
