//! The period's calendar: a line per person of the project with their
//! absences, then the milestones' due dates and the deploy freezes.

use super::*;
use crate::holidays::Calendars;
use bevel_widgets::kit::paint::cap_centred_top;

/// The names' column.
const NAMES: f32 = 170.0;
/// A person's line.
const LINE: f32 = 32.0;
/// The line of the milestones' due dates, and the one of the freezes.
const DATES: f32 = 30.0;

/// The days drawn, a column each: the period's, the weekends left out when
/// they are hidden.
pub(super) struct Columns {
    pub(super) days: Vec<NaiveDate>,
    /// A column's width.
    width: f32,
    /// The period's first and last days, drawn or not.
    today: NaiveDate,
    end: NaiveDate,
}

impl Columns {
    /// The columns of `days` in `width` points. A period of weekend days only
    /// keeps them: an empty calendar would say nothing.
    pub(super) fn new(days: &[NaiveDate], hide_weekends: bool, width: f32) -> Self {
        let mut shown: Vec<NaiveDate> = days
            .iter()
            .copied()
            .filter(|d| !hide_weekends || weekday(*d))
            .collect();
        if shown.is_empty() {
            shown = days.to_vec();
        }
        Columns {
            width: width / shown.len().max(1) as f32,
            days: shown,
            today: days.first().copied().unwrap_or_default(),
            end: days.last().copied().unwrap_or_default(),
        }
    }

    /// The columns from `first` to `last`, the end excluded; `None` when none
    /// of these days is drawn.
    pub(super) fn span(&self, first: NaiveDate, last: NaiveDate) -> Option<(usize, usize)> {
        let start = self.days.partition_point(|d| *d < first);
        let end = self.days.partition_point(|d| *d <= last);
        (start < end).then_some((start, end))
    }

    /// Like [`Self::span`], for a date that must stay in sight: on hidden days
    /// only, the column before them (the last working day), else the first.
    pub(super) fn span_or_before(&self, first: NaiveDate, last: NaiveDate) -> (usize, usize) {
        self.span(first, last).unwrap_or_else(|| {
            let end = self.days.partition_point(|d| *d < first).max(1);
            (end - 1, end)
        })
    }

    /// The left edge of column `i` in a line.
    fn x(&self, line: Rect, i: usize) -> f32 {
        line.left() + NAMES + i as f32 * self.width
    }
}

/// The calendar in a card.
pub(super) fn timeline(ui: &mut Ui, theme: &Theme, model: &Model, hide_weekends: bool) {
    let p = &theme.palette;
    card_frame(ui, theme)
        .inner_margin(egui::Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(semibold(
                    tn(
                        model.days.len() as u64,
                        "Away · next {n} day",
                        "Away · next {n} days",
                    ),
                    theme.text_size,
                ));
                ui.label(
                    muted(
                        theme,
                        tl("the people of this project: those active in its MRs over the last 90 days"),
                    )
                    .size(theme.text_size - 1.5),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let holidays = model.days.iter().any(|d| {
                        weekday(*d)
                            && model
                                .lines
                                .iter()
                                .any(|l| model.calendars.holiday(Some(&l.login), *d).is_some())
                    });
                    if holidays {
                        legend(ui, theme, tl("Public holiday"), theme.tones.amber.fg.gamma_multiply(0.55));
                        ui.add_space(8.0);
                    }
                    let calendar = model
                        .lines
                        .iter()
                        .any(|l| l.away.iter().any(|a| a.source == Source::Calendar));
                    if calendar {
                        legend(ui, theme, tl("Team calendar"), tone_of(theme, Source::Calendar).fg.gamma_multiply(0.55));
                        ui.add_space(8.0);
                    }
                    legend(ui, theme, tl("GitLab status"), tone_of(theme, Source::Gitlab).fg.gamma_multiply(0.55));
                    ui.add_space(8.0);
                    legend(ui, theme, tl("Added here"), tone_of(theme, Source::Here).fg.gamma_multiply(0.55));
                });
            });
            ui.add_space(10.0);
            if model.lines.is_empty() {
                ui.label(muted(
                    theme,
                    tl("Nobody yet: the people appear once the project's MRs are read."),
                ));
                return;
            }
            let width = ui.available_width();
            let columns = Columns::new(&model.days, hide_weekends, width - NAMES);
            let (day_width, today) = (columns.width, columns.today);
            // The days.
            let (head, _) = ui.allocate_exact_size(Vec2::new(width, 18.0), Sense::hover());
            let short = day_width < 52.0;
            for (i, day) in columns.days.iter().enumerate() {
                let left = columns.x(head, i);
                let holiday = model.calendars.holiday(None, *day);
                let color = if *day == today {
                    p.accent
                } else if holiday.is_some() && weekday(*day) {
                    theme.tones.amber.fg
                } else if !weekday(*day) {
                    p.text_muted.gamma_multiply(0.7)
                } else {
                    p.text_muted
                };
                if let (Some(name), Some(place)) = (holiday, model.calendars.team()) {
                    let cell = Rect::from_min_size(
                        egui::pos2(left, head.top()),
                        Vec2::new(day_width, head.height()),
                    );
                    let name = drawable_name(ui.ctx(), name);
                    ui.interact(cell, ui.scope_id().with(("holiday", *day)), Sense::hover())
                        .rich(
                            Tip::new()
                                .title(day_text(*day))
                                .text(name.as_str())
                                .text(tf(
                                    "Public holiday · {place}",
                                    &[("place", &place.name())],
                                )),
                        );
                }
                ui.painter()
                    .hairline_v(left + 0.5, head.y_range(), p.border_soft);
                let label = if short {
                    day.format("%d").to_string()
                } else if day.year() != today.year() {
                    // `day_text` adds the year: too wide for a column.
                    day.format("%d/%m").to_string()
                } else {
                    day_text(*day)
                };
                let galley = super::super::board::one_line(
                    ui,
                    &label,
                    egui::FontId::proportional(theme.text_size - 3.0),
                    color,
                    day_width - 6.0,
                );
                ui.painter()
                    .galley(egui::pos2(left + 4.0, head.top() + 1.0), galley, color);
            }
            // The lines touch: each is a cell between two rules, its text
            // and bars centred in it.
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space(4.0);
            for line in &model.lines {
                person(ui, theme, line, &model.calendars, &columns);
            }
            dates(ui, theme, model, &columns, false);
            dates(ui, theme, model, &columns, true);
        });
}

/// The tone of an absence, by where it comes from.
fn tone_of(theme: &Theme, source: Source) -> bevel_theme::Tone {
    match source {
        Source::Here => theme.tones.blue,
        Source::Gitlab | Source::Busy => theme.tones.teal,
        Source::Calendar => theme.tones.purple,
    }
}

/// A legend's swatch and words.
fn legend(ui: &mut Ui, theme: &Theme, text: &str, color: Color32) {
    ui.label(muted(theme, text).size(theme.text_size - 2.0));
    let (rect, _) = ui.allocate_exact_size(Vec2::new(12.0, 10.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(3), color);
}

/// The weekends of the period, shaded under a line; hidden, a rule where each
/// was, for the weeks to stay apart.
fn weekends(ui: &Ui, theme: &Theme, rect: Rect, columns: &Columns) {
    for (i, day) in columns.days.iter().enumerate() {
        let left = columns.x(rect, i);
        let after_gap = i > 0 && *day - columns.days[i - 1] > Duration::days(1);
        if after_gap {
            ui.painter()
                .hairline_v(left + 0.5, rect.y_range(), theme.palette.border);
        }
        if !weekday(*day) {
            ui.painter().rect_filled(
                Rect::from_min_max(
                    egui::pos2(left, rect.top()),
                    egui::pos2(left + columns.width, rect.bottom()),
                ),
                0.0,
                theme.palette.panel.gamma_multiply(0.5),
            );
        }
    }
}

/// A person's line: their name, their public holidays, then their absences
/// as bars.
fn person(ui: &mut Ui, theme: &Theme, line: &Line, calendars: &Calendars, columns: &Columns) {
    let p = &theme.palette;
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, LINE), Sense::hover());
    weekends(ui, theme, rect, columns);
    ui.painter()
        .hairline_h(rect.x_range(), rect.top() + 0.5, p.border_soft);
    // Their initials in a disc, then their name.
    let disc = Rect::from_center_size(
        egui::pos2(rect.left() + 11.0, rect.center().y),
        Vec2::splat(22.0),
    );
    // A child, so that the disc leaves the lines' cursor where it is.
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(disc));
    super::super::widgets::avatar(&mut child, theme, &line.name, 22.0);
    // Someone working from elsewhere: their country's code after the name.
    let code = line.elsewhere.as_ref().map(|place| {
        super::super::board::one_line(
            ui,
            &place.short(),
            egui::FontId::proportional(theme.text_size - 3.0),
            p.text_muted,
            60.0,
        )
    });
    let code_width = code.as_ref().map_or(0.0, |c| c.size().x + 6.0);
    let galley = super::super::board::one_line(
        ui,
        &line.name,
        egui::FontId::proportional(theme.text_size - 1.0),
        p.text,
        NAMES - 36.0 - code_width,
    );
    let name_end = rect.left() + 28.0 + galley.size().x;
    ui.painter().galley(
        egui::pos2(
            rect.left() + 28.0,
            cap_centred_top(ui.painter(), &galley, rect.center().y),
        ),
        galley,
        p.text,
    );
    if let (Some(code), Some(place)) = (code, &line.elsewhere) {
        let chip = Rect::from_min_size(
            egui::pos2(name_end + 5.0, rect.center().y - 8.0),
            Vec2::new(code.size().x + 6.0, 16.0),
        );
        ui.painter()
            .rect_filled(chip, CornerRadius::same(4), theme.tones.gray.bg);
        ui.painter().galley(
            egui::pos2(
                chip.left() + 3.0,
                cap_centred_top(ui.painter(), &code, chip.center().y),
            ),
            code,
            p.text_muted,
        );
        ui.interact(
            chip,
            ui.scope_id().with(("place", &line.login)),
            Sense::hover(),
        )
        .rich(Tip::new().title(&line.name).text(tf(
            "Works from {place}: its public holidays are theirs",
            &[("place", &place.name())],
        )));
    }
    // Their public holidays on weekdays.
    for (i, day) in columns.days.iter().copied().enumerate() {
        let Some(name) = calendars.holiday(Some(&line.login), day) else {
            continue;
        };
        if !weekday(day) {
            continue;
        }
        let left = columns.x(rect, i);
        let cell = Rect::from_min_max(
            egui::pos2(left + 1.0, rect.top() + 3.0),
            egui::pos2(left + columns.width - 1.0, rect.bottom() - 3.0),
        );
        ui.painter()
            .rect_filled(cell, CornerRadius::same(4), theme.tones.amber.bg);
        let place = calendars
            .place_of(&line.login)
            .map(|p| p.name())
            .unwrap_or_default();
        ui.interact(
            cell,
            ui.scope_id().with(("off", &line.login, day)),
            Sense::hover(),
        )
        .rich(
            Tip::new()
                .title(&line.name)
                .text(day_text(day))
                .text(drawable_name(ui.ctx(), name).as_str())
                .text(tf("Public holiday · {place}", &[("place", &place)])),
        );
    }
    for away in &line.away {
        // Away on a hidden weekend only: nothing to show.
        let Some((start, end)) = columns.span(away.first, away.last) else {
            continue;
        };
        let (left, right) = (columns.x(rect, start), columns.x(rect, end));
        let bar = Rect::from_min_max(
            egui::pos2(left + 1.0, rect.top() + 5.0),
            egui::pos2(right - 1.0, rect.bottom() - 5.0),
        );
        let tone = tone_of(theme, away.source);
        ui.painter()
            .rect_filled(bar, CornerRadius::same(5), tone.bg);
        let back = (away.last + Duration::days(1))
            .iter_days()
            .find(|d| calendars.working(Some(&line.login), *d))
            .unwrap_or(away.last);
        let text = if away.last > columns.end {
            tf("Away · until {day}", &[("day", &day_text(away.last))])
        } else {
            tf("Away · back {day}", &[("day", &day_text(back))])
        };
        let shown = if bar.width() > 130.0 {
            text.clone()
        } else {
            tl("Away").to_string()
        };
        let galley = super::super::board::one_line(
            ui,
            &shown,
            egui::FontId::proportional(theme.text_size - 2.5),
            tone.fg,
            (bar.width() - 10.0).max(0.0),
        );
        ui.painter().galley(
            egui::pos2(
                bar.left() + 6.0,
                cap_centred_top(ui.painter(), &galley, bar.center().y),
            ),
            galley,
            tone.fg,
        );
        ui.interact(
            bar,
            ui.scope_id().with(("away", &away.login, away.first)),
            Sense::hover(),
        )
        .rich(
            Tip::new()
                .title(&line.name)
                .text(days_text(away.first, away.last))
                .text(text.as_str())
                .text(match away.source {
                    Source::Here => tl("Added here"),
                    Source::Gitlab | Source::Busy => tl("From their GitLab status"),
                    Source::Calendar => tl("From the team calendar"),
                }),
        );
    }
}

/// The milestones' due dates, or the deploy freezes, on one line.
fn dates(ui: &mut Ui, theme: &Theme, model: &Model, columns: &Columns, freeze: bool) {
    let marks: Vec<&Mark> = model.marks.iter().filter(|m| m.freeze == freeze).collect();
    let p = &theme.palette;
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, DATES), Sense::hover());
    ui.painter()
        .hairline_h(rect.x_range(), rect.top() + 0.5, p.border_soft);
    let galley = super::super::board::one_line(
        ui,
        if freeze {
            tl("Deploy freezes")
        } else {
            tl("Milestones due")
        },
        egui::FontId::proportional(theme.text_size - 1.5),
        p.text_muted,
        NAMES - 8.0,
    );
    ui.painter().galley(
        egui::pos2(
            rect.left(),
            cap_centred_top(ui.painter(), &galley, rect.center().y),
        ),
        galley,
        p.text_muted,
    );
    if marks.is_empty() {
        let galley = super::super::board::one_line(
            ui,
            tl("none in the period"),
            egui::FontId::proportional(theme.text_size - 2.0),
            p.text_muted,
            width - NAMES,
        );
        ui.painter().galley(
            egui::pos2(
                rect.left() + NAMES + 4.0,
                cap_centred_top(ui.painter(), &galley, rect.center().y),
            ),
            galley,
            p.text_muted,
        );
    }
    for mark in marks {
        let (start, end) = columns.span_or_before(mark.first, mark.last);
        let (left, right) = (columns.x(rect, start), columns.x(rect, end));
        let bar = Rect::from_min_max(
            egui::pos2(left + 1.0, rect.top() + 4.0),
            egui::pos2(right - 1.0, rect.bottom() - 4.0),
        );
        let tone = if mark.freeze {
            theme.tones.purple
        } else {
            theme.tones.amber
        };
        ui.painter()
            .rect_filled(bar, CornerRadius::same(5), tone.bg);
        let text = mark.text.clone();
        let galley = super::super::board::one_line(
            ui,
            &text,
            egui::FontId::proportional(theme.text_size - 2.5),
            tone.fg,
            (bar.width() - 8.0).max(0.0),
        );
        ui.painter().galley(
            egui::pos2(
                bar.left() + 5.0,
                cap_centred_top(ui.painter(), &galley, bar.center().y),
            ),
            galley,
            tone.fg,
        );
        ui.interact(
            bar,
            ui.scope_id().with(("mark", mark.first, mark.freeze)),
            Sense::hover(),
        )
        .rich(
            Tip::new()
                .title(mark.text.as_str())
                .text(days_text(mark.first, mark.last)),
        );
    }
}
