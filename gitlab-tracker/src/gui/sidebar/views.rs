//! The views of the list: built-in and saved ones, next ones, focus items.

use super::super::icons;
use super::*;
use bevel_theme::Tone;

/// How many MRs the view at `index` shows; the views' counts are kept between
/// frames (see `memo.rs`).
pub(super) fn view_count(g: &GuiApp, index: usize) -> usize {
    let app = &g.app;
    // What a click lists: out of the saved view applied.
    let hide = super::super::views::hides_merged_outside(g);
    let counts = g.memo.view_counts.get(&app.project_id, hide, || {
        app.visible_filter_defs()
            .into_iter()
            .map(|(i, _)| (i, app.filter_count(i, hide)))
            .collect()
    });
    counts
        .get(&index)
        .copied()
        .unwrap_or_else(|| app.filter_count(index, hide))
}

/// One view: its icon (a dot under "More views"), name and how many MRs it shows.
pub(super) fn view_item(
    g: &mut GuiApp,
    ui: &mut Ui,
    index: usize,
    def: &FilterDef,
    icon: Option<Icon>,
) {
    // Under a saved view, that view alone is lit: a click here leaves it.
    let in_saved = super::super::views::sets_filters(g);
    let selected = !in_saved && index == g.app.active_filter.index;
    let n = view_count(g, index);
    // Something to fix by hand: the count stands out, as "Waiting on me" does.
    let warn = def.id == crate::app::TICKETS_TO_CHECK && n > 0;
    let count_tone = warn.then_some(g.theme.tones.orange);
    let row = view_row(ui, &clean_label(def), icon, n, selected, count_tone);
    if row.clicked() && !selected {
        super::super::views::pick_built_in(g, index);
    }
}

/// The views by next step: what waits on me, on the others, to deploy. Each
/// lists its MRs as the cockpit's counters do; a second click shows them all.
pub(super) fn next_views(g: &mut GuiApp, ui: &mut Ui) {
    use crate::next_step::{Bucket, OTHERS_KEY};
    let app = &g.app;
    let steps = g
        .memo
        .next_steps
        .get(&app.project_id, (), || crate::next_step::all(app));
    let count = |key: &str| {
        let buckets = Bucket::of_key(key);
        steps
            .values()
            .filter(|s| buckets.contains(&s.bucket()))
            .count()
    };
    let current = g
        .app
        .focus
        .as_ref()
        .filter(|_| !super::super::views::sets_filters(g))
        .map(|f| f.key.clone());
    let mut picked = None;
    for (key, label, icon) in [
        (Bucket::OnMe.key(), tl("Waiting on me"), Icon::Target),
        (OTHERS_KEY, tl("Waiting on others"), Icon::Hourglass),
        (Bucket::ToDeploy.key(), tl("To promote"), Icon::ArrowUp),
    ] {
        let n = count(key);
        let selected = current.as_deref() == Some(key);
        let highlight = (key == Bucket::OnMe.key() && n > 0).then_some(g.theme.tones.orange);
        let row = view_row(ui, label, Some(icon), n, selected, highlight);
        let tip = tl(if selected {
            "Click to show them all"
        } else {
            "Click to show only these"
        });
        if row.tip(tip).clicked() {
            picked = Some((key, label, selected));
        }
    }
    match picked {
        Some((_, _, true)) => g.next_focus = Some(None),
        Some((key, label, false)) => {
            super::super::views::leave_filters(g);
            g.focus_on(key, label);
        }
        None => {}
    }
}

/// A row of the views: the kit's, as in the other pages' side panels.
fn view_row(
    ui: &mut Ui,
    label: &str,
    icon: Option<Icon>,
    count: usize,
    selected: bool,
    count_tone: Option<Tone>,
) -> egui::Response {
    let count = count.to_string();
    let mut row = bevel_widgets::kit::ListRow::new(label)
        .role(egui::Role::Button)
        .leading(move |painter, rect, color| match icon {
            Some(icon) => icons::paint(painter, rect, icon, color),
            None => {
                painter.circle_filled(rect.center(), 2.0, color);
            }
        })
        .trailing(&count)
        .selected(selected);
    if let Some(tone) = count_tone {
        row = row.trailing_tone(tone);
    }
    ui.add(row)
}
