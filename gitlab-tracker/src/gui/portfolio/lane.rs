//! "Coming up": the next two weeks of every project on one lane each — its
//! releases' due dates and its deploy freezes.

use super::*;

/// The lane's left column, with the projects' names.
const NAMES: f32 = 140.0;

/// The lane in a card; nothing when no project has a date to come.
pub(super) fn lane(ui: &mut Ui, theme: &Theme, rows: &[Row], now: DateTime<Utc>) {
    let p = &theme.palette;
    let with_dates: Vec<&Row> = rows.iter().filter(|r| !r.events.is_empty()).collect();
    card_frame(ui, theme)
        .inner_margin(egui::Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(semibold(
                    tf(
                        "Coming up · next {n} days",
                        &[("n", &AHEAD_DAYS.to_string())],
                    ),
                    theme.text_size,
                ));
                ui.label(
                    muted(
                        theme,
                        tl("releases' due dates and deploy freezes of every project, on one line"),
                    )
                    .size(theme.text_size - 1.5),
                );
            });
            ui.add_space(10.0);
            if with_dates.is_empty() {
                ui.label(muted(
                    theme,
                    tf(
                        "No release due and no freeze in the next {n} days.",
                        &[("n", &AHEAD_DAYS.to_string())],
                    ),
                ));
                return;
            }
            let today = now.with_timezone(&chrono::Local).date_naive();
            let width = ui.available_width();
            let day_width = (width - NAMES) / AHEAD_DAYS as f32;
            // The days.
            let (head, _) = ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::hover());
            for i in 0..AHEAD_DAYS {
                let day = today + Duration::days(i);
                let left = head.left() + NAMES + i as f32 * day_width;
                let weekend = matches!(day.format("%u").to_string().as_str(), "6" | "7");
                let color = if i == 0 {
                    p.accent
                } else if weekend {
                    p.text_muted.gamma_multiply(0.7)
                } else {
                    p.text_muted
                };
                ui.painter()
                    .hairline_v(left + 0.5, head.y_range(), p.border_soft);
                let galley = super::super::board::one_line(
                    ui,
                    &day_text(day),
                    egui::FontId::proportional(theme.text_size - 3.0),
                    color,
                    day_width - 6.0,
                );
                ui.painter()
                    .galley(egui::pos2(left + 4.0, head.top() + 2.0), galley, color);
            }
            for row in with_dates {
                project_lane(ui, theme, row, today, day_width);
            }
        });
}

/// One project's dates: as many lines as its dates overlap.
fn project_lane(ui: &mut Ui, theme: &Theme, row: &Row, today: chrono::NaiveDate, day_width: f32) {
    let p = &theme.palette;
    let t = &theme.tones;
    // Each date on the first line where it does not meet another.
    let mut lines: Vec<Vec<&Event>> = Vec::new();
    for e in &row.events {
        match lines
            .iter_mut()
            .find(|l| l.iter().all(|o| o.end < e.start || e.end < o.start))
        {
            Some(l) => l.push(e),
            None => lines.push(vec![e]),
        }
    }
    for (n, events) in lines.iter().enumerate() {
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::hover());
        ui.painter()
            .hairline_h(rect.x_range(), rect.top() + 0.5, p.border_soft);
        if n == 0 {
            let galley = super::super::board::one_line(
                ui,
                &row.name,
                egui::FontId::proportional(theme.text_size - 1.5),
                p.text_secondary,
                NAMES - 10.0,
            );
            ui.painter().galley(
                egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0),
                galley,
                p.text_secondary,
            );
        }
        for e in events {
            let from = (e.start - today).num_days().clamp(0, AHEAD_DAYS - 1) as f32;
            let to = (e.end - today).num_days().clamp(0, AHEAD_DAYS - 1) as f32 + 1.0;
            let bar = Rect::from_min_max(
                egui::pos2(
                    rect.left() + NAMES + from * day_width + 1.0,
                    rect.top() + 3.0,
                ),
                egui::pos2(
                    rect.left() + NAMES + to * day_width - 1.0,
                    rect.bottom() - 3.0,
                ),
            );
            let tone = match e.kind {
                EventKind::Release { late: true, .. } => t.red,
                EventKind::Release { at_risk: true, .. } => t.amber,
                EventKind::Release { .. } => t.green,
                EventKind::Freeze => t.purple,
            };
            ui.painter()
                .rect_filled(bar, CornerRadius::same(5), tone.bg);
            let galley = super::super::board::one_line(
                ui,
                &e.text,
                egui::FontId::proportional(theme.text_size - 2.5),
                tone.fg,
                (bar.width() - 10.0).max(0.0),
            );
            ui.painter().galley(
                egui::pos2(bar.left() + 6.0, bar.center().y - galley.size().y / 2.0),
                galley,
                tone.fg,
            );
            ui.interact(
                bar,
                ui.scope_id().with((row.tab, n, e.start)),
                Sense::hover(),
            )
            .rich(Tip::new().title(&row.name).text(e.text.as_str()));
        }
    }
}
