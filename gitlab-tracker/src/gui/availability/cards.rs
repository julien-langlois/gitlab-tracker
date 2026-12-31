//! The three cards under the calendar: the reviews waiting on someone away,
//! the code only someone away knows, the team's days left before the next
//! dates.

use super::*;

/// The cards side by side (one under the other on a narrow window).
pub(super) fn cards(g: &mut GuiApp, ui: &mut Ui, theme: &Theme, model: &Model) {
    let gap = 12.0;
    let narrow = ui.available_width() < 900.0;
    let width = if narrow {
        ui.available_width()
    } else {
        (ui.available_width() - 2.0 * gap) / 3.0
    };
    let mut open = None;
    let layout = if narrow {
        Layout::top_down(Align::Min)
    } else {
        Layout::left_to_right(Align::Min)
    };
    ui.with_layout(layout, |ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(gap);
        let card = |ui: &mut Ui, body: &mut dyn FnMut(&mut Ui)| {
            ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
                card_frame(ui, theme)
                    .inner_margin(egui::Margin::symmetric(16, 14))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 6.0;
                        body(ui);
                    });
            });
        };
        card(ui, &mut |ui| {
            if let Some(id) = reviews(ui, theme, model) {
                open = Some(id);
            }
        });
        card(ui, &mut |ui| {
            if let Some(id) = lonely(ui, theme, model) {
                open = Some(id);
            }
        });
        card(ui, &mut |ui| dues(ui, theme, model));
    });
    if let Some(id) = open {
        g.open_mr(&id);
    }
}

/// A card's title and the line under it.
fn heading(ui: &mut Ui, theme: &Theme, title: &str, about: &str) {
    ui.label(semibold(title, theme.text_size));
    ui.label(muted(theme, about).size(theme.text_size - 1.5));
    ui.add_space(4.0);
}

/// A card's quiet line when it has nothing to show.
fn nothing(ui: &mut Ui, theme: &Theme, text: &str) {
    ui.label(muted(theme, text).size(theme.text_size - 1.0));
}

/// An MR's id as a link; whether it was clicked.
fn mr_link(ui: &mut Ui, theme: &Theme, id: &str, title: &str) -> bool {
    let response = ui.add(
        egui::Label::new(
            egui::RichText::new(format!("!{id}"))
                .color(theme.palette.accent)
                .size(theme.text_size - 1.0),
        )
        .sense(Sense::click()),
    );
    response
        .rich(
            Tip::new()
                .title(format!("!{id}"))
                .text(title)
                .text(tl("Opens the MR")),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// The reviews asked of someone away; the MR clicked.
fn reviews(ui: &mut Ui, theme: &Theme, model: &Model) -> Option<String> {
    let p = &theme.palette;
    heading(
        ui,
        theme,
        tl("Reviews waiting on someone away"),
        tl("Who else knows their files, from Code knowledge"),
    );
    if model.reviews.is_empty() {
        nothing(
            ui,
            theme,
            tl("No review waits on someone away in the period."),
        );
        return None;
    }
    let now = Utc::now();
    let mut clicked = None;
    for r in &model.reviews {
        egui::Frame::new()
            .fill(p.panel)
            .stroke(super::super::widgets::hairline(ui.ctx(), p.border_soft))
            .corner_radius(7)
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.horizontal(|ui| {
                    if mr_link(ui, theme, &r.id, &r.title) {
                        clicked = Some(r.id.clone());
                    }
                    ui.add(
                        egui::Label::new(egui::RichText::new(&r.title).color(p.text))
                            .truncate()
                            .show_tooltip_when_elided(false),
                    );
                });
                let mut wait = tf(
                    "Reviewer {name} is away {days}",
                    &[
                        ("name", &r.reviewer),
                        ("days", &days_text(r.away.0, r.away.1)),
                    ],
                );
                if let Some(since) = r.since {
                    wait.push_str(" · ");
                    wait.push_str(&tf(
                        "waiting for {time}",
                        &[(
                            "time",
                            &super::super::board::duration_text(super::super::board::days_between(
                                since, now,
                            )),
                        )],
                    ));
                }
                ui.label(
                    egui::RichText::new(wait)
                        .color(theme.tones.amber.fg)
                        .size(theme.text_size - 1.5),
                );
                let others = match &r.others {
                    None => tl("Code knowledge is being read…").to_string(),
                    Some(names) if names.is_empty() => {
                        tl("Nobody else changed these files in 90 days").to_string()
                    }
                    Some(names) => tf(
                        "Also knows these files: {names}",
                        &[("names", &names.join(", "))],
                    ),
                };
                ui.label(
                    egui::RichText::new(others)
                        .color(p.text_secondary)
                        .size(theme.text_size - 1.5),
                );
            });
    }
    clicked
}

/// The folders only someone away knows, that an open MR changes; the MR clicked.
fn lonely(ui: &mut Ui, theme: &Theme, model: &Model) -> Option<String> {
    let p = &theme.palette;
    heading(
        ui,
        theme,
        tl("Code only someone away knows"),
        tl("Folders one person knows in Code knowledge, that an open MR changes"),
    );
    if model.lonely.is_empty() {
        nothing(
            ui,
            theme,
            tl("No open MR changes code that only someone away knows."),
        );
        return None;
    }
    let mut clicked = None;
    for (i, l) in model.lonely.iter().enumerate() {
        if i > 0 {
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
            ui.painter()
                .hairline_h(rect.x_range(), rect.center().y, p.border_soft);
        }
        ui.horizontal_top(|ui| {
            let (dot, _) = ui.allocate_exact_size(Vec2::new(8.0, 16.0), Sense::hover());
            let soon = l.away.0 <= Utc::now().date_naive() + Duration::days(2);
            let tone = if soon {
                theme.tones.red
            } else {
                theme.tones.amber
            };
            ui.painter()
                .circle_filled(egui::pos2(dot.center().x, dot.top() + 8.0), 4.0, tone.fg);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(
                    egui::RichText::new(&l.folder)
                        .monospace()
                        .size(theme.text_size - 1.0),
                );
                ui.label(
                    egui::RichText::new(tf(
                        "Only {name}, away {days}",
                        &[("name", &l.name), ("days", &days_text(l.away.0, l.away.1))],
                    ))
                    .color(p.text_secondary)
                    .size(theme.text_size - 1.5),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(muted(theme, tl("Changed by")).size(theme.text_size - 1.5));
                    for id in &l.mrs {
                        if mr_link(ui, theme, id, &l.folder) {
                            clicked = Some(id.clone());
                        }
                    }
                });
                if !l.helpers.is_empty() {
                    ui.label(
                        muted(
                            theme,
                            tf(
                                "Could learn it: {names}",
                                &[("names", &l.helpers.join(", "))],
                            ),
                        )
                        .size(theme.text_size - 1.5),
                    );
                }
            });
        });
    }
    clicked
}

/// The team's days left before the next dates.
fn dues(ui: &mut Ui, theme: &Theme, model: &Model) {
    let p = &theme.palette;
    heading(
        ui,
        theme,
        tl("Before the next dates"),
        tl("The team's working days left, absences and public holidays counted"),
    );
    if model.dues.is_empty() {
        nothing(ui, theme, tl("No milestone due date and no freeze ahead."));
        return;
    }
    for d in &model.dues {
        egui::Frame::new()
            .fill(p.panel)
            .stroke(super::super::widgets::hairline(ui.ctx(), p.border_soft))
            .corner_radius(7)
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 4.0;
                let when = if d.freeze {
                    tf("starts {day}", &[("day", &day_text(d.day))])
                } else {
                    tf("due {day}", &[("day", &day_text(d.day))])
                };
                let days = tn(
                    d.working_days as u64,
                    "{n} working day",
                    "{n} working days",
                );
                let when = format!("{when} · {days}");
                let name = semibold(&d.name, theme.text_size - 0.5);
                let small = theme.text_size - 1.5;
                let width = |text: &str, font: egui::FontId| {
                    ui.painter()
                        .layout_no_wrap(text.to_string(), font, egui::Color32::PLACEHOLDER)
                        .size()
                        .x
                };
                let both = width(&d.name, bevel_theme::fonts::semibold(theme.text_size - 0.5))
                    + width(&when, egui::FontId::proportional(small));
                let when = muted(theme, when).size(small);
                if both + 12.0 <= ui.available_width() {
                    ui.horizontal(|ui| {
                        ui.label(name);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(when));
                    });
                } else {
                    // Too long for one line: the date goes under the name.
                    ui.label(name);
                    ui.label(when);
                }
                // The days left, and the days away.
                let (bar, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 8.0), Sense::hover());
                ui.painter()
                    .rect_filled(bar, CornerRadius::same(4), p.border_soft);
                if d.person_days > 0 {
                    let left = (d.person_days - d.away_days) as f32 / d.person_days as f32;
                    let split = bar.left() + bar.width() * left;
                    ui.painter().rect_filled(
                        Rect::from_min_max(bar.min, egui::pos2(split, bar.bottom())),
                        CornerRadius::same(4),
                        theme.tones.blue.fg.gamma_multiply(0.7),
                    );
                    if d.away_days > 0 {
                        ui.painter().rect_filled(
                            Rect::from_min_max(egui::pos2(split, bar.top()), bar.max),
                            CornerRadius::same(4),
                            theme.tones.amber.fg.gamma_multiply(0.55),
                        );
                    }
                }
                ui.label(
                    egui::RichText::new(tf(
                        "{left} of {total} person-days left",
                        &[
                            ("left", &(d.person_days - d.away_days).to_string()),
                            ("total", &d.person_days.to_string()),
                        ],
                    ))
                    .color(p.text_secondary)
                    .size(theme.text_size - 1.5),
                );
                if !d.holidays.is_empty() {
                    let days: Vec<String> = d
                        .holidays
                        .iter()
                        .map(|(day, name)| {
                            format!("{} ({})", day_text(*day), drawable_name(ui.ctx(), name))
                        })
                        .collect();
                    ui.label(
                        egui::RichText::new(tf(
                            "Public holidays left out: {days}",
                            &[("days", &days.join(", "))],
                        ))
                        .color(theme.tones.amber.fg)
                        .size(theme.text_size - 1.5),
                    );
                }
                let (verdict, color) = if d.waiting > 0 {
                    (
                        tf(
                            "Tight: {waiting} of its {open} open MRs wait on someone away ({names})",
                            &[
                                ("waiting", &d.waiting.to_string()),
                                ("open", &d.open.to_string()),
                                ("names", &d.on.join(", ")),
                            ],
                        ),
                        theme.tones.amber.fg,
                    )
                } else if d.open == 0 {
                    (tl("No open MR in it").to_string(), p.text_muted)
                } else {
                    (
                        tn(
                            d.open as u64,
                            "{n} open MR, waiting on nobody away",
                            "{n} open MRs, none waiting on someone away",
                        ),
                        theme.tones.green.fg,
                    )
                };
                ui.label(egui::RichText::new(verdict).color(color).size(theme.text_size - 1.5));
            });
    }
}
