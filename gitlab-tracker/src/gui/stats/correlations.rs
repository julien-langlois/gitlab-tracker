//! The Correlations tab: Spearman correlations between MR traits, with their
//! confidence, what is left at equal size and the correction for the pairs
//! tested together; the selected pair plotted; two groups compared.

use super::*;
use egui::{pos2, Align2, FontId, Rect, Shape, Stroke};
use gitlab_tracker_stats::{CorrelationReading, CorrelationResult, GroupComparison, GroupKind};

/// What the Correlations tab asks for: the MR to open (a dot clicked).
pub(super) fn correlations(ui: &mut Ui, theme: &Theme, report: &StatReport) -> Option<String> {
    let mut rows: Vec<&CorrelationResult> = report.correlations.iter().collect();
    rows.sort_by(|a, b| b.rho.abs().total_cmp(&a.rho.abs()));
    let id = ui.make_persistent_id("stats_correlation_pick");
    let picked: Option<MetricPair> = ui.data(|d| d.get_temp(id));
    let selected = picked
        .and_then(|p| rows.iter().position(|r| r.pair == p))
        .unwrap_or(0);
    card(ui, theme, tl("Spearman correlations"), |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        caption(
            ui,
            theme,
            &tf(
                "“At equal size” removes the share of the link that MR size explains. “q” is the p-value corrected for testing {n} pairs at once (Benjamini–Hochberg). Greyed out: q ≥ 0.05. Click a row to plot it.",
                &[("n", &rows.len().to_string())],
            ),
        );
        if rows.is_empty() {
            ui.label(muted(theme, tl("Not enough MRs to correlate yet.")));
            return;
        }
        if let Some(i) = table_of(ui, theme, &rows, selected) {
            ui.data_mut(|d| d.insert_temp(id, rows[i].pair.clone()));
        }
        let alone = rows.iter().filter(|r| r.p_value < 0.05).count();
        let corrected = rows
            .iter()
            .filter(|r| r.q_value.unwrap_or(r.p_value) < 0.05)
            .count();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(tf(
                "{n} pairs tested: {alone} pass p < 0.05 on their own,",
                &[
                    ("n", &rows.len().to_string()),
                    ("alone", &alone.to_string()),
                ],
            ));
            ui.label(semibold(
                tn(
                    corrected as u64,
                    "{n} remains after correction.",
                    "{n} remain after correction.",
                ),
                theme.text_size,
            ));
        });
    });
    let mut opened = None;
    let plotted = rows.get(selected).copied();
    let opened_ref = &mut opened;
    let mut cards: Vec<EvenCard> = Vec::new();
    if let Some(c) = plotted {
        cards.push((
            pair_label(&c.pair),
            Box::new(move |ui: &mut Ui| *opened_ref = scatter(ui, theme, c)),
        ));
    }
    cards.push((
        tl("Group comparisons"),
        Box::new(|ui: &mut Ui| groups(ui, theme, &report.groups)),
    ));
    even_row(ui, theme, "correlations_below", 360.0, cards);
    opened
}

/// The table; returns the row clicked.
fn table_of(
    ui: &mut Ui,
    theme: &Theme,
    rows: &[&CorrelationResult],
    selected: usize,
) -> Option<usize> {
    let (cells, tips): (Vec<Vec<Cell>>, Vec<Tip>) = rows
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let reading = c.reading();
            let shown = matches!(
                reading,
                CorrelationReading::Holds | CorrelationReading::MostlySize
            );
            let ink = if shown {
                theme.palette.text
            } else {
                theme.palette.text_muted
            };
            let signed = |v: f64| format!("{v:+.2}").replace('-', "−");
            let plain = |v: f64| format!("{v:.2}").replace('-', "−");
            let ci = c.ci95.map_or("—".into(), |[lo, hi]| {
                format!("{} – {}", plain(lo), plain(hi))
            });
            let equal = match c.at_equal_size {
                Some(v) if reading == CorrelationReading::MostlySize => {
                    (signed(v), theme.tones.orange.fg)
                }
                Some(v) => (signed(v), ink),
                None => ("—".into(), theme.palette.text_muted),
            };
            let q = c.q_value.unwrap_or(c.p_value);
            let q = if q < 0.01 {
                format!("{q:.3}")
            } else {
                format!("{q:.2}")
            };
            let read = match reading {
                CorrelationReading::Holds => strength(&c.interpretation),
                CorrelationReading::MostlySize => tl("mostly size"),
                CorrelationReading::NotAfterCorrection => tl("not after correction"),
                CorrelationReading::NotSignificant => tl("not significant"),
            };
            let (read_tone, why) = match reading {
                CorrelationReading::Holds => (
                    theme.tones.green,
                    tl("The link holds once corrected for the pairs tested together."),
                ),
                CorrelationReading::MostlySize => (
                    theme.tones.orange,
                    tl("Most of the link goes at equal size: the MR size drives both."),
                ),
                CorrelationReading::NotAfterCorrection => (
                    theme.tones.gray,
                    tl("Passes p < 0.05 on its own, not once corrected for the pairs tested together."),
                ),
                CorrelationReading::NotSignificant => (
                    theme.tones.gray,
                    tl("Too weak to tell apart from chance."),
                ),
            };
            let p = if c.p_value < 0.01 {
                format!("{:.3}", c.p_value)
            } else {
                format!("{:.2}", c.p_value)
            };
            let tip = Tip::new()
                .title(pair_label(&c.pair))
                .chip(read, read_tone)
                .stat(
                    Stat::new("ρ", signed(c.rho))
                        .note(tn(c.sample_size as u64, "{n} MR", "{n} MRs"))
                        .strong(),
                )
                .stat(Stat::new(tl("95% CI"), ci.clone()))
                .stat({
                    let row = Stat::new(tl("At equal size"), equal.0.clone());
                    // Orange when the size explains the link, as in the table.
                    if reading == CorrelationReading::MostlySize {
                        row.color(equal.1)
                    } else {
                        row
                    }
                })
                .stat(Stat::new("p", p))
                .stat(Stat::new("q", q.clone()))
                .note(why)
                .hint(if i == selected {
                    tl("Plotted below")
                } else {
                    tl("Click to plot it")
                });
            let cells = vec![
                (pair_label(&c.pair).to_string(), ink),
                (signed(c.rho), ink),
                (ci, ink),
                equal,
                (q, ink),
                (read.to_string(), ink),
            ];
            (cells, tip)
        })
        .unzip();
    pick_table(
        ui,
        theme,
        &[
            (tl("Pair"), 0.30, false),
            ("ρ", 0.09, true),
            (tl("95% CI"), 0.15, true),
            (tl("At equal size"), 0.15, true),
            ("q", 0.10, true),
            (tl("Reading"), 0.21, false),
        ],
        cells,
        selected,
        tips,
    )
}

/// How a side of a pair is shown on the axes.
#[derive(Clone, Copy)]
enum Unit {
    Hours,
    Count(&'static str, &'static str),
    Share,
    Score,
}

fn units(pair: &MetricPair) -> (Unit, Unit) {
    use MetricPair::*;
    let lines = Unit::Count("{n} line", "{n} lines");
    let comments = Unit::Count("{n} comment", "{n} comments");
    match pair {
        DiffSizeVsCycleTime => (lines, Unit::Hours),
        DiffSizeVsComments => (lines, comments),
        CommentsVsCycleTime => (comments, Unit::Hours),
        PipelineFailuresVsCycleTime => (Unit::Share, Unit::Hours),
        CommitsCountVsCycleTime => (Unit::Count("{n} commit", "{n} commits"), Unit::Hours),
        DiffDifficultyVsCycleTime => (Unit::Score, Unit::Hours),
        ReviewersVsCycleTime => (Unit::Count("{n} reviewer", "{n} reviewers"), Unit::Hours),
        FilesChangedVsComments => (Unit::Count("{n} file", "{n} files"), comments),
        DraftTimeVsReviewTime => (Unit::Hours, Unit::Hours),
    }
}

/// A value on an axis: bare at the ends, with its unit in the middle.
fn tick(unit: Unit, value: f64, named: bool) -> String {
    tick_on(unit, value, value, named)
}

/// The same, on an axis reaching `top`: an axis in days says its zero in
/// days too.
fn tick_on(unit: Unit, value: f64, top: f64, named: bool) -> String {
    match unit {
        Unit::Hours if top >= 48.0 => days(value / 24.0, 0),
        Unit::Hours => tf("{n} h", &[("n", &format!("{value:.0}"))]),
        Unit::Count(one, other) if named => tn(value.round() as u64, one, other),
        Unit::Count(..) => format!("{value:.0}"),
        Unit::Share => format!("{:.0}%", value * 100.0),
        Unit::Score => format!("{value:.2}"),
    }
}

/// One dot per MR, the least-squares line through them; the dot under the
/// pointer named, a click opens its MR.
fn scatter(ui: &mut Ui, theme: &Theme, c: &CorrelationResult) -> Option<String> {
    ui.spacing_mut().item_spacing.y = 8.0;
    caption(
        ui,
        theme,
        tl("One dot per merged MR. Hover for the MR, click to open it."),
    );
    if c.points.is_empty() {
        ui.label(muted(theme, tl("Not enough data yet.")));
        return None;
    }
    let (x_unit, y_unit) = units(&c.pair);
    let span = |get: fn(&gitlab_tracker_stats::CorrelationPoint) -> f64| {
        let lo = c
            .points
            .iter()
            .map(get)
            .fold(f64::INFINITY, f64::min)
            .min(0.0);
        let hi = c.points.iter().map(get).fold(f64::NEG_INFINITY, f64::max);
        (lo, if hi > lo { hi } else { lo + 1.0 })
    };
    let (x0, x1) = span(|p| p.x);
    let (y0, y1) = span(|p| p.y);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 230.0), Sense::click());
    let font = FontId::proportional(theme.text_size - 2.0);
    let left = ui
        .painter()
        .layout_no_wrap(
            tick(y_unit, y1, false),
            font.clone(),
            theme.palette.text_muted,
        )
        .size()
        .x
        .max(24.0)
        + 8.0;
    let plot = Rect::from_min_max(
        pos2(rect.left() + left, rect.top() + 10.0),
        pos2(rect.right() - 10.0, rect.bottom() - 26.0),
    );
    let at = |x: f64, y: f64| {
        pos2(
            plot.left() + ((x - x0) / (x1 - x0)) as f32 * plot.width(),
            plot.bottom() - ((y - y0) / (y1 - y0)) as f32 * plot.height(),
        )
    };
    let painter = ui.painter();
    painter.hairline_h(plot.x_range(), plot.bottom(), theme.palette.border);
    painter.hairline_v(plot.left(), plot.y_range(), theme.palette.border);
    // The least-squares line, over the plot only.
    let n = c.points.len() as f64;
    let (mx, my) = (
        c.points.iter().map(|p| p.x).sum::<f64>() / n,
        c.points.iter().map(|p| p.y).sum::<f64>() / n,
    );
    let sxx: f64 = c.points.iter().map(|p| (p.x - mx).powi(2)).sum();
    if sxx > 0.0 {
        let slope = c
            .points
            .iter()
            .map(|p| (p.x - mx) * (p.y - my))
            .sum::<f64>()
            / sxx;
        let line = |x: f64| (my + slope * (x - mx)).clamp(y0, y1);
        painter.with_clip_rect(plot).extend(Shape::dashed_line(
            &[at(x0, line(x0)), at(x1, line(x1))],
            Stroke::new(1.5, theme.tones.purple.fg),
            5.0,
            4.0,
        ));
    }
    let hovered = response.hover_pos().and_then(|pointer| {
        c.points
            .iter()
            .map(|p| (p, at(p.x, p.y).distance(pointer)))
            .filter(|(_, d)| *d <= 9.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(p, _)| p)
    });
    for p in &c.points {
        painter.circle_filled(at(p.x, p.y), 5.0, theme.palette.accent.gamma_multiply(0.85));
    }
    if let Some(p) = hovered {
        let centre = at(p.x, p.y);
        painter.circle_filled(centre, 7.0, theme.tones.orange.fg);
        let name = format!("!{}", p.mr_id);
        let galley = painter.layout_no_wrap(name, font.clone(), theme.palette.text);
        // The name beside the dot, on the side with room.
        let pos = if centre.x + 10.0 + galley.size().x > plot.right() {
            pos2(
                centre.x - 10.0 - galley.size().x,
                centre.y - 10.0 - galley.size().y,
            )
        } else {
            pos2(centre.x + 10.0, centre.y - 10.0 - galley.size().y)
        };
        painter.galley(pos, galley, theme.palette.text);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let muted_ink = theme.palette.text_muted;
    let below = plot.bottom() + 12.0;
    painter.text(
        pos2(plot.left(), below),
        Align2::LEFT_CENTER,
        tick_on(x_unit, x0, x1, false),
        font.clone(),
        muted_ink,
    );
    painter.text(
        pos2(plot.center().x, below),
        Align2::CENTER_CENTER,
        tick_on(x_unit, (x0 + x1) / 2.0, x1, true),
        font.clone(),
        muted_ink,
    );
    painter.text(
        pos2(plot.right(), below),
        Align2::RIGHT_CENTER,
        tick_on(x_unit, x1, x1, false),
        font.clone(),
        muted_ink,
    );
    painter.text(
        pos2(rect.left(), plot.bottom()),
        Align2::LEFT_CENTER,
        tick_on(y_unit, y0, y1, false),
        font.clone(),
        muted_ink,
    );
    painter.text(
        pos2(rect.left(), plot.top()),
        Align2::LEFT_CENTER,
        tick(y_unit, y1, false),
        font,
        muted_ink,
    );
    // Each side named as the pair names it: "Commits", "time to merge".
    let label = pair_label(&c.pair);
    let (x_name, y_name) = label.split_once(" ↔ ").unwrap_or((label, label));
    let capital = |name: &str| {
        let mut chars = name.chars();
        chars
            .next()
            .map(|c| c.to_uppercase().chain(chars).collect::<String>())
            .unwrap_or_default()
    };
    let (x_name, y_name) = (capital(x_name), capital(y_name));
    let response = match hovered {
        Some(p) => response.rich_at_pointer(
            Tip::new()
                .mr(&p.mr_id, &p.title)
                .stat(Stat::new(x_name, tick(x_unit, p.x, true)))
                .stat(Stat::new(y_name, tick(y_unit, p.y, true)))
                .hint(tl("Open the MR")),
        ),
        None => response,
    };
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Image, true, pair_label(&c.pair))
    });
    if response.clicked() {
        return hovered.map(|p| p.mr_id.clone());
    }
    None
}

/// Two groups' medians, a row each: the gap, then the figures it rests on.
fn groups(ui: &mut Ui, theme: &Theme, groups: &[GroupComparison]) {
    ui.spacing_mut().item_spacing.y = 8.0;
    caption(
        ui,
        theme,
        tl("Median time to merge of two groups, compared with a Mann-Whitney test. Read as a gap in days, not a coefficient."),
    );
    if groups.is_empty() {
        ui.label(muted(
            theme,
            tl("Not enough merged MRs in two groups to compare yet."),
        ));
        return;
    }
    for g in groups {
        let name = match &g.kind {
            GroupKind::FailedPipeline => tl("With a failed pipeline").to_string(),
            GroupKind::Types { first, second } => tf(
                "{first} vs {second}",
                // The type keys as the Flow tab shows them.
                &[("first", first), ("second", second)],
            ),
            GroupKind::OpenedAsDraft => tl("Opened as a draft vs opened ready").to_string(),
            GroupKind::Reviewers => tl("2+ reviewers vs 1").to_string(),
        };
        let gap = g.gap_hours() / 24.0;
        let gap_text = format!(
            "{}{}",
            if gap >= 0.0 { "+" } else { "−" },
            days(gap.abs(), 1)
        );
        let significant = g.significant();
        let gap_ink = match (significant, gap >= 0.0) {
            (false, _) => theme.palette.text_muted,
            (true, true) => theme.tones.orange.fg,
            (true, false) => theme.tones.green.fg,
        };
        let medians = format!(
            "{} vs {}",
            days(g.medians[0] / 24.0, 1),
            days(g.medians[1] / 24.0, 1)
        );
        let mut detail = format!(
            "{} · n {} / {} · p {}",
            if g.kind == GroupKind::OpenedAsDraft {
                tf("review time {medians}", &[("medians", &medians)])
            } else {
                medians
            },
            g.sizes[0],
            g.sizes[1],
            // Three decimals near the threshold: "0.05" would not say which side.
            if g.p_value < 0.1 {
                format!("{:.3}", g.p_value)
            } else {
                format!("{:.2}", g.p_value)
            }
        );
        if !significant {
            detail = format!("{detail} · {}", tl("not significant"));
        }
        // A well when it counts, a bare outline when it doesn't.
        let frame = if significant {
            bevel_widgets::kit::Well::new().frame_for(ui)
        } else {
            egui::Frame::new().stroke(crate::gui::widgets::hairline(
                ui.ctx(),
                theme.palette.border,
            ))
        };
        frame
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 4.0;
                let ink = if significant {
                    theme.palette.text
                } else {
                    theme.palette.text_muted
                };
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&name).color(ink));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(semibold(&gap_text, theme.text_size).color(gap_ink));
                    });
                });
                ui.label(
                    RichText::new(detail)
                        .size(theme.text_size - 1.0)
                        .color(theme.palette.text_muted),
                );
            })
            .response
            .rich(group_tip(theme, g, &name, &gap_text, gap_ink));
    }
}

/// A comparison's figures, a row each: the two groups' medians and sizes,
/// the gap, the test's p.
fn group_tip(theme: &Theme, g: &GroupComparison, name: &str, gap: &str, ink: Color32) -> Tip {
    let (first, second) = match &g.kind {
        GroupKind::FailedPipeline => (
            tl("With a failed pipeline").to_string(),
            tl("Without").to_string(),
        ),
        GroupKind::Types { first, second } => (first.clone(), second.clone()),
        GroupKind::OpenedAsDraft => (
            tl("Opened as a draft").to_string(),
            tl("Opened ready").to_string(),
        ),
        GroupKind::Reviewers => (tl("2+ reviewers").to_string(), tl("1 reviewer").to_string()),
    };
    let median = |k: usize| days(g.medians[k] / 24.0, 1);
    let mrs = |k: usize| tn(g.sizes[k] as u64, "{n} MR", "{n} MRs");
    let p = if g.p_value < 0.1 {
        format!("{:.3}", g.p_value)
    } else {
        format!("{:.2}", g.p_value)
    };
    let subtitle = if g.kind == GroupKind::OpenedAsDraft {
        tl("Median review time")
    } else {
        tl("Median time to merge")
    };
    Tip::new()
        .title(name)
        .subtitle(subtitle)
        .stat(
            Stat::new(first, median(0))
                .square(theme.tones.orange.fg)
                .note(mrs(0)),
        )
        .stat(
            Stat::new(second, median(1))
                .square(theme.palette.accent)
                .note(mrs(1)),
        )
        .stat(Stat::new(tl("Gap"), gap).color(ink).strong())
        .stat(Stat::new("p", p).note(tl("Mann-Whitney")))
        .note(if g.significant() {
            tl("Below 0.05: the gap is unlikely to be chance.")
        } else {
            tl("0.05 or more: the gap may be chance.")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_axes_name_the_unit_in_the_middle_only() {
        let commits = Unit::Count("{n} commit", "{n} commits");
        assert_eq!(tick(commits, 6.0, true), "6 commits");
        assert_eq!(tick(commits, 12.0, false), "12");
        assert_eq!(tick(Unit::Hours, 216.0, false), "9 d");
        assert_eq!(tick(Unit::Hours, 5.0, false), "5 h");
        assert_eq!(tick(Unit::Share, 0.25, false), "25%");
        assert_eq!(tick_on(Unit::Hours, 0.0, 216.0, false), "0 d");
    }
}
