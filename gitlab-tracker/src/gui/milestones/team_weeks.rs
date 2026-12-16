//! The team there, week by week, until the milestone is done: what the
//! forecast weighs its weeks with, and why.

use super::super::availability::Week;
use super::*;

/// Under this width, what takes days out goes under its week's bar.
const ONE_LINE: f32 = 620.0;

/// The weeks until the milestone's 85 % date, or its due date when later;
/// none without either.
pub(super) fn until<'a>(
    weeks: &'a [Week],
    m: &Milestone,
    pace: &Pace,
    now: DateTime<Utc>,
) -> &'a [Week] {
    let Some(end) = projection(m, pace, now).max(m.due) else {
        return &[];
    };
    let n = weeks.iter().take_while(|w| w.first <= end).count();
    &weeks[..n]
}

/// What takes days out of `week`: who is away and how long, the public
/// holidays and for how many.
fn reasons(week: &Week) -> String {
    let away = week.away.iter().map(|(name, n)| {
        let days = tf("{n} d", &[("n", &n.to_string())]);
        format!("{} {days}", board::first_name(name))
    });
    let holidays = week.holidays.iter().map(|(name, n)| {
        tf(
            "{holiday} off for {n}",
            &[("holiday", name), ("n", &n.to_string())],
        )
    });
    let all: Vec<String> = away.chain(holidays).collect();
    if all.is_empty() {
        tl("nobody known to be away").to_string()
    } else {
        all.join(" · ")
    }
}

/// The card; nothing when there is no week to show. Whether it was drawn.
pub(super) fn card(
    ui: &mut Ui,
    theme: &Theme,
    m: &Milestone,
    pace: &Pace,
    now: DateTime<Utc>,
) -> bool {
    let Some(strength) = &pace.strength else {
        return false;
    };
    let weeks = until(&strength.weeks, m, pace, now);
    let Some(full) = weeks.first().map(|w| w.total).filter(|n| *n > 0) else {
        return false;
    };
    let note = tf(
        "absences and public holidays taken out · {n} person-days in a full week",
        &[("n", &full.to_string())],
    );
    board::card(ui, theme, tl("Team available"), &note, 0.0, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for week in weeks {
            row(ui, theme, week);
        }
    });
    true
}

fn row(ui: &mut Ui, theme: &Theme, week: &Week) {
    let width = ui.available_width();
    let one_line = width >= ONE_LINE;
    let height = if one_line { 28.0 } else { 46.0 };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let day = |d: NaiveDate| d.format("%d/%m").to_string();
    let days = format!("{} → {}", day(week.first), day(week.last));
    let there = format!("{} / {}", week.there, week.total);
    let reasons = reasons(week);
    let font = FontId::proportional(theme.text_size - 1.0);
    let y = rect.top() + 14.0;
    board::paint_text(
        ui,
        egui::pos2(rect.left(), y),
        Align2::LEFT_CENTER,
        &days,
        font.clone(),
        theme.palette.text_secondary,
        110.0,
    );
    let left = rect.left() + 120.0;
    let bar_end = if one_line {
        left + (width - 120.0) * 0.42
    } else {
        rect.right() - 80.0
    };
    let bar = Rect::from_min_max(egui::pos2(left, y - 5.0), egui::pos2(bar_end, y + 5.0));
    let tone = if week.there == week.total {
        theme.tones.green.fg
    } else {
        theme.tones.amber.fg
    };
    let parts = [
        (week.there as f32, tone),
        ((week.total - week.there) as f32, theme.palette.border),
    ];
    // In a ui of its own: the row's room is already taken.
    let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(bar));
    board::stacked_bar(&mut inside, theme, &parts, bar.height(), 0.0);
    board::paint_text(
        ui,
        egui::pos2(bar_end + 14.0, y),
        Align2::LEFT_CENTER,
        &there,
        fonts::semibold(theme.text_size - 1.0),
        theme.palette.text,
        66.0,
    );
    let at = if one_line {
        egui::pos2(bar_end + 90.0, y)
    } else {
        egui::pos2(left, y + 18.0)
    };
    board::paint_text(
        ui,
        at,
        Align2::LEFT_CENTER,
        &reasons,
        font,
        theme.palette.text_muted,
        rect.right() - at.x,
    );
    let total = tf(
        "{there} of {total} person-days",
        &[
            ("there", &week.there.to_string()),
            ("total", &week.total.to_string()),
        ],
    );
    let name = format!("{days}: {total}, {reasons}");
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &name));
    response.rich(week_tip(theme, week, &days, tone));
}

/// A week's team, as the Stats capacity says it: who is there, the public
/// holidays and who is away.
fn week_tip(theme: &Theme, week: &Week, days: &str, tone: Color32) -> Tip {
    let share = week.there as f64 / week.total.max(1) as f64;
    let mut tip = Tip::new()
        .title(days)
        .bar([
            (week.there as f64, tone),
            ((week.total - week.there) as f64, theme.palette.border),
        ])
        .stat(
            Stat::new(tl("Team there"), format!("{:.0}%", share * 100.0))
                .square(tone)
                .note(tf(
                    "{there} of {total} person-days",
                    &[
                        ("there", &week.there.to_string()),
                        ("total", &week.total.to_string()),
                    ],
                ))
                .strong(),
        );
    if !week.holidays.is_empty() {
        tip = tip.note(tl("Public holidays"));
        for (holiday, people) in &week.holidays {
            tip = tip.stat(
                Stat::new(holiday, tn(*people as u64, "{n} person", "{n} people"))
                    .dot(theme.tones.amber.fg),
            );
        }
    }
    if !week.away.is_empty() {
        tip = tip.note(crate::i18n::tc("people", "Away"));
        for (person, n) in &week.away {
            tip = tip.stat(
                Stat::new(person, tn(*n as u64, "{n} day", "{n} days")).dot(theme.tones.purple.fg),
            );
        }
    }
    if week.holidays.is_empty() && week.away.is_empty() {
        tip = tip.note(tl("nobody known to be away"));
    }
    tip
}
