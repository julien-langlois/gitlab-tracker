//! The portfolio's table: one line per project, each column a figure of its
//! tab, the whole line a button to the project's Cockpit.

use super::*;

/// The columns: their header and share of the width.
fn columns() -> [(&'static str, f32); 9] {
    [
        (tl("Project"), 0.16),
        (tl("What needs attention"), 0.19),
        (tl("Pipeline"), 0.10),
        (tl("Open MRs"), 0.07),
        (tl("For you"), 0.06),
        (tl("Next release"), 0.12),
        (tl("Production"), 0.10),
        (tl("Last delivery note"), 0.11),
        (tl("Merges · 6 weeks"), 0.09),
    ]
}

/// A line's height.
const LINE: f32 = 54.0;

/// The table in a card; the tab of the project clicked.
pub(super) fn table(ui: &mut Ui, theme: &Theme, rows: &[Row]) -> Option<usize> {
    let p = &theme.palette;
    let mut clicked = None;
    card_frame(ui, theme)
        .inner_margin(egui::Margin::symmetric(0, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            let width = ui.available_width();
            let pad = 14.0;
            let inner = width - 2.0 * pad;
            let starts: Vec<f32> = columns()
                .iter()
                .scan(pad, |x, (_, share)| {
                    let at = *x;
                    *x += share * inner;
                    Some(at)
                })
                .collect();
            let widths: Vec<f32> = columns().iter().map(|(_, s)| s * inner - 10.0).collect();
            // The headers.
            let (head, _) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::hover());
            for ((title, _), (x, w)) in columns().iter().zip(starts.iter().zip(&widths)) {
                let galley = super::super::board::one_line(
                    ui,
                    title,
                    fonts::medium(theme.text_size - 2.0),
                    p.text_muted,
                    *w,
                );
                ui.painter().galley(
                    egui::pos2(head.left() + x, head.center().y - galley.size().y / 2.0),
                    galley,
                    p.text_muted,
                );
            }
            ui.painter()
                .hairline_h(head.x_range(), head.bottom() - 0.5, p.border_soft);
            for (index, row) in rows.iter().enumerate() {
                if line(ui, theme, row, index, &starts, &widths) {
                    clicked = Some(row.tab);
                }
            }
        });
    clicked
}

/// One project's line; whether it was clicked.
fn line(
    ui: &mut Ui,
    theme: &Theme,
    row: &Row,
    index: usize,
    starts: &[f32],
    widths: &[f32],
) -> bool {
    let p = &theme.palette;
    let t = &theme.tones;
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, LINE), Sense::click());
    let first = row
        .flags
        .first()
        .map_or_else(|| attention_text(row), |f| f.text.clone());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{}: {first}", row.name))
    });
    if response.hovered() {
        ui.painter().rect_filled(rect, 0.0, p.raised);
    } else if index % 2 == 1 {
        ui.painter()
            .rect_filled(rect, 0.0, p.panel.gamma_multiply(0.6));
    }
    if index > 0 {
        ui.painter()
            .hairline_h(rect.x_range(), rect.top() + 0.5, p.border_soft);
    }
    let size = theme.text_size - 1.0;
    let small = theme.text_size - 2.5;
    let top = rect.top() + 17.0;
    let bottom = rect.top() + 36.0;
    let x = |column: usize| rect.left() + starts[column];
    let text = |column: usize, y: f32, s: &str, font: egui::FontId, color: Color32| {
        let galley = super::super::board::one_line(ui, s, font, color, widths[column]);
        ui.painter().galley(
            egui::pos2(x(column), y - galley.size().y / 2.0),
            galley,
            color,
        );
    };

    // Project: a dot in the tone of its worst, its name, its address.
    let dot = level_tone(theme, row.level).map_or(p.text_muted, |tone| tone.fg);
    ui.painter()
        .circle_filled(egui::pos2(x(0) + 4.0, top), 4.0, dot);
    let name_col = |s: &str, y: f32, font: egui::FontId, color: Color32| {
        let galley = super::super::board::one_line(ui, s, font, color, widths[0] - 14.0);
        ui.painter().galley(
            egui::pos2(x(0) + 14.0, y - galley.size().y / 2.0),
            galley,
            color,
        );
    };
    name_col(&row.name, top, fonts::medium(size), p.text);
    name_col(
        &row.place,
        bottom,
        egui::FontId::proportional(small),
        p.text_muted,
    );

    // What needs attention, on two lines at most.
    let color = match row.level {
        Level::Red => t.red.fg,
        Level::Amber => t.amber.fg,
        _ => p.text_muted,
    };
    let lines: Vec<String> = if row.flags.is_empty() {
        vec![attention_text(row)]
    } else {
        row.flags.iter().map(|f| f.text.clone()).collect()
    };
    text(1, top, &lines[0], egui::FontId::proportional(size), color);
    if lines.len() > 1 {
        let rest = if lines.len() > 2 {
            format!("{} · +{}", lines[1], lines.len() - 2)
        } else {
            lines[1].clone()
        };
        text(1, bottom, &rest, egui::FontId::proportional(small), color);
    }

    // The default branch's latest pipeline.
    if let Some((branch, state)) = &row.branch {
        let (word, tone) = match state {
            BranchState::Passing => (tl("passing"), t.green),
            BranchState::Failing => (tl("failing"), t.red),
            BranchState::Running => (tl("running"), t.blue),
            BranchState::Unknown => (tl("not read yet"), t.gray),
        };
        chip(ui, theme, egui::pos2(x(2), top), word, tone);
        text(
            2,
            bottom,
            branch,
            egui::FontId::monospace(small),
            p.text_muted,
        );
    }

    // Open MRs, blocked under.
    let right = |column: usize, y: f32, s: &str, font: egui::FontId, color: Color32| {
        let galley = super::super::board::one_line(ui, s, font, color, widths[column]);
        ui.painter().galley(
            egui::pos2(
                x(column) + widths[column] - galley.size().x,
                y - galley.size().y / 2.0,
            ),
            galley,
            color,
        );
    };
    right(3, top, &row.open.to_string(), fonts::medium(size), p.text);
    if row.blocked > 0 {
        right(
            3,
            bottom,
            &tn(row.blocked as u64, "{n} blocked", "{n} blocked"),
            egui::FontId::proportional(small),
            t.red.fg,
        );
    }
    right(
        4,
        top,
        &row.for_me.to_string(),
        fonts::medium(size),
        if row.for_me > 0 {
            t.amber.fg
        } else {
            p.text_muted
        },
    );

    // The next release.
    match &row.release {
        Some(r) => {
            text(5, top, &r.title, fonts::medium(size), p.text);
            let tone = match r.days_left {
                Some(d) if d < 0 && r.remaining > 0 => t.red.fg,
                _ if r.at_risk => t.amber.fg,
                _ => p.text_muted,
            };
            let left = tn(r.remaining as u64, "{n} MR to merge", "{n} MRs to merge");
            text(
                5,
                bottom,
                &format!("{} · {left}", release_text(r)),
                egui::FontId::proportional(small),
                tone,
            );
        }
        None => text(
            5,
            top,
            tl("no release planned"),
            egui::FontId::proportional(size),
            p.text_muted,
        ),
    }

    // Production.
    match &row.production {
        Some(prod) => {
            text(
                6,
                top,
                prod.version.as_deref().unwrap_or("—"),
                egui::FontId::monospace(size - 0.5),
                p.text,
            );
            let under = match prod.deployed {
                Some(at) => tf(
                    "{branch} · {day}",
                    &[("branch", &prod.branch), ("day", &date_text(at))],
                ),
                None => prod.branch.clone(),
            };
            text(
                6,
                bottom,
                &under,
                egui::FontId::proportional(small),
                p.text_muted,
            );
        }
        None => text(
            6,
            top,
            tl("no tracked production branch"),
            egui::FontId::proportional(small),
            p.text_muted,
        ),
    }

    // The last delivery note.
    match &row.delivered {
        Some((branch, at)) => {
            text(
                7,
                top,
                &tf(
                    "{branch} · {day}",
                    &[("branch", branch), ("day", &date_text(*at))],
                ),
                egui::FontId::proportional(size),
                p.text,
            );
        }
        None => text(7, top, "—", egui::FontId::proportional(size), p.text_muted),
    }

    // The merges of the last weeks, as bars.
    let most = row.weekly.iter().copied().max().unwrap_or(0).max(1) as f32;
    let base = rect.top() + 40.0;
    for (i, n) in row.weekly.iter().enumerate() {
        let h = 3.0 + 22.0 * *n as f32 / most;
        let bar = Rect::from_min_max(
            egui::pos2(x(8) + i as f32 * 11.0, base - h),
            egui::pos2(x(8) + i as f32 * 11.0 + 8.0, base),
        );
        ui.painter()
            .rect_filled(bar, CornerRadius::same(2), t.blue.fg.gamma_multiply(0.7));
    }
    let total: u32 = row.weekly.iter().sum();
    let galley = ui.painter().layout_no_wrap(
        total.to_string(),
        egui::FontId::proportional(small),
        p.text_muted,
    );
    ui.painter().galley(
        egui::pos2(
            x(8) + row.weekly.len() as f32 * 11.0 + 6.0,
            base - galley.size().y,
        ),
        galley,
        p.text_muted,
    );

    let mut tip = Tip::new()
        .title(&row.name)
        .text(tl("Opens its tab on the Cockpit"));
    for flag in &row.flags {
        let tone = level_tone(theme, flag.level).map_or(p.text_muted, |tone| tone.fg);
        tip = tip.dot(tone, flag.text.as_str());
    }
    let response = response.rich(tip);
    super::super::widgets::focus_ring(ui, theme, &response, 0);
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}
