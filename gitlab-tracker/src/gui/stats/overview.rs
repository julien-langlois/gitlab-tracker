//! The Overview tab: KPIs, where the time goes, the net flow, MR sizes, the backlog.

use super::*;
use bevel_widgets::kit::paint::Crisp as _;

/// The overview; returns the MRs a click on the size chart asked for (key, label).
pub(super) fn overview(
    ui: &mut Ui,
    theme: &Theme,
    report: &StatReport,
    live: &Live,
    days: Option<i64>,
) -> Option<(String, String)> {
    let a = &report.aggregated;
    let t = &theme.tones;
    let kpis: [(&str, String, String, Color32); 5] = [
        (
            tl("Merged"),
            a.merged_count.to_string(),
            tf(
                "{week} this week · {today} today",
                &[
                    ("week", &a.merged_this_week.to_string()),
                    ("today", &a.merged_today.to_string()),
                ],
            ),
            theme.palette.text_muted,
        ),
        (
            tl("Throughput"),
            a.throughput_per_week.map_or("—".into(), per_week),
            tf(
                "{n} in the last 30 days",
                &[("n", &a.merged_last_30_days.to_string())],
            ),
            theme.palette.text_muted,
        ),
        (
            tl("Median time to merge"),
            hours(a.cycle_time_median_hours),
            format!(
                "P75 {} · P90 {}",
                hours(a.cycle_time_p75_hours),
                hours(a.cycle_time_p90_hours)
            ),
            theme.palette.text_muted,
        ),
        // The time to merge without the development: an MR opened as a draft
        // when the work starts counts from its move to ready.
        (
            tl("Ready → merge"),
            hours(a.ready_to_merge_median_hours),
            tf(
                "P75 {p75} · P90 {p90} · {n} MRs",
                &[
                    ("p75", &hours(a.ready_to_merge_p75_hours)),
                    ("p90", &hours(a.ready_to_merge_p90_hours)),
                    ("n", &a.ready_to_merge_sample_size.to_string()),
                ],
            ),
            theme.palette.text_muted,
        ),
        (
            tl("Pipeline fail rate"),
            percent(a.avg_pipeline_failure_rate),
            tf(
                "{percent} of MRs with pipeline data",
                &[(
                    "percent",
                    &format!("{:.0}%", a.pipeline_data_coverage * 100.0),
                )],
            ),
            match a.avg_pipeline_failure_rate {
                Some(rate) if rate > 0.15 => t.red.fg,
                Some(rate) if rate > 0.08 => t.amber.fg,
                Some(_) => t.green.fg,
                None => theme.palette.text_muted,
            },
        ),
    ];
    let b = report.baseline.as_ref();
    let trends = [
        trend(
            theme,
            Some(a.merged_count as f64),
            b.map(|b| b.merged_count as f64),
            (a.merged_count, b.map_or(0, |b| b.merged_count)),
            Change::Relative,
            Better::Higher,
            |n| format!("{n:.0}"),
        ),
        trend(
            theme,
            a.throughput_per_week,
            b.and_then(|b| b.throughput_per_week),
            (a.merged_count, b.map_or(0, |b| b.merged_count)),
            Change::Relative,
            Better::Higher,
            per_week,
        ),
        trend(
            theme,
            a.cycle_time_median_hours,
            b.and_then(|b| b.cycle_time_median_hours),
            (
                a.cycle_time_sample_size,
                b.map_or(0, |b| b.cycle_time_sample_size),
            ),
            Change::Relative,
            Better::Lower,
            |h| hours(Some(h)),
        ),
        trend(
            theme,
            a.ready_to_merge_median_hours,
            b.and_then(|b| b.ready_to_merge_median_hours),
            (
                a.ready_to_merge_sample_size,
                b.map_or(0, |b| b.ready_to_merge_sample_size),
            ),
            Change::Relative,
            Better::Lower,
            |h| hours(Some(h)),
        ),
        trend(
            theme,
            a.avg_pipeline_failure_rate,
            b.and_then(|b| b.avg_pipeline_failure_rate),
            (with_pipelines(a), b.map_or(0, with_pipelines)),
            Change::Points,
            Better::Lower,
            |v| percent(Some(v)),
        ),
    ];
    // Each figure's line over the window; the merges' adds them up, the
    // throughput's gives their pace.
    let lines = sparks(theme, report.series.as_ref());
    let any_line = lines.merged.is_some()
        || lines.throughput.is_some()
        || lines.cycle.is_some()
        || lines.ready.is_some()
        || lines.failures.is_some();
    let lines = [
        lines.merged.as_ref(),
        lines.throughput.as_ref(),
        lines.cycle.as_ref(),
        lines.ready.as_ref(),
        lines.failures.as_ref(),
    ];
    // Under the medians' values, their confidence interval; under their
    // lines, the legend of the dashed P90 and how far the interval reads.
    let intervals = [
        None,
        None,
        interval(a.cycle_time_ci_hours),
        interval(a.ready_to_merge_ci_hours),
        None,
    ];
    let note = tl("CI by bootstrap on the sample: wide = few MRs");
    let feet = [
        None,
        None,
        lines[2].and_then(|l| l.tail.as_ref()).map(|_| Foot::Tail),
        intervals[3].as_ref().map(|_| Foot::Note(note)),
        None,
    ];
    let mut trends = trends.into_iter();
    let cards: Vec<_> = kpis
        .into_iter()
        .zip(lines)
        .zip(intervals.iter().zip(feet))
        .map(|((k, line), (interval, foot))| {
            (
                k,
                trends.next().flatten(),
                any_line.then_some(line),
                interval.as_deref(),
                foot,
            )
        })
        .collect();
    // Five tiles in a row once each keeps its name whole; else three, then
    // two (never four and a lone one).
    let per_row = match fit(ui, 200.0, 5) {
        4 => 3,
        n => n,
    };
    for chunk in cards.chunks(per_row) {
        // A line one tile of the row has, the others keep the room of.
        let any_interval = chunk.iter().any(|c| c.3.is_some());
        let any_foot = chunk.iter().any(|c| c.4.is_some());
        columns(ui, per_row, |ui, i| {
            if let Some(((label, value, caption, color), trend, line, interval, foot)) =
                chunk.get(i)
            {
                kpi(
                    ui,
                    theme,
                    label,
                    value,
                    any_interval.then_some(*interval),
                    (caption, *color),
                    trend.as_ref(),
                    *line,
                    any_foot.then_some(*foot),
                );
            }
        });
    }
    if b.is_some() {
        let mut legend = tl(
            "▲ ▼ against the previous period of the same length · green: better · orange: worse · grey: too few to tell",
        )
        .to_string();
        if let Some(days) = days {
            let [from, to, from_before, to_before] = compared_periods(chrono::Local::now(), days);
            legend.push_str(" · ");
            legend.push_str(&tf(
                "{from} – {to} against {from_before} – {to_before}",
                &[
                    ("from", &from),
                    ("to", &to),
                    ("from_before", &from_before),
                    ("to_before", &to_before),
                ],
            ));
        }
        ui.label(muted(theme, legend));
    }

    let side_by_side = ui.available_width() > 760.0;
    // The MRs' lives: where their time goes, what each period adds to the backlog.
    even_row(
        ui,
        theme,
        "lives",
        360.0,
        vec![
            (
                tl("Where the time goes"),
                Box::new(|ui: &mut Ui| where_the_time_goes(ui, theme, report)),
            ),
            (
                tl("Net flow"),
                Box::new(|ui: &mut Ui| net_flow(ui, theme, report)),
            ),
        ],
    );
    let mut pick = None;
    let mut draw_sizes = |ui: &mut Ui| pick = size_chart(ui, theme, report);
    let draw_backlog = |ui: &mut Ui| backlog(ui, theme, report, live);
    if side_by_side {
        let width = ui.available_width();
        let left = (width - GAP) * 0.6;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            ui.allocate_ui_with_layout(Vec2::new(left, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(left);
                draw_sizes(ui);
            });
            ui.allocate_ui_with_layout(
                Vec2::new(width - left - GAP, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(width - left - GAP);
                    draw_backlog(ui);
                },
            );
        });
    } else {
        draw_sizes(ui);
        draw_backlog(ui);
    }
    pick
}

/// Median time to merge per MR size, as vertical bars. A size reads in full on
/// hover; a click lists its merged MRs still tracked (key, label).
pub(super) fn size_chart(
    ui: &mut Ui,
    theme: &Theme,
    report: &StatReport,
) -> Option<(String, String)> {
    let buckets = &report.aggregated.size_buckets;
    let mut pick = None;
    card(ui, theme, tl("Time to merge by MR size"), |ui| {
        ui.horizontal(|ui| {
            dot(ui, theme.palette.accent, 8.0);
            ui.label(muted(theme, tl("Median time to merge")));
            ui.add_space(8.0);
            dot(ui, theme.tones.purple.fg, 8.0);
            ui.label(muted(theme, tl("Merged MRs")));
        });
        ui.add_space(4.0);
        if buckets.is_empty() {
            ui.label(muted(theme, tl("Not enough merged MRs yet.")));
            return;
        }
        let height = 180.0;
        let (rect, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), height + 36.0),
            Sense::hover(),
        );
        let chart = egui::Rect::from_min_size(rect.min, Vec2::new(rect.width(), height));
        ui.painter()
            .hairline_h(chart.x_range(), chart.bottom(), theme.palette.border);
        let max_time = buckets
            .iter()
            .filter_map(|b| b.cycle_time_median_hours)
            .fold(0.0, f64::max)
            .max(f64::EPSILON);
        let max_count = buckets
            .iter()
            .map(|b| b.merged_mrs)
            .max()
            .unwrap_or(1)
            .max(1);
        let slot = chart.width() / buckets.len() as f32;
        for (i, bucket) in buckets.iter().enumerate() {
            let center = chart.left() + slot * (i as f32 + 0.5);
            let column = egui::Rect::from_min_max(
                egui::pos2(chart.left() + slot * i as f32, chart.top()),
                egui::pos2(chart.left() + slot * (i as f32 + 1.0), rect.bottom()),
            );
            let response = ui.interact(column, ui.scope_id().with(("size", i)), Sense::click());
            if response.hovered() {
                ui.painter().rect_filled(
                    column,
                    CornerRadius::same(theme.radii.medium),
                    theme.palette.raised.gamma_multiply(0.6),
                );
            }
            let range = match bucket.max_changed_lines {
                Some(max) => tf(
                    "{min}–{max} changed lines",
                    &[
                        ("min", &bucket.min_changed_lines.to_string()),
                        ("max", &max.to_string()),
                    ],
                ),
                None => tf(
                    "{min}+ changed lines",
                    &[("min", &bucket.min_changed_lines.to_string())],
                ),
            };
            let response = response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .rich_at_pointer(
                    Tip::new()
                        .title(tl(&bucket.label))
                        .subtitle(range)
                        .stat(
                            Stat::new(
                                tl("Median time to merge"),
                                hours(bucket.cycle_time_median_hours),
                            )
                            .square(theme.palette.accent),
                        )
                        .stat(
                            Stat::new(tl("Merged MRs"), bucket.merged_mrs.to_string())
                                .square(theme.tones.purple.fg),
                        )
                        .hint(tl("Click to list the tracked ones")),
                );
            if response.clicked() {
                let key = format!(
                    "size:{}:{}",
                    bucket.min_changed_lines,
                    bucket
                        .max_changed_lines
                        .map_or(String::new(), |m| m.to_string())
                );
                pick = Some((key, format!("{} · {}", tl("Size"), tl(&bucket.label))));
            }
            let bar_width = (slot * 0.28).min(36.0);
            let time = bucket.cycle_time_median_hours.unwrap_or(0.0);
            let time_height = (time / max_time) as f32 * (height - 20.0);
            let count_height = bucket.merged_mrs as f32 / max_count as f32 * (height - 20.0);
            let time_rect = egui::Rect::from_min_max(
                egui::pos2(center - bar_width - 2.0, chart.bottom() - time_height),
                egui::pos2(center - 2.0, chart.bottom()),
            );
            let count_rect = egui::Rect::from_min_max(
                egui::pos2(center + 2.0, chart.bottom() - count_height),
                egui::pos2(center + bar_width + 2.0, chart.bottom()),
            );
            let radius = CornerRadius {
                nw: 3,
                ne: 3,
                sw: 0,
                se: 0,
            };
            ui.painter()
                .rect_filled(time_rect, radius, theme.palette.accent);
            ui.painter()
                .rect_filled(count_rect, radius, theme.tones.purple.fg);
            ui.painter().text(
                egui::pos2(time_rect.center().x, time_rect.top() - 4.0),
                egui::Align2::CENTER_BOTTOM,
                hours(bucket.cycle_time_median_hours),
                egui::FontId::proportional(theme.text_size - 2.5),
                theme.palette.text_secondary,
            );
            ui.painter().text(
                egui::pos2(count_rect.center().x, count_rect.top() - 4.0),
                egui::Align2::CENTER_BOTTOM,
                bucket.merged_mrs.to_string(),
                egui::FontId::proportional(theme.text_size - 2.5),
                theme.palette.text_secondary,
            );
            ui.painter().text(
                egui::pos2(center, chart.bottom() + 8.0),
                egui::Align2::CENTER_TOP,
                tl(&bucket.label),
                egui::FontId::proportional(theme.text_size - 2.0),
                theme.palette.text_muted,
            );
        }
    });
    pick
}

pub(super) fn backlog(ui: &mut Ui, theme: &Theme, report: &StatReport, live: &Live) {
    let t = &theme.tones;
    let ages = &live.ages;
    let open = live.open;
    let median = (!ages.is_empty()).then(|| ages[ages.len() / 2]);
    let oldest = ages.last().copied();
    let queue = &report.poisson.queue_insight;
    card(ui, theme, tl("Backlog health"), |ui| {
        ui.label(muted(
            theme,
            tl("The tracked MRs open now, as on the cockpit"),
        ));
        let scale = oldest.unwrap_or(1.0).max(30.0) as f32;
        meter(
            ui,
            theme,
            tl("Open MRs"),
            &open.to_string(),
            (open as f32 / 25.0).min(1.0),
            theme.palette.accent,
        );
        // How many were open at the end of each period of the window, from
        // the statistics recorded.
        if let Some(line) = sparks(theme, report.series.as_ref()).open {
            spark_band(ui, theme, &line, "open_mrs");
            ui.add_space(6.0);
        }
        meter(
            ui,
            theme,
            tl("Median age"),
            &median.map_or("—".into(), |d| days(d, 1)),
            median.unwrap_or(0.0) as f32 / scale,
            t.green.fg,
        );
        meter(
            ui,
            theme,
            tl("Oldest"),
            &oldest.map_or("—".into(), |d| days(d, 0)),
            oldest.unwrap_or(0.0) as f32 / scale,
            t.red.fg,
        );
        let stale = format!("{} · {} · {}", live.stale[0], live.stale[1], live.stale[2]);
        meter(
            ui,
            theme,
            tl("Stale ≥ 7 · 14 · 30 days"),
            &stale,
            live.stale[0] as f32 / open.max(1) as f32,
            t.amber.fg,
        );
        let wait = match queue.status {
            QueueStatus::OverCapacity => tl("Over capacity").to_string(),
            QueueStatus::Stable => hours(queue.expected_wait_hours),
            QueueStatus::InsufficientData => "—".to_string(),
        };
        let fraction = queue.traffic_intensity.unwrap_or(0.0).min(1.0) as f32;
        meter(
            ui,
            theme,
            tl("Expected wait (queue model)"),
            &wait,
            fraction,
            t.amber.fg,
        );
    });
}

/// The window of `days` ending `now` and the one before it, as their bounds'
/// days: "16/11", or "16/11/25" on all four when one falls in another year
/// (over a year, the bounds would otherwise read alike).
fn compared_periods(now: chrono::DateTime<chrono::Local>, days: i64) -> [String; 4] {
    use chrono::Datelike as _;
    let start = now - chrono::Duration::days(days);
    let earlier = start - chrono::Duration::days(days);
    let format = if earlier.year() == now.year() {
        "%d/%m"
    } else {
        "%d/%m/%y"
    };
    [start, now, earlier, start].map(|t| t.format(format).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone as _;

    #[test]
    fn the_compared_periods_carry_their_year_when_one_is_not_this_one() {
        let now = chrono::Local
            .with_ymd_and_hms(2026, 12, 15, 12, 0, 0)
            .single()
            .expect("a local time");
        assert_eq!(
            compared_periods(now, 30),
            ["15/11", "15/12", "16/10", "15/11"]
        );
        assert_eq!(
            compared_periods(now, 365),
            ["15/12/25", "15/12/26", "15/12/24", "15/12/25"]
        );
    }
}
