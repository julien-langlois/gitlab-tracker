//! Going to a saved view and back: the view is laid over the table, which comes
//! back as it was once the view is left. Nothing the view sets (merged MRs
//! shown, columns, order) is saved as the project's own setting.

use super::*;
use crate::config::VisibleColumns;

/// What the table was before a view was applied, for the parts a view may keep.
/// Not its filters: leaving a view lists every MR, or those of the view clicked.
#[derive(Debug, Clone)]
pub struct Before {
    hide_merged: bool,
    search: String,
    sort: (SortColumn, SortOrder),
    group: GroupBy,
    /// The columns, and the project's choice (`None`: the ones that fit).
    columns: (VisibleColumns, Option<VisibleColumns>),
}

impl Before {
    fn of(g: &GuiApp) -> Self {
        Self {
            hide_merged: g.app.config.hide_merged,
            search: g.app.input.clone(),
            sort: (g.app.sort_column, g.app.sort_order),
            group: g.group_by,
            columns: (
                g.app.config.visible_columns.clone(),
                g.app.project_settings.visible_columns.clone(),
            ),
        }
    }
}

/// The view applied, if any.
pub fn active(g: &GuiApp) -> Option<&SavedView> {
    let name = g.views.active.as_ref()?;
    views(g).iter().find(|v| &v.name == name)
}

/// Whether the view applied sets the filters: the sidebar's own views are then
/// ways out of it.
pub fn sets_filters(g: &GuiApp) -> bool {
    active(g).is_some_and(|v| v.filters.is_some())
}

/// Whether the view applied sets the columns: a change is the view's, not saved
/// for the project.
pub fn sets_columns(g: &GuiApp) -> bool {
    active(g).is_some_and(|v| v.columns.is_some())
}

/// Hides the merged MRs, or shows them again: the project's setting, but for the
/// time of the view applied when it sets the filters.
pub fn toggle_hide_merged(g: &GuiApp) -> Action {
    if sets_filters(g) {
        Action::SetHideMerged(!g.app.config.hide_merged)
    } else {
        Action::ToggleHideMerged
    }
}

/// Whether merged MRs are hidden once the view applied is left.
pub fn hides_merged_outside(g: &GuiApp) -> bool {
    match &g.views.before {
        Some(before) if sets_filters(g) => before.hide_merged,
        _ => g.app.config.hide_merged,
    }
}

/// The window's own grouping, the one to save: not the view's.
pub fn own_group(g: &GuiApp) -> GroupBy {
    match (&g.views.before, active(g)) {
        (Some(before), Some(view)) if view.order.is_some() => before.group,
        _ => g.group_by,
    }
}

/// Leaves the view applied: the filters it set are taken off, and the other
/// parts it set are back as they were. Without one, nothing changes.
pub fn leave(g: &mut GuiApp) {
    let view = active(g).cloned();
    g.views.active = None;
    let (Some(view), Some(before)) = (view, g.views.before.take()) else {
        return;
    };
    // The list may be frozen for the frame: read it again.
    g.app.end_render_cache();
    if view.search.is_some() {
        g.app.input = before.search;
        g.app.milestone_suggestions.clear();
    }
    if view.filters.is_some() {
        g.app.config.hide_merged = before.hide_merged;
        g.app.set_status_pick(None);
        g.app.set_filters(Vec::new());
        g.app.set_filter(0, String::new());
        // Unless another focus was just picked.
        if g.app.focus.is_some() && g.next_focus.is_none() {
            g.next_focus = Some(None);
        }
    }
    if view.order.is_some() {
        (g.app.sort_column, g.app.sort_order) = before.sort;
        g.group_by = before.group;
        g.app.sort_mrs();
    }
    if view.columns.is_some() {
        (
            g.app.config.visible_columns,
            g.app.project_settings.visible_columns,
        ) = before.columns;
    }
    g.app.clamp_selection();
}

/// Leaves the view applied when it sets the filters, for a list picked elsewhere.
pub fn leave_filters(g: &mut GuiApp) {
    if sets_filters(g) {
        leave(g);
    }
}

/// One of the sidebar's own views (All, Flagged…) clicked: out of the saved view
/// applied, then its MRs.
pub fn pick_built_in(g: &mut GuiApp, index: usize) {
    leave_filters(g);
    g.pending.push(Action::SetFilter {
        index,
        query: String::new(),
    });
}

/// Remembers the table as it is, for a view just saved from it.
pub fn enter(g: &mut GuiApp, name: &str) {
    if active(g).is_none() || g.views.before.is_none() {
        g.views.before = Some(Before::of(g));
    }
    g.views.active = Some(name.to_string());
}

/// Before the tab shown is parked: the grouping is the window's, not the tab's,
/// so the view's one stays with the tab.
pub fn park(g: &mut GuiApp) {
    let own = own_group(g);
    g.views.parked_group = Some(std::mem::replace(&mut g.group_by, own));
}

/// Once a parked tab is shown again: its view's grouping is back.
pub fn unpark(g: &mut GuiApp) {
    let parked = g.views.parked_group.take();
    let orders = active(g).is_some_and(|v| v.order.is_some());
    if let (true, Some(group)) = (orders, parked) {
        let own = std::mem::replace(&mut g.group_by, group);
        if let Some(before) = &mut g.views.before {
            before.group = own;
        }
    }
}

/// Sets the table as `view` keeps it, on the merge request page.
pub fn apply(g: &mut GuiApp, view: &SavedView) {
    // From another view: over the table as it was, not over that view.
    leave(g);
    let before = Before::of(g);
    g.app.end_render_cache();
    if let Some(f) = &view.filters {
        let index = g
            .app
            .filter_defs
            .iter()
            .position(|d| d.id == f.filter)
            .unwrap_or(0);
        g.pending.push(Action::SetFilter {
            index,
            query: f.value.clone(),
        });
        // A filter this build does not know is left out.
        let and = f
            .and
            .iter()
            .filter_map(|a| {
                Some(ActiveFilter {
                    index: g.app.filter_defs.iter().position(|d| d.id == a.filter)?,
                    query: a.value.clone(),
                })
            })
            .collect();
        g.pending.push(Action::SetFilters(and));
        match &f.focus {
            Some(key) => {
                let label = focus_label(key).map_or_else(|| view.name.clone(), str::to_string);
                g.focus_on(key, label);
            }
            None if g.app.focus.is_some() => g.next_focus = Some(None),
            None => {}
        }
        g.app
            .set_status_pick(f.status.as_deref().and_then(status_of));
        g.pending.push(Action::SetHideMerged(f.hide_merged));
    }
    if let Some(search) = &view.search {
        g.app.input = search.clone();
    }
    if let Some(order) = &view.order {
        if let Some(column) = sort_of(&order.sort) {
            g.app.sort_column = column;
        }
        g.app.sort_order = if order.descending {
            SortOrder::Descending
        } else {
            SortOrder::Ascending
        };
        g.app.sort_mrs();
        g.group_by = group_of(&order.group);
    }
    if let Some(columns) = &view.columns {
        for def in g.app.visible_column_defs() {
            let shown = columns.iter().any(|c| c == def.id);
            g.app.config.visible_columns.set_visible(def.id, shown);
        }
        // In memory only: the table follows them while the view is applied.
        g.app.project_settings.visible_columns = Some(g.app.config.visible_columns.clone());
    }
    g.open_page(super::super::Page::MergeRequests);
    g.views.before = Some(before);
    g.views.active = Some(view.name.clone());
}

/// A view clicked, or its key: applies it, or leaves it when the table already
/// shows it as saved.
pub fn toggle(g: &mut GuiApp, view: &SavedView) {
    let shown = g.page() == super::super::Page::MergeRequests
        && active(g).is_some_and(|v| v.name == view.name)
        && !view.differs(&snapshot(g));
    if shown {
        leave(g);
    } else {
        apply(g, view);
    }
}
