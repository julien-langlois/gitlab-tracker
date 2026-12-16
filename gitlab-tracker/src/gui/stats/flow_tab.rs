//! The Flow tab: the aging of the open MRs, the cumulative flow, time to
//! merge by type, target branch, author, reviewer and milestone, lead time
//! from merge to each branch.

use super::*;
use gitlab_tracker_stats::Spread;

/// The Flow tab; returns the open MR whose dot was clicked.
pub(super) fn flow(
    ui: &mut Ui,
    theme: &Theme,
    report: &StatReport,
    open: &[Open],
) -> Option<String> {
    let picked = aging(ui, theme, report, open);
    cumulative_flow(ui, theme, &report.cumulative);
    even_row(
        ui,
        theme,
        "spreads",
        360.0,
        vec![
            (
                tl("Time to merge by type"),
                Box::new(|ui: &mut Ui| {
                    spreads(
                        ui,
                        theme,
                        tl("From the type labels (bug, feature, chore…), else the title's prefix (fix:, feat:…). Bar = middle half (P25–P75), dot = median."),
                        &report.by_type,
                    )
                }),
            ),
            (
                tl("Time to merge by target branch"),
                Box::new(|ui: &mut Ui| {
                    spreads(
                        ui,
                        theme,
                        tl("Same reading, by the branch the MR goes into."),
                        &report.by_target,
                    )
                }),
            ),
        ],
    );
    existing(ui, theme, report);
    promotions(ui, theme, report);
    picked
}

/// The most groups a spread card shows.
const MAX_ROWS: usize = 6;

/// Groups' time to merge, one row each: the name, the middle half and the
/// median on a shared scale, the median and the count.
fn spreads(ui: &mut Ui, theme: &Theme, about: &str, rows: &[Spread]) {
    ui.spacing_mut().item_spacing.y = 8.0;
    caption(ui, theme, about);
    if rows.is_empty() {
        ui.label(muted(theme, tl("Not enough data yet.")));
        return;
    }
    let top = nice_days(
        rows.iter()
            .take(MAX_ROWS)
            .map(|s| {
                if s.count < gitlab_tracker_stats::spread::MIN_INTERVAL_SAMPLE {
                    s.median
                } else {
                    s.p75
                }
            })
            .fold(0.0, f64::max)
            / 24.0,
    );
    const NAME: f32 = 90.0;
    const VALUE: f32 = 92.0;
    const GUTTER: f32 = 12.0;
    let track = (ui.available_width() - NAME - VALUE - 2.0 * GUTTER).max(60.0);
    ui.add_space(6.0);
    ui.spacing_mut().item_spacing.y = 10.0;
    // The six biggest groups: the others have too few MRs to read.
    for s in rows.iter().take(MAX_ROWS) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GUTTER;
            let name = if s.key.is_empty() {
                tl("no type")
            } else {
                s.key.as_str()
            };
            ui.allocate_ui_with_layout(
                Vec2::new(NAME, 16.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_min_width(NAME);
                    ui.add(egui::Label::new(RichText::new(name).size(theme.text_size)).truncate());
                },
            );
            let few = s.count < gitlab_tracker_stats::spread::MIN_INTERVAL_SAMPLE;
            let response = spread_bar(ui, theme, track, top, s);
            let value = if few {
                tf("too few · n {n}", &[("n", &s.count.to_string())])
            } else {
                tf(
                    "{median} · n {n}",
                    &[
                        ("median", &hours(Some(s.median))),
                        ("n", &s.count.to_string()),
                    ],
                )
            };
            let tip = Tip::new().title(name).subtitle(tn(
                s.count as u64,
                "{n} merged MR",
                "{n} merged MRs",
            ));
            let tip = if few {
                tip.stat(
                    Stat::new(tl("Median"), hours(Some(s.median))).dot(theme.palette.text_muted),
                )
                .note(tl("Too few MRs for a spread: the median alone."))
            } else {
                tip.stat(Stat::new("P25", hours(Some(s.p25))).square(theme.palette.accent))
                    .stat(Stat::new(tl("Median"), hours(Some(s.median))).dot(theme.palette.text))
                    .stat(Stat::new("P75", hours(Some(s.p75))).square(theme.palette.accent))
                    .note(tl("Half of the MRs took between P25 and P75."))
            };
            response.rich_at_pointer(tip);
            ui.allocate_ui_with_layout(
                Vec2::new(VALUE, 16.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.set_min_width(VALUE);
                    ui.label(
                        RichText::new(value)
                            .size(theme.text_size)
                            .color(theme.palette.text_muted),
                    );
                },
            );
        });
    }
    // The scale under the tracks.
    ui.spacing_mut().item_spacing.y = 6.0;
    let (band, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 14.0), Sense::hover());
    let left = band.left() + NAME + GUTTER;
    let font = egui::FontId::proportional(theme.text_size - 2.0);
    for (k, align) in [
        (0.0, egui::Align2::LEFT_CENTER),
        (0.5, egui::Align2::CENTER_CENTER),
        (1.0, egui::Align2::RIGHT_CENTER),
    ] {
        let text = if k == 0.0 {
            "0".to_string()
        } else {
            days(top * k as f64, 0)
        };
        ui.painter().text(
            egui::pos2(left + track * k, band.center().y),
            align,
            text,
            font.clone(),
            theme.palette.text_muted,
        );
    }
}

/// Lead time from merge to each tracked branch.
fn promotions(ui: &mut Ui, theme: &Theme, report: &StatReport) {
    card(ui, theme, tl("Lead time from merge to branch"), |ui| {
        if report.promotions.is_empty() {
            ui.label(muted(
                theme,
                tl("No promotion to the other tracked branches recorded yet."),
            ));
            return;
        }
        let max = report
            .promotions
            .iter()
            .filter_map(|p| p.p90_hours.or(p.median_hours))
            .fold(0.0, f64::max)
            .max(f64::EPSILON);
        ui.spacing_mut().item_spacing.y = 10.0;
        for p in &report.promotions {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                ui.allocate_ui_with_layout(
                    Vec2::new(120.0, 22.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        // Same as `bar_row`: the bars line up whatever the branch's name.
                        ui.set_min_width(120.0);
                        ui.add(egui::Label::new(mono(&p.branch, theme.text_size - 0.5)).truncate());
                    },
                );
                let width = (ui.available_width() - 190.0).max(60.0);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 22.0), Sense::hover());
                let radius = CornerRadius::same(4);
                ui.painter()
                    .rect_filled(rect, radius, theme.palette.content);
                let mut p90 = rect;
                p90.set_width(rect.width() * (p.p90_hours.unwrap_or(0.0) / max) as f32);
                ui.painter()
                    .rect_filled(p90, radius, theme.palette.accent.gamma_multiply(0.3));
                let mut median = rect;
                median.set_width(rect.width() * (p.median_hours.unwrap_or(0.0) / max) as f32);
                ui.painter()
                    .rect_filled(median, radius, theme.palette.accent);
                ui.label(
                    RichText::new(tf(
                        "median {median} · P90 {p90}",
                        &[
                            ("median", &hours(p.median_hours)),
                            ("p90", &hours(p.p90_hours)),
                        ],
                    ))
                    .color(theme.palette.text_secondary),
                );
            });
        }
        ui.add_space(4.0);
        super::super::widgets::rule(ui, theme);
        egui::Grid::new("promotions")
            .num_columns(6)
            .spacing(Vec2::new(24.0, 8.0))
            .show(ui, |ui| {
                for title in ["Branch", "MRs", "Median", "P90", "Max", "Via copy"] {
                    let title = tl(title);
                    ui.label(muted(theme, title));
                }
                ui.end_row();
                for p in &report.promotions {
                    ui.label(mono(&p.branch, theme.text_size - 1.0));
                    ui.label(p.arrivals.to_string());
                    ui.label(hours(p.median_hours));
                    ui.label(hours(p.p90_hours));
                    ui.label(hours(p.max_hours));
                    ui.label(format!("{:.0}%", p.copied_share * 100.0));
                    ui.end_row();
                }
            });
        // Each branch's median over the window, period by period.
        let lines = promotion_sparks(theme, report.series.as_ref());
        if !lines.is_empty() {
            ui.add_space(4.0);
            super::super::widgets::rule(ui, theme);
            ui.label(muted(theme, tl("Median over the window")));
            for (i, (branch, line)) in lines.iter().enumerate() {
                if i > 0 {
                    ui.add_space(8.0);
                }
                ui.label(mono(branch, theme.text_size - 1.0));
                spark_band(ui, theme, line, branch);
            }
        }
    });
}

/// Time to merge by author, reviewer and milestone; merged MRs by milestone.
fn existing(ui: &mut Ui, theme: &Theme, report: &StatReport) {
    let a = &report.aggregated;
    let per_row = fit(ui, 300.0, 3);
    let lists = [
        (
            tl("Time to merge by author"),
            top(&a.cycle_time_by_author, 8),
            theme.palette.accent,
        ),
        (
            tl("Time to merge by reviewer"),
            top(&a.cycle_time_by_reviewer, 8),
            theme.tones.teal.fg,
        ),
        (
            tl("Time to merge by milestone"),
            top(&a.cycle_time_by_milestone, 8),
            theme.tones.purple.fg,
        ),
    ];
    for chunk in lists.chunks(per_row) {
        columns(ui, per_row, |ui, i| {
            if let Some((title, entries, color)) = chunk.get(i) {
                bar_list(ui, theme, title, entries, *color, |h| hours(Some(h)));
            }
        });
    }
    let mut milestones: Vec<(String, f64)> = a
        .throughput_by_milestone
        .iter()
        .map(|(k, v)| (k.clone(), f64::from(*v)))
        .collect();
    milestones.sort_by(|x, y| y.1.total_cmp(&x.1));
    milestones.truncate(10);
    bar_list(
        ui,
        theme,
        tl("Merged MRs by milestone"),
        &milestones,
        theme.tones.green.fg,
        |v| format!("{v:.0}"),
    );
}
