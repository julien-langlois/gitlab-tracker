//! A row that takes a click takes it anywhere, its texts included.

use super::*;
use egui::Sense;

/// The texts a mouse selects lying over a widget that takes a click: egui
/// gives them the click, and the row under them never hears of it. Where each
/// is, and the row.
fn texts_stealing_a_click(harness: &Harness<'_, GuiApp>) -> BTreeSet<String> {
    // As `egui::Label` senses when its text can be selected.
    let selectable = |s: Sense| s.senses_click() && s.senses_drag() && !s.is_focusable();
    harness.ctx.viewport(|viewport| {
        let widgets = &viewport.prev_pass.widgets;
        let mut found = BTreeSet::new();
        for (_, layer) in widgets.layers() {
            for (i, text) in layer.iter().enumerate() {
                if !selectable(text.sense) {
                    continue;
                }
                let under = layer[..i].iter().rev().find(|w| {
                    // The background of an area (a toast's, a popup's) only
                    // comes to the front.
                    w.id != w.layer_id.id.with("move")
                        && w.sense.senses_click()
                        && w.enabled
                        && !selectable(w.sense)
                        && w.rect.contains_rect(text.rect.shrink(1.0))
                });
                if let Some(under) = under {
                    found.insert(format!("{:?} over {:?}", text.rect, under.rect));
                }
            }
        }
        found
    })
}

/// Every page and dialog, whole (a window tall enough for all of it), and the MR page of
/// every tracked MR.
#[tokio::test(flavor = "multi_thread")]
async fn a_row_takes_a_click_over_its_texts() {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = harness(launch);
        harness.set_size(egui::vec2(1600.0, 6000.0));
        harness.run_steps(10);
        let mut stolen = Vec::new();
        let mut check = |harness: &Harness<'_, GuiApp>, page: String| {
            stolen.extend(
                texts_stealing_a_click(harness)
                    .into_iter()
                    .map(|text| format!("{page}: {text}")),
            );
        };
        for &page in PAGES {
            show(&mut harness, page);
            check(&harness, format!("{page:?}"));
        }
        use crate::app::InputMode;
        for mode in [
            InputMode::Settings,
            InputMode::ColumnPicker,
            InputMode::ProjectPicker,
            InputMode::Help,
        ] {
            let name = format!("{mode:?}");
            harness.state_mut().app.input_mode = mode;
            for tab in ["Interface", "Pages", "Startup", "Sync", "Delivery", "About"] {
                harness.state_mut().settings_tab = tab.into();
                harness.run_steps(4);
                check(&harness, format!("{name} {tab}"));
                if name != "Settings" {
                    break;
                }
            }
            harness.state_mut().app.input_mode = InputMode::Normal;
        }
        for i in 0..harness.state().app.mrs.len() {
            harness.state_mut().app.table_state.select(Some(i));
            for page in [Page::Mr, Page::MergeRequests] {
                harness.state_mut().open_page(page);
                harness.run_steps(3);
                check(&harness, format!("{page:?} {i}"));
            }
        }
        assert!(
            stolen.is_empty(),
            "texts that take the click of the row under them (`selectable_labels = false` \
             in the row's ui):\n{}",
            stolen.join("\n")
        );
    });
}

/// Related MRs: a click opens the MR from its title and from the reason under
/// it, not only from the gaps between the texts.
#[tokio::test(flavor = "multi_thread")]
async fn a_related_mr_opens_from_its_title_and_its_reason() {
    use egui_kittest::kittest::by;
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = harness(launch);
        harness.set_size(egui::vec2(1600.0, 3000.0));
        harness.run_steps(10);
        let app = &harness.state().app;
        let (from, to, title, why) = app
            .mrs
            .iter()
            .enumerate()
            .find_map(|(i, mr)| {
                let related = super::mr_page::related_mrs(app, mr);
                let (other, why) = related.first()?;
                Some((i, other.id.clone(), other.title.clone(), why.clone()))
            })
            .expect("the demo has related MRs");
        for over_reason in [false, true] {
            harness.state_mut().app.table_state.select(Some(from));
            harness.state_mut().open_page(Page::Mr);
            harness.run_steps(6);
            let row = harness.get(by().label(&format!("!{to} {title}"))).rect();
            let reason = harness
                .get_all(by().label(&why))
                .next()
                .expect("why")
                .rect();
            assert!(row.contains_rect(reason), "the reason is part of the row");
            let at = if over_reason {
                reason.center()
            } else {
                // On the title's first letters, past the number.
                egui::pos2(row.left() + 60.0, row.top() + 10.0)
            };
            harness.hover_at(at);
            harness.run_steps(2);
            harness.drag_at(at);
            harness.run_steps(1);
            harness.drop_at(at);
            harness.run_steps(6);
            let shown = harness.state().app.selected_mr().map(|mr| mr.id.clone());
            assert_eq!(shown.as_ref(), Some(&to), "over the reason: {over_reason}");
        }
    });
}
