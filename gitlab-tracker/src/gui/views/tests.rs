use super::*;
use crate::gui::render_tests::{demo_launch, harness, show};
use crate::gui::Page;
use crate::models::GitlabMrState;
use egui_kittest::Harness;

const MINE: &str = "Merged by me this week";

fn index_of(g: &GuiApp, id: &str) -> usize {
    g.app.filter_defs.iter().position(|d| d.id == id).unwrap()
}

fn view(g: &GuiApp, name: &str) -> SavedView {
    views(g).iter().find(|v| v.name == name).unwrap().clone()
}

fn toggle_by_name(h: &mut Harness<'_, GuiApp>, name: &str) {
    let v = view(h.state(), name);
    toggle(h.state_mut(), &v);
    h.run_steps(3);
}

/// Runs `test` on the demo's merge requests page, merged MRs hidden.
async fn with_table(test: impl FnOnce(&mut Harness<'_, GuiApp>)) {
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut h = harness(launch);
        h.run_steps(10);
        show(&mut h, Page::MergeRequests);
        h.state_mut().pending.push(Action::ToggleHideMerged);
        h.run_steps(3);
        assert!(h.state().app.config.hide_merged);
        test(&mut h);
    });
}

#[tokio::test(flavor = "multi_thread")]
async fn all_leaves_a_saved_view_and_hides_the_merged_mrs_again() {
    with_table(|h| {
        let table = snapshot(h.state());
        toggle_by_name(h, MINE);
        let g = h.state();
        assert!(!g.app.config.hide_merged);
        let now = snapshot(g);
        assert!(!view(g, MINE).differs(&now));
        // The filters alone change, and the project's setting stays.
        assert_eq!((&now.order, &now.columns), (&table.order, &table.columns));
        assert_eq!(g.app.project_settings.hide_merged, Some(true));
        assert!(g
            .app
            .visible_mrs()
            .all(|mr| mr.state == GitlabMrState::Merged));

        // A click on the sidebar's "Flagged".
        let flagged = index_of(h.state(), "flagged");
        pick_built_in(h.state_mut(), flagged);
        h.run_steps(3);
        let g = h.state();
        assert!(active(g).is_none() && g.app.filters.is_empty());
        assert_eq!(g.app.active_filter.index, flagged);
        assert!(g.app.config.hide_merged);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_same_view_again_leaves_it_and_the_table_is_back() {
    with_table(|h| {
        let table = snapshot(h.state());
        for name in [MINE, "Not shipped", "My reviews", "By status"] {
            toggle_by_name(h, name);
            assert_eq!(active(h.state()).map(|v| v.name.as_str()), Some(name));
            toggle_by_name(h, name);
            assert!(active(h.state()).is_none(), "{name}");
            assert_eq!(snapshot(h.state()), table, "{name}");
        }
        // From a view to another: back to the table, not to the first view.
        toggle_by_name(h, "Not shipped");
        toggle_by_name(h, MINE);
        assert_eq!(snapshot(h.state()).order, table.order);
        toggle_by_name(h, MINE);
        assert_eq!(snapshot(h.state()), table);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_view_changed_says_so_and_its_columns_are_not_the_projects() {
    with_table(|h| {
        let own = |g: &GuiApp| g.app.project_settings.visible_columns.clone().map(|c| c.0);
        let before = own(h.state());
        let mut columns = view(h.state(), MINE);
        columns.name = "Columns".into();
        columns.columns = Some(vec!["milestone".into()]);
        h.state_mut()
            .app
            .project_settings
            .views
            .push(columns.clone());
        toggle_by_name(h, "Columns");
        assert_eq!(snapshot(h.state()).columns, ["milestone"]);
        // Merged MRs hidden by hand: the view is changed, the project's not.
        let action = toggle_hide_merged(h.state());
        assert!(matches!(action, Action::SetHideMerged(true)));
        h.state_mut().pending.push(action);
        h.run_steps(3);
        assert!(columns.differs(&snapshot(h.state())));
        // The view's key: back to it as saved, then out of it.
        toggle_by_name(h, "Columns");
        assert!(!columns.differs(&snapshot(h.state())));
        toggle_by_name(h, "Columns");
        assert_eq!(own(h.state()), before);
        assert!(h.state().app.config.hide_merged);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn mrs_picked_on_another_page_leave_the_view() {
    with_table(|h| {
        toggle_by_name(h, MINE);
        show(h, Page::Cockpit);
        assert!(active(h.state()).is_some(), "a page opened keeps it");
        h.state_mut().focus_on("next:me", "Waiting on me");
        h.run_steps(3);
        let g = h.state();
        assert!(active(g).is_none() && g.app.filters.is_empty());
        assert_eq!(g.app.focus.as_ref().unwrap().key, "next:me");
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_view_and_its_grouping_stay_with_their_tab() {
    with_table(|h| {
        toggle_by_name(h, "By status");
        assert_eq!(h.state().group_by, GroupBy::Status);
        assert_eq!(own_group(h.state()), GroupBy::None);
        h.state_mut().activate(1);
        h.run_steps(3);
        assert!(active(h.state()).is_none());
        assert_eq!(h.state().group_by, GroupBy::None);
        h.state_mut().activate(0);
        h.run_steps(3);
        assert_eq!(h.state().group_by, GroupBy::Status);
        toggle_by_name(h, "By status");
        assert_eq!(h.state().group_by, GroupBy::None);
    })
    .await;
}

#[test]
fn the_menu_offers_what_the_view_allows() {
    use super::menu::{Pick, Standing};
    let picks = |selected, differs| {
        Standing {
            index: 0,
            selected,
            differs,
        }
        .picks()
    };
    assert_eq!(picks(false, true), [Pick::Apply, Pick::Update]);
    assert_eq!(picks(false, false), [Pick::Apply]);
    assert_eq!(picks(true, false), [Pick::Leave]);
    assert_eq!(
        picks(true, true),
        [Pick::Leave, Pick::Restore, Pick::Update]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_right_click_applies_leaves_and_deletes_a_view() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::{by, Queryable};
    with_table(|h| {
        let pick = |h: &mut Harness<'_, GuiApp>, entry: &str| {
            h.get(by().role(Role::Button).label(MINE)).click_secondary();
            h.run_steps(4);
            h.get(by().role(Role::MenuItem).label(entry)).click();
            h.run_steps(4);
            assert!(
                h.query(by().role(Role::MenuItem).label(entry)).is_none(),
                "{entry} closes the menu"
            );
        };
        pick(h, tl("Apply the view"));
        assert_eq!(active(h.state()).map(|v| v.name.as_str()), Some(MINE));
        pick(h, tl("Leave the view"));
        assert!(active(h.state()).is_none());
        pick(h, tl("Delete"));
        assert!(views(h.state()).iter().all(|v| v.name != MINE));
    })
    .await;
}
