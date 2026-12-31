//! The Quality tab — the unreviewed and reverted merges, the typical diff
//! and discussion, the share of large MRs, the review signals, the data's
//! coverage — and how signals are named and graded.

use super::*;
use gitlab_tracker_stats::quality::LARGE_DIFF_LINES;

/// Where a click on the Quality tab leads.
pub(super) enum QualityPick {
    /// The MR list narrowed to these MRs, under this label.
    List(String, Vec<String>),
    /// One MR.
    Open(String),
}

/// The Quality tab. `place` is the public-holiday calendar the working days
/// follow (`None`: calendar time).
pub(super) fn quality(
    ui: &mut Ui,
    theme: &Theme,
    report: &StatReport,
    place: Option<&str>,
) -> Option<QualityPick> {
    let a = &report.aggregated;
    let mut pick = None;
    tiles(ui, theme, report, &mut pick);
    let review = |ui: &mut Ui| {
        {
            let b = report.baseline.as_ref();
            // The lines of the figures that move with the work: the size of
            // the MRs and the share abandoned (pipelines: on the overview).
            let lines_of = sparks(theme, report.series.as_ref());
            let lines = |n: f64| tf("{n} lines", &[("n", &format!("{n:.0}"))]);
            let comments = |n: f64| tf("{n} per MR", &[("n", &format!("{n:.1}"))]);
            let density = |d: f64| tf("{n} per 100 lines", &[("n", &format!("{d:.1}"))]);
            let share = |v: f64| percent(Some(v));
            figures(
                ui,
                theme,
                vec![
                    Figure::new(
                        tl("Average diff"),
                        lines(a.avg_diff_size),
                        tl("Mean lines changed (added + removed) per MR."),
                    )
                    .trend(trend(
                        theme,
                        Some(a.avg_diff_size),
                        b.map(|b| b.avg_diff_size),
                        (a.total_mrs, b.map_or(0, |b| b.total_mrs)),
                        Change::Relative,
                        Better::Lower,
                        lines,
                    ))
                    .spark(lines_of.diff),
                    Figure::new(
                        tl("Comments"),
                        comments(a.avg_comments),
                        tl("Mean number of comments per MR."),
                    )
                    .trend(trend(
                        theme,
                        Some(a.avg_comments),
                        b.map(|b| b.avg_comments),
                        (a.total_mrs, b.map_or(0, |b| b.total_mrs)),
                        Change::Relative,
                        Better::Neither,
                        comments,
                    )),
                    Figure::new(
                        tl("Density"),
                        a.avg_comment_density.map_or("—".into(), density),
                        tl("Comments per 100 changed lines: how much discussion each line draws."),
                    )
                    .flag(flagged(report, "comment_density"))
                    .trend(trend(
                        theme,
                        a.avg_comment_density,
                        b.and_then(|b| b.avg_comment_density),
                        (a.total_mrs, b.map_or(0, |b| b.total_mrs)),
                        Change::Relative,
                        Better::Neither,
                        density,
                    )),
                    Figure::new(
                        tl("Pipelines"),
                        tf(
                            "{percent} failing",
                            &[("percent", &percent(a.avg_pipeline_failure_rate))],
                        ),
                        tl("Mean share of failed pipelines, on the MRs that ran some."),
                    )
                    .flag(flagged(report, "pipeline_failure_rate"))
                    .trend(trend(
                        theme,
                        a.avg_pipeline_failure_rate,
                        b.and_then(|b| b.avg_pipeline_failure_rate),
                        (with_pipelines(a), b.map_or(0, with_pipelines)),
                        Change::Points,
                        Better::Lower,
                        share,
                    )),
                    Figure::new(
                        tl("Abandoned"),
                        tf(
                            "{percent} ({n} closed)",
                            &[
                                ("percent", &percent(a.abandon_rate)),
                                ("n", &a.closed_count.to_string()),
                            ],
                        ),
                        tl("Share of the finished MRs closed without being merged."),
                    )
                    .flag(flagged(report, "abandon_rate"))
                    .trend(trend(
                        theme,
                        a.abandon_rate,
                        b.and_then(|b| b.abandon_rate),
                        (
                            a.merged_count + a.closed_count,
                            b.map_or(0, |b| b.merged_count + b.closed_count),
                        ),
                        Change::Points,
                        Better::Lower,
                        share,
                    ))
                    .spark(lines_of.abandoned),
                ],
            );
        }
    };
    even_row(
        ui,
        theme,
        "quality_middle",
        360.0,
        vec![
            (
                tl("Share of large MRs"),
                Box::new(|ui: &mut Ui| large_share(ui, theme, report)),
            ),
            (tl("Review signals"), Box::new(review)),
        ],
    );
    card(ui, theme, tl("MR size buckets"), |ui| {
        if a.size_buckets.is_empty() {
            ui.label(muted(theme, tl("Not enough data yet.")));
            return;
        }
        let total = a
            .size_buckets
            .iter()
            .map(|b| b.total_mrs)
            .sum::<usize>()
            .max(1);
        for bucket in &a.size_buckets {
            let share = bucket.total_mrs as f32 / total as f32;
            let value = format!(
                "{:.0}% · {}",
                share * 100.0,
                hours(bucket.cycle_time_median_hours)
            );
            bar_row(
                ui,
                theme,
                tl(&bucket.label),
                share,
                theme.tones.blue.fg,
                &value,
            )
            .rich(
                Tip::new()
                    .title(tl(&bucket.label))
                    .subtitle(super::overview::lines_range(
                        bucket.min_changed_lines,
                        bucket.max_changed_lines,
                    ))
                    .stat(
                        Stat::new(tl("Share of the sample"), format!("{:.0}%", share * 100.0))
                            .square(theme.tones.blue.fg)
                            .note(tn(bucket.total_mrs as u64, "{n} MR", "{n} MRs")),
                    )
                    .stat(Stat::new(
                        tl("Median time to merge"),
                        hours(bucket.cycle_time_median_hours),
                    )),
            );
        }
        ui.label(muted(
            theme,
            tl("Share of the sample · median time to merge"),
        ));
    });
    confidence(ui, theme, report, place);
    pick
}

/// The four tiles: merged without review, reverted, diff size, comments.
fn tiles(ui: &mut Ui, theme: &Theme, report: &StatReport, pick: &mut Option<QualityPick>) {
    let a = &report.aggregated;
    let q = &report.quality;
    let share = |n: usize| {
        if q.merged > 0 {
            percent_short(n as f64 / q.merged as f64)
        } else {
            "—".into()
        }
    };
    let lines = |v: Option<f64>| match v {
        Some(v) => tf("{n} lines", &[("n", &format!("{v:.0}"))]),
        None => "—".into(),
    };
    let unreviewed = q.unreviewed.len();
    // Declared before the cards that borrow them.
    let mut unreviewed_pick: Option<QualityPick> = None;
    let mut reverted_pick: Option<QualityPick> = None;
    let mut cards: Vec<EvenCard<'_>> = Vec::new();
    cards.push((
        "",
        Box::new(|ui: &mut Ui| {
            let color = if unreviewed > 0 {
                theme.tones.orange.fg
            } else {
                theme.palette.text
            };
            tile_head(ui, theme, tl("Merged without review"), &share(unreviewed), color);
            caption(
                ui,
                theme,
                &tf(
                    "{n} of {total} merged MRs had no reviewer but their author; {self} of them merged by their own author.",
                    &[
                        ("n", &unreviewed.to_string()),
                        ("total", &q.merged.to_string()),
                        ("self", &q.self_merged.to_string()),
                    ],
                ),
            );
            if unreviewed > 0 {
                let text = tn(unreviewed as u64, "List the {n} MR →", "List the {n} MRs →");
                if link(ui, theme, &text).clicked() {
                    unreviewed_pick = Some(QualityPick::List(
                        tl("Merged without review").to_string(),
                        q.unreviewed.clone(),
                    ));
                }
            }
        }),
    ));
    cards.push((
        "",
        Box::new(|ui: &mut Ui| {
            tile_head(
                ui,
                theme,
                tl("Reverted"),
                &share(q.reverted.len()),
                theme.palette.text,
            );
            caption(
                ui,
                theme,
                &tf(
                    "{n} of {total} merged MRs undone by a later “Revert …” MR.",
                    &[
                        ("n", &q.reverted.len().to_string()),
                        ("total", &q.merged.to_string()),
                    ],
                ),
            );
            for r in q.reverted.iter().take(2) {
                let text = format!("!{} {} →", r.mr_id, r.title);
                if link(ui, theme, &text).clicked() {
                    reverted_pick = Some(QualityPick::Open(r.mr_id.clone()));
                }
            }
        }),
    ));
    cards.push((
        "",
        Box::new(|ui: &mut Ui| {
            tile_head(
                ui,
                theme,
                tl("Diff size"),
                &lines(a.diff_size_median),
                theme.palette.text,
            );
            let mut text = tf("median · P90 {p90}.", &[("p90", &lines(a.diff_size_p90))]);
            if a.diff_size_median
                .is_some_and(|m| a.avg_diff_size > 1.3 * m)
            {
                text.push(' ');
                text.push_str(&tf(
                    "The mean ({mean}) is pulled up by the largest MRs.",
                    &[("mean", &format!("{:.0}", a.avg_diff_size))],
                ));
            }
            caption(ui, theme, &text);
        }),
    ));
    cards.push((
        "",
        Box::new(|ui: &mut Ui| {
            let per_mr = |v: Option<f64>| match v {
                Some(v) => tf("{n} per MR", &[("n", &format!("{v:.0}"))]),
                None => "—".into(),
            };
            tile_head(
                ui,
                theme,
                tl("Comments"),
                &per_mr(a.comments_median),
                theme.palette.text,
            );
            let p90 = a.comments_p90.map_or("—".into(), |v| format!("{v:.0}"));
            let density = a
                .comment_density_median
                .map_or("—".into(), |v| format!("{v:.1}"));
            caption(
                ui,
                theme,
                &tf(
                    "median · P90 {p90}. Density: {density} per 100 lines (median).",
                    &[("p90", &p90), ("density", &density)],
                ),
            );
        }),
    ));
    if fit(ui, 190.0, 4) == 4 {
        even_row(ui, theme, "quality_tiles", 190.0, cards);
    } else {
        let second = cards.split_off(2);
        even_row(ui, theme, "quality_tiles_1", 190.0, cards);
        even_row(ui, theme, "quality_tiles_2", 190.0, second);
    }
    if let Some(p) = unreviewed_pick.or(reverted_pick) {
        *pick = Some(p);
    }
}

/// "11%", "5.6%": a share with one decimal under 10%.
fn percent_short(v: f64) -> String {
    let p = v * 100.0;
    if p < 10.0 && p.fract().abs() > 0.05 {
        format!("{p:.1}%")
    } else {
        format!("{p:.0}%")
    }
}

/// A tile's name, muted, over its value, large.
fn tile_head(ui: &mut Ui, theme: &Theme, name: &str, value: &str, color: Color32) {
    ui.spacing_mut().item_spacing.y = 8.0;
    ui.label(
        RichText::new(name)
            .size(theme.text_size)
            .color(theme.palette.text_muted),
    );
    ui.label(semibold(value, 24.0).color(color));
}

/// A small link in the accent colour, named for screen readers.
fn link(ui: &mut Ui, theme: &Theme, text: &str) -> egui::Response {
    ui.add(
        egui::Label::new(
            RichText::new(text)
                .size(theme.text_size - 1.0)
                .color(theme.palette.accent),
        )
        .truncate()
        .sense(Sense::click()),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The share of merged MRs over the large-MR line, period by period, against
/// the previous period's.
fn large_share(ui: &mut Ui, theme: &Theme, report: &StatReport) {
    let a = &report.aggregated;
    ui.spacing_mut().item_spacing.y = 8.0;
    caption(
        ui,
        theme,
        &tf(
            "Merged MRs over {n} changed lines, period by period. Large MRs wait longer and draw fewer comments per line.",
            &[("n", &LARGE_DIFF_LINES.to_string())],
        ),
    );
    let Some(series) = report.series.as_ref().filter(|s| s.periods.len() >= 2) else {
        ui.label(muted(theme, tl("Not enough data yet.")));
        return;
    };
    let points: Vec<Option<f64>> = series.periods.iter().map(|p| p.large_share).collect();
    let previous = report.baseline.as_ref().and_then(|b| b.large_share);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 130.0), Sense::hover());
    let most = points
        .iter()
        .flatten()
        .copied()
        .chain(previous)
        .fold(0.0, f64::max)
        .max(0.05);
    let y_of = |v: f64| rect.bottom() - 10.0 - (v / (most * 1.4)) as f32 * (rect.height() - 20.0);
    let x_of = |k: usize| rect.left() + rect.width() * k as f32 / (points.len() - 1) as f32;
    let color = theme.tones.orange.fg;
    let painter = ui.painter();
    if let Some(previous) = previous {
        let y = y_of(previous);
        painter.extend(egui::Shape::dashed_line(
            &[egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
            egui::Stroke::new(1.0, theme.palette.text_muted),
            4.0,
            4.0,
        ));
        painter.text(
            egui::pos2(rect.left() + 4.0, y - 4.0),
            egui::Align2::LEFT_BOTTOM,
            tf(
                "previous period · {percent}",
                &[("percent", &format!("{:.0}%", previous * 100.0))],
            ),
            egui::FontId::proportional(theme.text_size - 2.0),
            theme.palette.text_muted,
        );
    }
    let line: Vec<egui::Pos2> = points
        .iter()
        .enumerate()
        .filter_map(|(k, v)| v.map(|v| egui::pos2(x_of(k), y_of(v))))
        .collect();
    if line.len() >= 2 {
        painter.add(egui::Shape::line(
            line.clone(),
            egui::Stroke::new(2.0, color),
        ));
    }
    if let Some(last) = line.last() {
        painter.circle_filled(*last, 4.0, color);
    }
    // The period under the pointer: a guide, its point, its figures.
    let hovered = response.hover_pos().map(|at| {
        let k = ((at.x - rect.left()) / rect.width() * (points.len() - 1) as f32).round();
        (k.max(0.0) as usize).min(points.len() - 1)
    });
    if let Some(k) = hovered {
        let x = x_of(k);
        painter.hairline_v(x, rect.y_range(), theme.palette.border);
        if let Some(v) = points[k] {
            painter.circle_filled(egui::pos2(x, y_of(v)), 4.5, color);
            painter.circle_stroke(
                egui::pos2(x, y_of(v)),
                4.5,
                egui::Stroke::new(1.5, theme.palette.content),
            );
        }
        response.rich_at_pointer(large_tip(theme, &series.periods[k], previous));
    }
    ui.horizontal(|ui| {
        let first = series.periods.first().map(|p| period_name(series.step, p));
        let last = series.periods.last().map(|p| period_name(series.step, p));
        if let (Some(first), Some(last)) = (first, last) {
            ui.label(
                RichText::new(format!("{first} → {last}"))
                    .size(theme.text_size - 1.0)
                    .color(theme.palette.text_muted),
            );
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if let Some(share) = a.large_share {
                ui.label(
                    semibold(
                        tf(
                            "{percent} over the window · {n} of {total}",
                            &[
                                ("percent", &format!("{:.0}%", share * 100.0)),
                                ("n", &a.large_count.to_string()),
                                ("total", &a.merged_count.to_string()),
                            ],
                        ),
                        theme.text_size - 1.0,
                    )
                    .color(color),
                );
            }
        });
    });
}

/// One period of the large-MR line: its share, out of its merges, against
/// the previous period's.
fn large_tip(theme: &Theme, p: &gitlab_tracker_stats::StatPeriod, previous: Option<f64>) -> Tip {
    let tip = Tip::new().title(period_range(p));
    let tip = match p.large_share {
        Some(share) => tip.stat(
            Stat::new(tl("Large MRs"), format!("{:.0}%", share * 100.0))
                .dot(theme.tones.orange.fg)
                .note(tf(
                    "{n} of {total}",
                    &[
                        (
                            "n",
                            &((share * p.merged as f64).round() as usize).to_string(),
                        ),
                        ("total", &p.merged.to_string()),
                    ],
                ))
                .strong(),
        ),
        None => tip.note(tl("No MR merged")),
    };
    match previous {
        Some(v) => tip.stat(
            Stat::new(tl("Previous period"), format!("{:.0}%", v * 100.0))
                .dash(theme.palette.text_muted),
        ),
        None => tip,
    }
}

/// How much each figure can be trusted: what share of the sample carries
/// the data it needs.
fn confidence(ui: &mut Ui, theme: &Theme, report: &StatReport, place: Option<&str>) {
    let a = &report.aggregated;
    let q = &report.quality;
    card(ui, theme, tl("Data confidence"), |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        caption(
            ui,
            theme,
            tl("How much each figure on these tabs can be trusted: what share of the sample carries the data it needs."),
        );
        let of = |share: f64, total: usize| (share * total as f64).round() as usize;
        // Signal, covered of total (`None`: a fact, not a share), the fact,
        // what it affects.
        type Row<'a> = (&'a str, Option<(usize, usize)>, String, &'a str);
        let rows: Vec<Row> = vec![
            (
                tl("Merged MRs with timing"),
                Some((a.cycle_time_sample_size, a.merged_count)),
                String::new(),
                tl("Time to merge"),
            ),
            (
                tl("Ready time known"),
                Some((q.ready_known, q.merged)),
                String::new(),
                tl("Ready → merge, draft share"),
            ),
            (
                tl("MRs with pipelines"),
                Some((a.pipeline_sample_size, q.mrs)),
                String::new(),
                tl("Pipeline fail rate"),
            ),
            (
                tl("Reviewer coverage"),
                Some((of(a.reviewer_coverage, q.mrs), q.mrs)),
                String::new(),
                tl("By reviewer, unreviewed"),
            ),
            (
                tl("Milestone coverage"),
                Some((of(a.milestone_coverage, q.mrs), q.mrs)),
                String::new(),
                tl("By milestone"),
            ),
            (
                tl("Type label coverage"),
                Some((q.typed, q.mrs)),
                String::new(),
                tl("By type (Flow)"),
            ),
            (
                tl("Bot MRs left out"),
                None,
                q.bots_left_out.to_string(),
                tl("Every figure"),
            ),
            (
                tl("Working-day calendar"),
                None,
                place.map_or_else(|| tl("Off").to_string(), str::to_uppercase),
                tl("Every duration"),
            ),
        ];
        let muted_c = theme.palette.text_muted;
        let text = theme.palette.text;
        let tips: Vec<Tip> = rows
            .iter()
            .map(|(signal, covered, info, affects)| {
                let tip = Tip::new().title(*signal);
                let tip = match covered {
                    Some((n, total)) => {
                        let share = (*total > 0).then_some(*n as f64 / *total as f64);
                        tip.stat(Stat::new(tl("Covered"), format!("{n} / {total}")))
                            .stat(
                                Stat::new(
                                    tl("Share"),
                                    share.map_or("—".into(), |s| format!("{:.0}%", s * 100.0)),
                                )
                                .color(level_color(theme, share))
                                .strong(),
                            )
                            .note(tl("OK from 90%, warning from 60%, low below."))
                    }
                    None => tip.stat(Stat::new(tl("Value"), info.clone())),
                };
                tip.stat(Stat::new(tl("Affects"), *affects))
            })
            .collect();
        // The level as a badge: its tone by row.
        let mut tones = Vec::with_capacity(rows.len());
        let cells: Vec<Vec<Cell>> = rows
            .into_iter()
            .map(|(signal, covered, info, affects)| match covered {
                Some((n, total)) => {
                    let share = (total > 0).then_some(n as f64 / total as f64);
                    let (level, tone) = match share {
                        Some(s) if s >= 0.9 => (tl("OK"), theme.tones.green),
                        Some(s) if s >= 0.6 => (tl("WARNING"), theme.tones.amber),
                        Some(_) => (tl("LOW"), theme.tones.red),
                        None => ("", theme.tones.gray),
                    };
                    tones.push(tone);
                    vec![
                        (signal.to_string(), text),
                        (format!("{n} / {total}"), text),
                        (
                            share.map_or("—".into(), |s| format!("{:.0}%", s * 100.0)),
                            text,
                        ),
                        (level.to_string(), tone.fg),
                        (affects.to_string(), muted_c),
                    ]
                }
                None => {
                    tones.push(theme.tones.gray);
                    vec![
                        (signal.to_string(), text),
                        (info, text),
                        (String::new(), text),
                        (tl("INFO").to_string(), muted_c),
                        (affects.to_string(), muted_c),
                    ]
                }
            })
            .collect();
        badge_table(
            ui,
            theme,
            &[
                (tl("Signal"), 0.38, false),
                (tl("Covered"), 0.14, true),
                (tl("Share"), 0.12, true),
                (tl("Level"), 0.14, false),
                (tl("Affects"), 0.22, false),
            ],
            cells,
            (3, tones),
            tips,
        );
        // A small sample makes every share above shaky.
        if a.cycle_time_sample_size < SAMPLE_TARGET {
            ui.add_space(8.0);
            caption(
                ui,
                theme,
                tl("Medians and correlations become reliable from about 30 MRs."),
            );
        }
    });
}

/// A coverage's colour: green from 90%, amber from 60%, red below.
fn level_color(theme: &Theme, share: Option<f64>) -> Color32 {
    match share {
        Some(s) if s >= 0.9 => theme.tones.green.fg,
        Some(s) if s >= 0.6 => theme.tones.amber.fg,
        Some(_) => theme.tones.red.fg,
        None => theme.palette.text_muted,
    }
}

// ── Forecasts ────────────────────────────────────────────────────────────────

pub(super) fn severity(severity: &AnomalySeverity, theme: &Theme) -> (&'static str, Tone) {
    let t = &theme.tones;
    match severity {
        AnomalySeverity::Critical => (tl("CRITICAL"), t.red),
        AnomalySeverity::Warning => (tl("WARNING"), t.amber),
        AnomalySeverity::Elevated => (tl("ELEVATED"), t.blue),
        AnomalySeverity::Normal => (tl("OK"), t.green),
    }
}

/// `pipeline_failure_rate_spike` → "Pipeline failure rate", translated.
pub(super) fn metric_name(metric: &str) -> String {
    // Pressure signals on MRs left open: their id is not a readable name.
    match metric {
        "stale_open_mrs_30d" => return tl("MRs open for over 30 days").to_string(),
        "stale_open_mrs_14d" => return tl("MRs open for over 14 days").to_string(),
        "stale_open_mrs_7d" => return tl("MRs open for over 7 days").to_string(),
        _ => {}
    }
    let name = metric.trim_end_matches("_spike").replace('_', " ");
    let mut chars = name.chars();
    let name: String = match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => name,
    };
    tl(&name).to_string()
}

pub(super) fn number(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{v:.0}")
    } else {
        format!("{v:.2}")
    }
}
