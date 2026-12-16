//! The Forecasts tab's look ahead: a Monte Carlo forecast of the open MRs,
//! the capacity of the coming weeks, whether the queue model holds, and how
//! right past forecasts were.

use super::*;
use crate::gui::milestones::{merged_within, simulate_left, Pace};
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use egui::{pos2, Align2, FontId, Rect, Stroke};
use gitlab_tracker_stats::{BacktestKind, StatReport};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// The runs of the forecast.
const RUNS: usize = 10_000;

/// What the look ahead reads beyond the report: the pace of the last weeks
/// (with the absences), the MRs open now, now.
pub(super) struct Ahead {
    pub pace: Pace,
    pub open: usize,
    pub now: DateTime<Utc>,
}

/// A memo of a simulation, keyed by what it reads: the same runs every
/// frame, worked out once.
fn memo<T: Clone + Send + Sync + 'static>(
    ui: &Ui,
    key: u64,
    work: impl FnOnce() -> Option<T>,
) -> Option<Arc<T>> {
    let id = ui.ctx().viewport_id().0.with(("stats_forecast", key));
    if let Some(hit) = ui.data(|d| d.get_temp::<Option<Arc<T>>>(id)) {
        return hit;
    }
    let value = work().map(Arc::new);
    ui.data_mut(|d| d.insert_temp(id, value.clone()));
    value
}

/// A hash of the pace (its weeks and the coming shares), with `extra`.
fn key(pace: &Pace, extra: &[i64]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for w in pace.drawn() {
        w.to_bits().hash(&mut h);
    }
    for week in 0..16 {
        pace.coming(week).to_bits().hash(&mut h);
    }
    extra.hash(&mut h);
    h.finish()
}

fn day(date: NaiveDate) -> String {
    date.format("%d/%m").to_string()
}

/// The Monte Carlo card: when the open MRs will be merged, and how many by
/// a date.
pub(super) fn monte_carlo(ui: &mut Ui, theme: &Theme, ahead: &Ahead) {
    card(ui, theme, tl("Monte Carlo forecast"), |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        caption(
            ui,
            theme,
            &tf(
                "10,000 futures drawn from the last {n} weeks of merges, with the capacity below. A range with its odds, rather than one number.",
                &[("n", &ahead.pace.drawn().len().to_string())],
            ),
        );
        let today = ahead.now.date_naive();
        let left = ahead.open;
        let days = memo(
            ui,
            key(&ahead.pace, &[left as i64, today.num_days_from_ce().into()]),
            || simulate_left(left as f64, &ahead.pace, 0x51A7_5EED, RUNS),
        );
        let Some(days) = days else {
            ui.label(muted(theme, tl("Not enough weeks of merges to forecast.")));
            return;
        };
        let wide = ui.available_width() >= 680.0;
        let completion = |ui: &mut Ui| completion(ui, theme, &days, left, today);
        let by_date = |ui: &mut Ui| by_date(ui, theme, ahead, today);
        if wide {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 24.0;
                let width = ui.available_width() - 24.0;
                ui.allocate_ui_with_layout(
                    Vec2::new(width * 0.72, 0.0),
                    Layout::top_down(Align::Min),
                    completion,
                );
                ui.allocate_ui_with_layout(
                    Vec2::new(width * 0.28, 0.0),
                    Layout::top_down(Align::Min),
                    by_date,
                );
            });
        } else {
            completion(ui);
            by_date(ui);
        }
    });
}

/// When the open MRs will be merged: the runs week by week, the 50, 85 and
/// 95 % dates marked.
fn completion(ui: &mut Ui, theme: &Theme, days: &[i64], left: usize, today: NaiveDate) {
    ui.set_width(ui.available_width());
    ui.spacing_mut().item_spacing.y = 6.0;
    ui.label(semibold(
        tn(
            left as u64,
            "When will the {n} open MR be merged?",
            "When will the {n} open MRs be merged?",
        ),
        theme.text_size,
    ));
    let at = |p: f64| days[((days.len() - 1) as f64 * p).round() as usize];
    let (p50, p85, p95) = (at(0.5), at(0.85), at(0.95));
    let weeks = (((p95 + 6) / 7 + 1) as usize).clamp(4, 12);
    let mut counts = vec![0_usize; weeks];
    for d in days {
        let w = (((d - 1).max(0)) / 7) as usize;
        if w < weeks {
            counts[w] += 1;
        }
    }
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 170.0), Sense::hover());
    let plot = Rect::from_min_max(
        pos2(rect.left(), rect.top() + 20.0),
        pos2(rect.right(), rect.bottom() - 30.0),
    );
    let slot = plot.width() / weeks as f32;
    let most = counts.iter().copied().max().unwrap_or(1).max(1) as f32;
    let hovered = column(&response, plot, weeks);
    let painter = ui.painter();
    let small = FontId::proportional(theme.text_size - 2.0);
    if let Some(w) = hovered {
        let x = plot.left() + slot * w as f32;
        painter.rect_filled(
            Rect::from_min_max(pos2(x, plot.top()), pos2(x + slot, plot.bottom())),
            CornerRadius::same(3),
            theme.palette.raised,
        );
    }
    for (w, n) in counts.iter().enumerate() {
        let height = *n as f32 / most * plot.height();
        let x = plot.left() + slot * w as f32;
        let bar = Rect::from_min_max(
            pos2(x + slot * 0.08, plot.bottom() - height),
            pos2(x + slot * 0.92, plot.bottom()),
        );
        if height > 0.5 {
            painter.rect_filled(bar, CornerRadius::same(2), theme.palette.accent);
        }
        painter.text(
            pos2(x + slot / 2.0, rect.bottom() - 10.0),
            Align2::CENTER_CENTER,
            day(today + Duration::days(7 * (w as i64 + 1))),
            small.clone(),
            theme.palette.text_muted,
        );
    }
    let marks = [
        (p50, "50%", theme.tones.green.fg),
        (p85, "85%", theme.tones.amber.fg),
        (p95, "95%", theme.tones.red.fg),
    ];
    for (d, name, color) in marks {
        let x = (plot.left() + slot * d as f32 / 7.0).min(plot.right() - 1.0);
        painter.line_segment(
            [pos2(x, rect.top() + 4.0), pos2(x, plot.bottom())],
            Stroke::new(2.0, color),
        );
        painter.text(
            pos2(x + 6.0, rect.top() + 4.0),
            Align2::LEFT_TOP,
            name,
            small.clone(),
            color,
        );
    }
    if let Some(w) = hovered {
        // The week's runs, the share done by its end, and the odds' dates in it.
        let (first, last) = (7 * w as i64 + 1, 7 * w as i64 + 7);
        let runs = days.len().max(1) as f64;
        let share = |n: usize| format!("{:.0}%", n as f64 / runs * 100.0);
        let done = days.iter().filter(|d| **d <= last).count();
        let mut tip = Tip::new()
            .title(format!(
                "{} – {}",
                day(today + Duration::days(first)),
                day(today + Duration::days(last))
            ))
            .stat(
                Stat::new(tl("All merged that week"), share(counts[w]))
                    .square(theme.palette.accent)
                    .note(tn(counts[w] as u64, "{n} future", "{n} futures")),
            )
            .stat(Stat::new(tl("All merged by its end"), share(done)).strong());
        let inside: Vec<_> = marks
            .iter()
            .filter(|(d, _, _)| (first..=last).contains(d))
            .collect();
        if !inside.is_empty() {
            tip = tip.note(tl("Dates in this week"));
            for (d, name, color) in inside {
                tip = tip.stat(
                    Stat::new(
                        tf("{share} sure", &[("share", name)]),
                        day(today + Duration::days(*d)),
                    )
                    .dash(*color),
                );
            }
        }
        response.rich_at_pointer(tip);
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 18.0;
        for (d, name, color) in marks {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (dot, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                ui.painter().circle_filled(dot.center(), 4.0, color);
                ui.label(tf("{share} by", &[("share", name)]));
                ui.label(semibold(day(today + Duration::days(d)), theme.text_size));
            });
        }
    });
}

/// The day the "how many by" question asks of first: the month's last day,
/// or the next month's when that is under a week away.
fn default_date(today: NaiveDate) -> NaiveDate {
    let end_of = |d: NaiveDate| {
        let (y, m) = if d.month() == 12 {
            (d.year() + 1, 1)
        } else {
            (d.year(), d.month() + 1)
        };
        NaiveDate::from_ymd_opt(y, m, 1).map_or(d, |first| first - Duration::days(1))
    };
    let end = end_of(today);
    if (end - today).num_days() >= 7 {
        end
    } else {
        end_of(end + Duration::days(1))
    }
}

/// How many MRs will be merged by a date, at 95, 85 and 50 % odds.
fn by_date(ui: &mut Ui, theme: &Theme, ahead: &Ahead, today: NaiveDate) {
    ui.set_width(ui.available_width());
    ui.spacing_mut().item_spacing.y = 8.0;
    let id = ui.scope_id().with("stats_by_date");
    let mut text: String = ui
        .data(|d| d.get_temp(id))
        .unwrap_or_else(|| default_date(today).format("%Y-%m-%d").to_string());
    let date = NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d").ok();
    ui.label(semibold(
        tf(
            "How many merged by {date}?",
            &[("date", &date.map_or_else(|| "…".to_string(), day))],
        ),
        theme.text_size,
    ));
    bevel_widgets::kit::FormField::new(tl("Date")).show(ui, |ui| {
        bevel_widgets::kit::Field::new(&mut text)
            .hint("YYYY-MM-DD")
            .error(date.is_none_or(|d| d < today))
            .mono()
            .id_salt("stats_by_date")
            .show(ui)
    });
    ui.data_mut(|d| d.insert_temp(id, text));
    let Some(date) = date.filter(|d| *d >= today) else {
        ui.label(muted(theme, tl("A date from today on, as 2026-12-31.")));
        return;
    };
    let within = (date - today).num_days();
    let Some(counts) = memo(ui, key(&ahead.pace, &[within, 1]), || {
        merged_within(within, &ahead.pace, 0xB1_DA7E, RUNS)
    }) else {
        return;
    };
    let at = |p: f64| counts[((counts.len() - 1) as f64 * p).round() as usize].floor() as u64;
    for (sure, p) in [("95%", 0.05), ("85%", 0.15), ("50%", 0.5)] {
        bevel_widgets::kit::Well::new()
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(tf("{share} sure", &[("share", sure)]));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(semibold(
                            tf("at least {n}", &[("n", &at(p).to_string())]),
                            theme.text_size,
                        ));
                    });
                });
            });
    }
}

/// The coming weeks' capacity: the usual week, lowered by the public
/// holidays and the absences known.
pub(super) fn capacity(ui: &mut Ui, theme: &Theme, ahead: &Ahead) {
    ui.spacing_mut().item_spacing.y = 8.0;
    caption(
        ui,
        theme,
        tl("The usual throughput, lowered by the public holidays and the absences known on Availability. Feeds the forecast above."),
    );
    let Some(usual) = ahead.pace.usual() else {
        ui.label(muted(theme, tl("Not enough weeks of merges to forecast.")));
        return;
    };
    // The next four calendar weeks, with what takes days out of each.
    let weeks: Vec<(String, f64, String, Days)> = match &ahead.pace.strength {
        Some(strength) => strength
            .weeks
            .iter()
            .take(4)
            .map(|w| {
                let share = if w.total > 0 {
                    w.there as f64 / w.total as f64
                } else {
                    1.0
                };
                let mut why = Vec::new();
                if let Some((holiday, _)) = w.holidays.first() {
                    why.push(holiday.clone());
                }
                if !w.away.is_empty() {
                    why.push(tf("{n} away", &[("n", &w.away.len().to_string())]));
                }
                let name = tf("W{n}", &[("n", &w.first.iso_week().week().to_string())]);
                let days = Days {
                    first: w.first,
                    last: w.last,
                    team: Some((w.there, w.total)),
                    holidays: w.holidays.clone(),
                    away: w.away.clone(),
                };
                (name, share, why.join(" · "), days)
            })
            .collect(),
        None => (0..4)
            .map(|k| {
                let today = ahead.now.date_naive();
                let day = today + Duration::weeks(k);
                let name = tf("W{n}", &[("n", &day.iso_week().week().to_string())]);
                let monday = day - Duration::days(i64::from(day.weekday().num_days_from_monday()));
                let days = Days {
                    first: monday,
                    last: monday + Duration::days(6),
                    team: None,
                    holidays: Vec::new(),
                    away: Vec::new(),
                };
                (name, 1.0, String::new(), days)
            })
            .collect(),
    };
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 150.0), Sense::hover());
    let plot = Rect::from_min_max(
        pos2(rect.left(), rect.top() + 26.0),
        pos2(rect.right(), rect.bottom() - 34.0),
    );
    let slot = plot.width() / weeks.len().max(1) as f32;
    let width = (slot * 0.64).min(90.0);
    let hovered = column(&response, plot, weeks.len());
    let painter = ui.painter();
    let usual_fill = theme.palette.text_muted.gamma_multiply(0.45);
    if let Some(k) = hovered {
        let x = plot.left() + slot * k as f32;
        painter.rect_filled(
            Rect::from_min_max(pos2(x, rect.top()), pos2(x + slot, plot.bottom())),
            CornerRadius::same(3),
            theme.palette.raised,
        );
    }
    for (k, (name, share, why, _)) in weeks.iter().enumerate() {
        let center = plot.left() + slot * (k as f32 + 0.5);
        let bar = |height: f32| {
            Rect::from_min_max(
                pos2(center - width / 2.0, plot.bottom() - height),
                pos2(center + width / 2.0, plot.bottom()),
            )
        };
        painter.rect_filled(bar(plot.height()), CornerRadius::same(3), usual_fill);
        let expected = usual * share;
        let top = bar(plot.height() * *share as f32);
        painter.rect_filled(top, CornerRadius::same(3), theme.palette.accent);
        painter.text(
            pos2(center, top.top() - 4.0),
            Align2::CENTER_BOTTOM,
            format!("{expected:.1}"),
            FontId::proportional(theme.text_size - 1.0),
            theme.palette.text,
        );
        // The week, and under it what takes days out of it.
        painter.text(
            pos2(center, rect.bottom() - 22.0),
            Align2::CENTER_CENTER,
            name,
            FontId::proportional(theme.text_size - 2.0),
            theme.palette.text_muted,
        );
        if !why.is_empty() {
            let mut job = egui::text::LayoutJob::simple_singleline(
                why.clone(),
                FontId::proportional(theme.text_size - 2.0),
                theme.palette.text_muted,
            );
            job.wrap.max_width = slot - 6.0;
            job.wrap.max_rows = 1;
            job.wrap.break_anywhere = true;
            job.wrap.overflow_character = Some('…');
            job.halign = egui::Align::Center;
            let galley = painter.layout_job(job);
            painter.galley(
                pos2(center, rect.bottom() - 14.0),
                galley,
                theme.palette.text_muted,
            );
        }
    }
    if let Some((name, share, _, days)) = hovered.and_then(|k| weeks.get(k)) {
        response.rich_at_pointer(capacity_tip(theme, usual, usual_fill, name, *share, days));
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (color, name) in [
            (theme.palette.accent, tl("expected")),
            (usual_fill, tl("usual week")),
        ] {
            let (square, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
            ui.painter()
                .rect_filled(square, CornerRadius::same(2), color);
            ui.label(
                RichText::new(name)
                    .size(theme.text_size - 1.0)
                    .color(theme.palette.text_muted),
            );
            ui.add_space(8.0);
        }
    });
    if ahead.pace.strength.is_none() {
        caption(
            ui,
            theme,
            tl("Absences are not counted: turn them on in Settings › Availability."),
        );
    }
}

/// A coming week's days, for its tooltip.
struct Days {
    first: NaiveDate,
    last: NaiveDate,
    /// The person-days there, and the team's.
    team: Option<(usize, usize)>,
    /// Each public holiday, and for how many people.
    holidays: Vec<(String, usize)>,
    /// Who is away, and how many of the week's days.
    away: Vec<(String, usize)>,
}

/// The column of `plot` (`n` wide) under the pointer.
fn column(response: &egui::Response, plot: Rect, n: usize) -> Option<usize> {
    let pointer = response.hover_pos()?;
    (n > 0 && plot.x_range().contains(pointer.x))
        .then(|| (((pointer.x - plot.left()) / plot.width() * n as f32) as usize).min(n - 1))
}

/// A coming week's capacity: the usual week, the share of the team there,
/// what is expected, then what takes days out of it.
fn capacity_tip(
    theme: &Theme,
    usual: f64,
    usual_fill: Color32,
    name: &str,
    share: f64,
    days: &Days,
) -> Tip {
    let mut tip = Tip::new()
        .title(name)
        .subtitle(format!("{} – {}", day(days.first), day(days.last)))
        .stat(Stat::new(tl("Usual week"), per_week(usual)).square(usual_fill));
    if let Some((there, total)) = days.team {
        tip = tip.stat(
            Stat::new(tl("Team there"), format!("{:.0}%", share * 100.0)).note(tf(
                "{there} of {total} person-days",
                &[("there", &there.to_string()), ("total", &total.to_string())],
            )),
        );
    }
    tip = tip.stat(
        Stat::new(tl("Expected"), per_week(usual * share))
            .square(theme.palette.accent)
            .strong(),
    );
    if !days.holidays.is_empty() {
        tip = tip.note(tl("Public holidays"));
        for (holiday, people) in &days.holidays {
            tip = tip.stat(
                Stat::new(holiday, tn(*people as u64, "{n} person", "{n} people"))
                    .dot(theme.tones.amber.fg),
            );
        }
    }
    if !days.away.is_empty() {
        tip = tip.note(tc("people", "Away"));
        for (person, n) in &days.away {
            tip = tip.stat(
                Stat::new(person, tn(*n as u64, "{n} day", "{n} days")).dot(theme.tones.purple.fg),
            );
        }
    }
    if days.team.is_none() {
        tip = tip.note(tl(
            "Absences are not counted: turn them on in Settings › Availability.",
        ));
    }
    tip
}

/// Little's law on the window: open MRs ÷ throughput against the time an MR
/// really spends open.
pub(super) struct Little {
    pub implied_days: f64,
    pub observed_days: f64,
    pub ratio: f64,
    pub holds: bool,
}

/// How far apart the two may be and the law still hold.
const LITTLE_TOLERANCE: f64 = 1.5;

pub(super) fn little(report: &StatReport, open: usize) -> Option<Little> {
    let a = &report.aggregated;
    let throughput = a.throughput_per_week.filter(|t| *t > 0.0)?;
    let observed_days = a.cycle_time_calendar_mean_hours? / 24.0;
    let implied_days = open as f64 / throughput * 7.0;
    if observed_days <= 0.0 || implied_days <= 0.0 {
        return None;
    }
    let ratio = implied_days.max(observed_days) / implied_days.min(observed_days);
    Some(Little {
        implied_days,
        observed_days,
        ratio,
        holds: ratio <= LITTLE_TOLERANCE,
    })
}

/// Its badge: HOLDS or DOESN'T HOLD.
pub(super) fn little_badge(ui: &mut Ui, theme: &Theme, l: &Little) {
    if l.holds {
        badge(ui, theme, tl("HOLDS"), theme.tones.green);
    } else {
        badge(ui, theme, tl("DOESN'T HOLD"), theme.tones.orange);
    }
}

/// The card on Little's law.
pub(super) fn queue_model(ui: &mut Ui, theme: &Theme, report: &StatReport, ahead: &Ahead) {
    ui.spacing_mut().item_spacing.y = 8.0;
    caption(
        ui,
        theme,
        tl("Little’s law: open MRs ÷ throughput should give the time an MR spends open. When it doesn’t, the flow isn’t steady and the queue figures below are only indicative."),
    );
    let Some(l) = little(report, ahead.open) else {
        ui.label(muted(theme, tl("Not enough data yet.")));
        return;
    };
    let throughput = report.aggregated.throughput_per_week.unwrap_or(0.0);
    columns(ui, 2, |ui, i| {
        bevel_widgets::kit::Well::new()
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 4.0;
                let (name, value) = if i == 0 {
                    (
                        tf(
                            "Implied ({open} ÷ {throughput})",
                            &[
                                ("open", &ahead.open.to_string()),
                                ("throughput", &per_week(throughput)),
                            ],
                        ),
                        l.implied_days,
                    )
                } else {
                    (tl("Observed (mean time open)").to_string(), l.observed_days)
                };
                ui.add(
                    egui::Label::new(
                        RichText::new(name)
                            .size(theme.text_size - 1.0)
                            .color(theme.palette.text_muted),
                    )
                    .truncate(),
                );
                ui.label(semibold(
                    days(value, if value < 10.0 { 1 } else { 0 }),
                    20.0,
                ));
            });
    });
    let net: i64 = report
        .series
        .as_ref()
        .map_or(0, |s| s.periods.iter().map(|p| p.net_flow()).sum());
    let ratio = format!("{:.1}", l.ratio);
    let text = if l.holds {
        tf(
            "Within ×{ratio}: the flow is steady enough for the queue figures.",
            &[("ratio", &ratio)],
        )
    } else if l.implied_days > l.observed_days {
        tf(
            "×{ratio} apart: arrivals outpace merges ({net} this window).",
            &[("ratio", &ratio), ("net", &super::lives::signed(net))],
        )
    } else {
        tf(
            "×{ratio} apart: the merges take MRs older than the queue suggests.",
            &[("ratio", &ratio)],
        )
    };
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        little_badge(ui, theme, &l);
        ui.label(text);
    });
}

/// How right the forecasts made a few weeks ago were.
pub(super) fn backtest(ui: &mut Ui, theme: &Theme, report: &StatReport) {
    card(ui, theme, tl("How right were past forecasts?"), |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        let Some(b) = &report.backtest else {
            caption(
                ui,
                theme,
                tl("What this tab forecast a few weeks ago, against what happened."),
            );
            ui.label(muted(theme, tl("Not enough weeks of merges to forecast.")));
            return;
        };
        let date = |at: &str| {
            at.parse::<DateTime<Utc>>()
                .map(|t| day(t.date_naive()))
                .unwrap_or_default()
        };
        caption(
            ui,
            theme,
            &tf(
                "What this tab forecast on {made} for the {n} weeks to {until}, against what happened.",
                &[
                    ("made", &date(&b.made_at)),
                    ("n", &gitlab_tracker_stats::backtest::AHEAD_WEEKS.to_string()),
                    ("until", &date(&b.until)),
                ],
            ),
        );
        let text = theme.palette.text;
        let (rows, tips): (Vec<Vec<Cell>>, Vec<Tip>) = b
            .figures
            .iter()
            .map(|f| {
                // The range in the figure's unit, said once: "2.8 – 4.6".
                let (name, show, range): (&str, Box<dyn Fn(f64) -> String>, String) = match f.kind {
                    BacktestKind::Throughput => (
                        tl("Throughput"),
                        Box::new(per_week),
                        format!("{:.1} – {:.1}", f.low, f.high),
                    ),
                    BacktestKind::MedianTimeToMerge => (
                        tl("Median time to merge"),
                        Box::new(|v| hours(Some(v))),
                        if f.high >= 24.0 {
                            format!("{:.1} – {}", f.low / 24.0, days(f.high / 24.0, 1))
                        } else {
                            format!("{:.1} – {}", f.low, hours(Some(f.high)))
                        },
                    ),
                    BacktestKind::OpenAtEnd => (
                        tl("Open MRs at the end"),
                        Box::new(|v| format!("{v:.0}")),
                        format!("{:.0} – {:.0}", f.low, f.high),
                    ),
                };
                let known = !f.actual.is_nan();
                let (verdict, color) = if !known {
                    ("—".to_string(), theme.palette.text_muted)
                } else if f.in_range() {
                    (format!("✓ {}", tl("yes")), theme.tones.green.fg)
                } else {
                    (format!("✘ {}", tl("no")), theme.tones.orange.fg)
                };
                let actual = if known { show(f.actual) } else { "—".into() };
                let tip = Tip::new()
                    .title(name)
                    .stat(Stat::new(tl("Forecast"), show(f.forecast)).dot(theme.palette.accent))
                    .stat(Stat::new(tl("85% range"), range.clone()))
                    .stat(
                        Stat::new(tl("Actual"), actual.clone())
                            .color(color)
                            .strong(),
                    )
                    .note(if !known {
                        tl("Not known yet.")
                    } else if f.in_range() {
                        tl("Inside its 85% range.")
                    } else {
                        tl("Outside its 85% range.")
                    });
                let cells = vec![
                    (name.to_string(), text),
                    (show(f.forecast), text),
                    (range, text),
                    (actual, text),
                    (verdict, color),
                ];
                (cells, tip)
            })
            .unzip();
        table(
            ui,
            theme,
            &[
                (tl("Figure"), 0.30, false),
                (tl("Forecast"), 0.18, true),
                (tl("85% range"), 0.20, true),
                (tl("Actual"), 0.16, true),
                (tl("In range"), 0.16, false),
            ],
            rows,
            tips,
        );
        if b.scored > 0 {
            let share = b.hits as f64 / b.scored as f64;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(tn(
                    b.forecasts as u64,
                    "Over the last {n} forecast:",
                    "Over the last {n} forecasts:",
                ));
                ui.label(semibold(
                    tf(
                        "{hits} of {scored} figures",
                        &[
                            ("hits", &b.hits.to_string()),
                            ("scored", &b.scored.to_string()),
                        ],
                    ),
                    theme.text_size,
                ));
                ui.label(tf(
                    "in their 85% range ({percent}).",
                    &[("percent", &format!("{:.0}%", share * 100.0))],
                ));
                let verdict = if share < 0.7 {
                    tl("Below 85%: the ranges are too narrow.")
                } else if share > 0.95 && b.scored >= 10 {
                    tl("Nearly all: the ranges may be too wide.")
                } else {
                    tl("Close to 85%: the ranges are about right.")
                };
                ui.label(muted(theme, verdict));
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_question_asks_of_the_month_end_a_week_away_at_least() {
        let d = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        assert_eq!(default_date(d("2026-12-15")), d("2026-12-31"));
        assert_eq!(default_date(d("2026-12-28")), d("2027-01-31"));
        assert_eq!(default_date(d("2026-02-03")), d("2026-02-28"));
    }

    #[test]
    fn the_queue_model_holds_when_both_times_agree() {
        let mut report = StatReport::build_with_baseline(
            Default::default(),
            None,
            &[],
            &gitlab_tracker_stats::QueryFilter::default(),
        );
        report.aggregated.throughput_per_week = Some(7.0);
        // One open at 7 a week: a day, implied.
        report.aggregated.cycle_time_calendar_mean_hours = Some(24.0);
        let l = little(&report, 1).expect("both known");
        assert!(l.holds && (l.ratio - 1.0).abs() < 1e-9);
        let l = little(&report, 4).expect("both known");
        assert!(!l.holds && (l.ratio - 4.0).abs() < 1e-9);
        report.aggregated.throughput_per_week = None;
        assert!(little(&report, 7).is_none());
    }
}
