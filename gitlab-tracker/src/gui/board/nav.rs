//! The pages' left panel: headers, groups, notes, items, checks, segmented controls, switches.

use super::*;

/// The side panel's heading: the page's name over a line of context.
pub fn nav_header(ui: &mut Ui, theme: &Theme, title: &str, subtitle: &str) {
    egui::Frame::new()
        .inner_margin(Margin {
            left: 14,
            right: 14,
            top: 14,
            bottom: 12,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.label(semibold(title, theme.text_size + 1.0));
            ui.add(egui::Label::new(muted(theme, subtitle)).wrap());
        });
    rule(ui, theme);
}

/// A group of the side panel, under a small title.
pub fn nav_group(ui: &mut Ui, theme: &Theme, title: &str, body: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .inner_margin(Margin {
            left: 8,
            right: 8,
            top: 12,
            bottom: 4,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            if !title.is_empty() {
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    ui.label(
                        semibold(title, theme.text_size - 1.5).color(theme.palette.text_secondary),
                    );
                });
                ui.add_space(4.0);
            }
            body(ui);
        });
}

/// A note at the foot of the side panel, wrapped.
pub fn nav_note(ui: &mut Ui, theme: &Theme, text: &str) {
    egui::Frame::new()
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(muted(theme, text).size(theme.text_size - 1.5)).wrap());
        });
}

/// A view of the side panel: its label, a dot before it when given, a count
/// (or any short text) on the right; highlighted when `selected`.
pub fn nav_item(
    ui: &mut Ui,
    _theme: &Theme,
    label: &str,
    trailing: &str,
    dot: Option<Color32>,
    selected: bool,
) -> egui::Response {
    // The kit's row is an option of a list box; here it stands on its own.
    let mut row = bevel_widgets::kit::ListRow::new(label)
        .selected(selected)
        .role(egui::Role::Button);
    if !trailing.is_empty() {
        row = row.trailing(trailing);
    }
    if let Some(color) = dot {
        row = row.leading(move |painter, rect, _| {
            painter.circle_filled(rect.center(), 3.5, color);
        });
    }
    ui.add(row)
}

/// A filter of the side panel that is on or off: a box in `color`, checked
/// when `on`, its label (dimmed when off) and a count on the right.
pub fn nav_check(
    ui: &mut Ui,
    _theme: &Theme,
    label: &str,
    trailing: &str,
    color: Color32,
    on: bool,
) -> egui::Response {
    let mut shown = on;
    let tone = bevel_widgets::kit::Tone::new(Color32::TRANSPARENT, color);
    let mut row = bevel_widgets::kit::ListRow::new(label).checkbox_in(&mut shown, tone);
    if !trailing.is_empty() {
        row = row.trailing(trailing);
    }
    ui.add(row)
}

/// A segmented control ([`bevel_widgets::kit::Segmented`]); the segment
/// clicked (or picked with the arrow keys), if any.
/// The width [`segmented`] takes with `labels`, to plan a row before drawing
/// it (the kit's segments: 12 points each side of a label, a 3-point inset).
pub fn segmented_width(ui: &Ui, labels: &[&str]) -> f32 {
    let kit = bevel_widgets::kit::Kit::for_ui(ui);
    let font = kit.medium_font(-0.5);
    let text: f32 = labels
        .iter()
        .map(|l| {
            ui.painter()
                .layout_no_wrap((*l).to_owned(), font.clone(), egui::Color32::PLACEHOLDER)
                .size()
                .x
                + 24.0
        })
        .sum();
    text + 6.0
}

pub fn segmented(
    ui: &mut Ui,
    _theme: &Theme,
    id: &str,
    labels: &[&str],
    selected: usize,
) -> Option<usize> {
    let mut picked = selected;
    ui.add(bevel_widgets::kit::Segmented::new(&mut picked, labels).id_salt(id));
    (picked != selected).then_some(picked)
}

/// A [`segmented`] control of the side panel, starting where its heading does.
pub fn nav_segmented(
    ui: &mut Ui,
    theme: &Theme,
    id: &str,
    labels: &[&str],
    selected: usize,
) -> Option<usize> {
    nav_inset(ui, |ui| segmented(ui, theme, id, labels, selected))
}

/// What a group of the side panel holds besides rows: starts where its heading does.
pub fn nav_inset<R>(ui: &mut Ui, body: impl FnOnce(&mut Ui) -> R) -> R {
    let margin = Margin {
        left: 6,
        ..Margin::ZERO
    };
    egui::Frame::new().inner_margin(margin).show(ui, body).inner
}

/// A switch on its own line of the side panel, its label cut to the panel's
/// width (the whole label on hover when cut); whether it was clicked.
pub fn nav_switch(ui: &mut Ui, theme: &Theme, on: bool, label: &str) -> bool {
    nav_switch_count(ui, theme, on, label, "")
}

/// [`nav_switch`] with a count at the end of the line, as the checks have.
pub fn nav_switch_count(
    ui: &mut Ui,
    _theme: &Theme,
    on: bool,
    label: &str,
    trailing: &str,
) -> bool {
    let mut shown = on;
    let mut row = bevel_widgets::kit::ListRow::new(label).switch(&mut shown);
    if !trailing.is_empty() {
        row = row.trailing(trailing);
    }
    ui.add(row).clicked()
}
