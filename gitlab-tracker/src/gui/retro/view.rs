//! The page's parts: the figures, the day-by-day chart beside the facts
//! worth discussing, then what came back and the longest waits.

use super::*;
use bevel_widgets::kit::paint::Crisp as _;

/// A mark's tone.
fn tone(theme: &Theme, mark: Mark) -> bevel_theme::Tone {
    match mark {
        Mark::Good => theme.tones.green,
        Mark::Watch => theme.tones.amber,
        Mark::Bad => theme.tones.red,
        Mark::Plain => theme.tones.gray,
    }
}

/// The five figures.
pub(super) fn figures(
    ui: &mut Ui,
    theme: &Theme,
    model: &Model,
    lines: &[Option<(bool, String)>; 2],
) {
    let none = || "—".to_string();
    let versus = |i: usize| match &lines[i] {
        Some((true, text)) => (text.clone(), Some(theme.tones.green.fg)),
        Some((false, text)) => (text.clone(), Some(theme.tones.red.fg)),
        None if i == 0 => (tl("from up for review").to_string(), None),
        None => (tl("of the merged MRs").to_string(), None),
    };
    let delivered = match model.tickets.filter(|n| *n > 0) {
        Some(n) => tn(n as u64, "{n} ticket", "{n} tickets"),
        None => tn(model.merged as u64, "{n} MR", "{n} MRs"),
    };
    let still = (model.still_open > 0)
        .then(|| tn(model.still_open as u64, "{n} still open", "{n} still open"));
    let delivered_caption = if model.tickets.is_some_and(|n| n > 0) {
        let merged = tn(model.merged as u64, "{n} MR merged", "{n} MRs merged");
        match still {
            Some(still) => format!("{merged} · {still}"),
            None => merged,
        }
    } else {
        still.unwrap_or_else(|| tl("all merged").to_string())
    };
    let scope_caption = format!(
        "{} · {}",
        tf(
            "{n} joined in its last {days} days",
            &[
                ("n", &model.late.to_string()),
                ("days", &model.late_days.to_string())
            ]
        ),
        tf("{n} moved out", &[("n", &model.moved_out.to_string())]),
    );
    let (first, first_color) = versus(0);
    let (merge, merge_color) = versus(1);
    let reverts = model.undone.len();
    let undone = if reverts == 0 && model.hotfixes == 0 {
        tl("Nothing").to_string()
    } else {
        tn(reverts as u64, "{n} revert", "{n} reverts")
    };
    let undone_caption = format!(
        "{} · {}",
        model
            .undone
            .first()
            .map(|u| tf("!{id}, by !{by}", &[("id", &u.id), ("by", &u.by)]))
            .unwrap_or_else(|| tl("no revert").to_string()),
        tn(model.hotfixes as u64, "{n} hotfix", "{n} hotfixes"),
    );
    board::figures(
        ui,
        theme,
        &[
            board::Figure {
                label: tl("Delivered").into(),
                value: delivered,
                value_color: None,
                caption: delivered_caption,
                caption_color: None,
            },
            board::Figure {
                label: tl("Scope").into(),
                value: tn(model.scope as u64, "{n} MR", "{n} MRs"),
                value_color: None,
                caption: scope_caption,
                caption_color: (model.late + model.moved_out > 0).then_some(theme.tones.amber.fg),
            },
            board::Figure {
                label: tl("First review (median)").into(),
                value: model
                    .figures
                    .first_review
                    .map_or_else(none, board::duration_text),
                value_color: None,
                caption: first,
                caption_color: first_color,
            },
            board::Figure {
                label: tl("Approved → merged (median)").into(),
                value: model
                    .figures
                    .to_merge
                    .map_or_else(none, board::duration_text),
                value_color: None,
                caption: merge,
                caption_color: merge_color,
            },
            board::Figure {
                label: tl("Undone").into(),
                value: undone,
                value_color: (reverts > 0).then_some(theme.tones.red.fg),
                caption: undone_caption,
                caption_color: None,
            },
        ],
    );
}

/// A card at `width`, with its title.
pub(super) fn card(
    ui: &mut Ui,
    theme: &Theme,
    width: f32,
    title: &str,
    body: impl FnOnce(&mut Ui),
) {
    ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
        card_frame(ui, theme)
            .inner_margin(egui::Margin::symmetric(16, 14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.label(semibold(title, theme.text_size));
                ui.add_space(2.0);
                body(ui);
            });
    });
}

/// Two cards side by side (one under the other on a narrow window), the
/// first `share` of the width.
fn pair(
    ui: &mut Ui,
    share: f32,
    first: impl FnOnce(&mut Ui, f32),
    second: impl FnOnce(&mut Ui, f32),
) {
    let gap = 12.0;
    let narrow = ui.available_width() < 900.0;
    let total = ui.available_width();
    let (a, b) = if narrow {
        (total, total)
    } else {
        ((total - gap) * share, (total - gap) * (1.0 - share))
    };
    let layout = if narrow {
        Layout::top_down(Align::Min)
    } else {
        Layout::left_to_right(Align::Min)
    };
    ui.with_layout(layout, |ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(gap);
        first(ui, a);
        second(ui, b);
    });
}

/// The chart beside the facts; the MR clicked in neither (none: no link).
pub(super) fn middle(ui: &mut Ui, theme: &Theme, model: &Model) -> Option<String> {
    pair(
        ui,
        0.6,
        |ui, w| {
            card(ui, theme, w, tl("How it went · day by day"), |ui| {
                chart(ui, theme, model, 200.0)
            })
        },
        |ui, w| {
            card(ui, theme, w, tl("Worth discussing"), |ui| {
                facts(ui, theme, model, theme.text_size - 0.5);
            });
        },
    );
    None
}

/// The facts worth discussing, their text at `size`.
pub(super) fn facts(ui: &mut Ui, theme: &Theme, model: &Model, size: f32) {
    if model.facts.is_empty() {
        ui.label(muted(theme, tl("Nothing stands out.")));
    }
    for fact in &model.facts {
        ui.horizontal_top(|ui| {
            let t = tone(theme, fact.mark);
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(size + 3.0), Sense::hover());
            ui.painter()
                .circle_filled(rect.center(), (size + 3.0) / 2.0 - 1.0, t.bg);
            let sign = match fact.mark {
                Mark::Good => "+",
                Mark::Watch | Mark::Bad => "!",
                Mark::Plain => "·",
            };
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                sign,
                egui::FontId::proportional(size - 2.0),
                t.fg,
            );
            ui.add(
                egui::Label::new(
                    egui::RichText::new(&fact.text)
                        .color(theme.palette.text)
                        .size(size),
                )
                .wrap(),
            );
        });
    }
}

/// The burn-up: the MRs in the milestone each day, those merged, the reverts.
pub(super) fn chart(ui: &mut Ui, theme: &Theme, model: &Model, height: f32) {
    let scope_color = theme.palette.text_muted;
    let merged_color = theme.tones.blue.fg;
    ui.horizontal(|ui| {
        legend(ui, theme, scope_color, tl("MRs in the milestone"));
        ui.add_space(10.0);
        legend(ui, theme, merged_color, tl("Merged"));
        ui.add_space(10.0);
        legend(ui, theme, theme.tones.red.fg, tl("Revert merged"));
    });
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let days = &model.days;
    if days.len() < 2 {
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            tl("Too short to draw."),
            egui::FontId::proportional(theme.text_size - 1.0),
            theme.palette.text_muted,
        );
        return;
    }
    let plot = egui::Rect::from_min_max(
        rect.min + Vec2::new(28.0, 6.0),
        rect.max - Vec2::new(6.0, 20.0),
    );
    let top = days
        .iter()
        .map(|d| d.scope.max(d.merged))
        .max()
        .unwrap_or(1)
        .max(1) as f32;
    let x = |i: usize| plot.left() + plot.width() * i as f32 / (days.len() - 1) as f32;
    let y = |v: usize| plot.bottom() - plot.height() * v as f32 / top;
    let painter = ui.painter_at(rect);
    let font = egui::FontId::proportional(theme.text_size - 2.5);
    // The scale: zero, half, top.
    for v in [0, (top as usize).div_ceil(2), top as usize] {
        painter.text(
            egui::pos2(plot.left() - 6.0, y(v)),
            egui::Align2::RIGHT_CENTER,
            v.to_string(),
            font.clone(),
            theme.palette.text_muted,
        );
        painter.hairline_h(plot.x_range(), y(v), theme.palette.border_soft);
    }
    for (i, anchor) in [
        (0, egui::Align2::LEFT_TOP),
        (days.len() - 1, egui::Align2::RIGHT_TOP),
    ] {
        painter.text(
            egui::pos2(x(i), plot.bottom() + 5.0),
            anchor,
            crate::utils::day_text(days[i].day),
            font.clone(),
            theme.palette.text_muted,
        );
    }
    let line = |values: Vec<usize>| -> Vec<egui::Pos2> {
        values
            .iter()
            .enumerate()
            .map(|(i, v)| egui::pos2(x(i), y(*v)))
            .collect()
    };
    painter.add(egui::Shape::dashed_line(
        &line(days.iter().map(|d| d.scope).collect()),
        egui::Stroke::new(1.5, scope_color),
        5.0,
        4.0,
    ));
    painter.add(egui::Shape::line(
        line(days.iter().map(|d| d.merged).collect()),
        egui::Stroke::new(2.5, merged_color),
    ));
    for u in &model.undone {
        if let Some(i) = days.iter().position(|d| d.day == u.day) {
            painter.circle_filled(egui::pos2(x(i), y(days[i].merged)), 4.5, theme.tones.red.fg);
        }
    }
    // On hover, the day under the pointer.
    if let Some(pos) = response.hover_pos() {
        let i = (((pos.x - plot.left()) / plot.width()) * (days.len() - 1) as f32)
            .round()
            .clamp(0.0, (days.len() - 1) as f32) as usize;
        let d = days[i];
        painter.hairline_v(x(i), plot.y_range(), theme.palette.text_muted);
        response.rich(
            Tip::new()
                .title(crate::utils::day_text(d.day))
                .text(tn(
                    d.scope as u64,
                    "{n} MR in the milestone",
                    "{n} MRs in the milestone",
                ))
                .text(tn(d.merged as u64, "{n} merged", "{n} merged")),
        );
    }
}

fn legend(ui: &mut Ui, theme: &Theme, color: Color32, text: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(14.0, 10.0), Sense::hover());
    ui.painter().line_segment(
        [rect.left_center(), rect.right_center()],
        egui::Stroke::new(2.5, color),
    );
    ui.label(muted(theme, text).size(theme.text_size - 1.5));
}

/// An MR's id as a link; whether it was clicked.
fn mr_link(ui: &mut Ui, theme: &Theme, id: &str, title: &str) -> bool {
    ui.add_sized(
        Vec2::new(44.0, 18.0),
        egui::Label::new(
            egui::RichText::new(format!("!{id}"))
                .color(theme.palette.accent)
                .size(theme.text_size - 1.0),
        )
        .sense(Sense::click()),
    )
    .rich(
        Tip::new()
            .title(format!("!{id}"))
            .text(title)
            .text(tl("Opens the MR")),
    )
    .clicked()
}

/// A row of a list card: the MR's link, a text, and a value on the right.
fn row(
    ui: &mut Ui,
    theme: &Theme,
    id: &str,
    title: &str,
    text: &str,
    value: &str,
    color: Color32,
) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        clicked = mr_link(ui, theme, id, title);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                egui::RichText::new(value)
                    .color(color)
                    .size(theme.text_size - 1.0),
            );
            ui.add(
                egui::Label::new(
                    egui::RichText::new(text)
                        .color(theme.palette.text_secondary)
                        .size(theme.text_size - 1.0),
                )
                .truncate()
                .show_tooltip_when_elided(false),
            );
        });
    });
    clicked
}

/// What came back, the longest waits and the team notes; the MR clicked.
pub(super) fn bottom(g: &mut GuiApp, ui: &mut Ui, theme: &Theme, model: &Model) -> Option<String> {
    let mut back = None;
    let mut wait = None;
    let gap = 12.0;
    let total = ui.available_width();
    let narrow = total < 1100.0;
    let (lists, notes_width) = if narrow {
        (total, total)
    } else {
        ((total - 2.0 * gap) * 0.3, (total - 2.0 * gap) * 0.4)
    };
    let layout = if narrow {
        Layout::top_down(Align::Min)
    } else {
        Layout::left_to_right(Align::Min)
    };
    ui.with_layout(layout, |ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(gap);
        pair_cards(ui, theme, model, lists, &mut back, &mut wait);
        card(ui, theme, notes_width, tl("Team notes"), |ui| {
            ui.label(
                muted(theme, tl("kept on this machine · in the Markdown copy"))
                    .size(theme.text_size - 2.0),
            );
            notes::columns(g, ui, &model.title, false);
        });
    });
    back.or(wait)
}

/// The two list cards: what came back, the longest waits.
pub(super) fn pair_cards(
    ui: &mut Ui,
    theme: &Theme,
    model: &Model,
    width: f32,
    back: &mut Option<String>,
    wait: &mut Option<String>,
) {
    card(ui, theme, width, tl("MRs that came back"), |ui| {
        if model.back.is_empty() {
            ui.label(muted(theme, tl("None: no revert, no MR sent back twice.")));
        }
        for b in &model.back {
            let t = tone(theme, b.mark);
            if row(ui, theme, &b.id, &b.title, &b.title, &b.what, t.fg) {
                *back = Some(b.id.clone());
            }
        }
    });
    card(
        ui,
        theme,
        width,
        tl("Longest waits · from up for review"),
        |ui| {
            if model.waits.is_empty() {
                ui.label(muted(theme, tl("No step took half a day or more.")));
            }
            for w in &model.waits {
                let color = if w.days >= 2.0 {
                    theme.tones.red.fg
                } else {
                    theme.tones.amber.fg
                };
                let value = board::duration_text(w.days);
                if row(
                    ui,
                    theme,
                    &w.id,
                    &w.title,
                    stage_name(w.stage),
                    &value,
                    color,
                ) {
                    *wait = Some(w.id.clone());
                }
            }
        },
    );
}
