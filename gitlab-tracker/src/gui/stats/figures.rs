//! The page's building blocks: number formats, meters, trends against the period before, figure rows, bars, KPIs.

use super::*;
use bevel_widgets::kit::paint::Crisp as _;

/// `count` equal columns `GAP` apart, each drawn by `cell(ui, index)`.
pub(super) fn columns(ui: &mut Ui, count: usize, mut cell: impl FnMut(&mut Ui, usize)) {
    let width = (ui.available_width() - GAP * (count - 1) as f32) / count as f32;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        for i in 0..count {
            ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                cell(ui, i);
            });
        }
    });
}

/// A card drawn by [`even_row`]: its title and what it holds.
pub(super) type EvenCard<'a> = (&'a str, Box<dyn FnOnce(&mut Ui) + 'a>);

/// Cards side by side (a card with an empty title draws its own head), each as tall as the tallest of the row (as a grid
/// stretches its cells): the height the tallest took on the last frame is
/// given to all of them. Stacked one under the other when they would be
/// narrower than `min` points each.
pub(super) fn even_row(ui: &mut Ui, theme: &Theme, id: &str, min: f32, cards: Vec<EvenCard<'_>>) {
    let count = cards.len().max(1);
    if fit(ui, min, count) < count {
        for (title, body) in cards {
            if title.is_empty() {
                crate::gui::widgets::card_frame(ui, theme).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.vertical(body);
                });
            } else {
                card(ui, theme, title, body);
            }
        }
        return;
    }
    let key = ui.scope_id().with(("even_row", id));
    let target: f32 = ui.data(|d| d.get_temp(key)).unwrap_or(0.0);
    let mut tallest = 0.0_f32;
    let mut cards: Vec<Option<EvenCard<'_>>> = cards.into_iter().map(Some).collect();
    columns(ui, count, |ui, i| {
        let Some((title, body)) = cards.get_mut(i).and_then(Option::take) else {
            return;
        };
        crate::gui::widgets::card_frame(ui, theme).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(target);
            let natural = ui
                .vertical(|ui| {
                    if !title.is_empty() {
                        let kit = bevel_widgets::kit::Kit::for_ui(ui);
                        ui.label(
                            RichText::new(title)
                                .font(kit.strong_font(0.0))
                                .color(kit.text),
                        );
                        ui.add_space(8.0);
                    }
                    body(ui);
                })
                .response
                .rect
                .height();
            tallest = tallest.max(natural);
        });
    });
    if (tallest - target).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(key, tallest));
        ui.ctx().request_repaint();
    }
}

/// A table cell: its text and colour.
pub(super) type Cell = (String, Color32);

/// A table as on the mockups: muted headings over a hairline, rows of the
/// text size split by hairlines. `columns`: heading, share of the width,
/// right-aligned.
pub(super) fn table(
    ui: &mut Ui,
    theme: &Theme,
    columns: &[(&str, f32, bool)],
    rows: Vec<Vec<Cell>>,
    tips: Vec<Tip>,
) {
    rows_table(ui, theme, columns, rows, None, None, tips);
}

/// The same table, one column drawn as badges: `badges` names it and gives
/// each row's tone.
pub(super) fn badge_table(
    ui: &mut Ui,
    theme: &Theme,
    columns: &[(&str, f32, bool)],
    rows: Vec<Vec<Cell>>,
    badges: (usize, Vec<bevel_theme::Tone>),
    tips: Vec<Tip>,
) {
    rows_table(ui, theme, columns, rows, None, Some(badges), tips);
}

/// The same table, its rows clickable: the `selected` one stands out, its
/// first cell in semibold. Returns the row clicked.
pub(super) fn pick_table(
    ui: &mut Ui,
    theme: &Theme,
    columns: &[(&str, f32, bool)],
    rows: Vec<Vec<Cell>>,
    selected: usize,
    tips: Vec<Tip>,
) -> Option<usize> {
    rows_table(ui, theme, columns, rows, Some(selected), None, tips)
}

fn rows_table(
    ui: &mut Ui,
    theme: &Theme,
    columns: &[(&str, f32, bool)],
    rows: Vec<Vec<Cell>>,
    selected: Option<usize>,
    badges: Option<(usize, Vec<bevel_theme::Tone>)>,
    tips: Vec<Tip>,
) -> Option<usize> {
    let width = ui.available_width();
    let pad = 10.0;
    let mut clicked = None;
    // `pick`: whether the row is clickable, and whether it is the selected one.
    // `tip`: what the row says on hover, laid out (none: the cells say it all).
    // `badge`: the column drawn as a badge, and its tone.
    let row = |ui: &mut Ui,
               cells: Vec<Cell>,
               header: bool,
               pick: Option<bool>,
               tip: Option<Tip>,
               badge: Option<(usize, bevel_theme::Tone)>| {
        let height = if header { 30.0 } else { 34.0 };
        let sense = if pick.is_some() {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, mut response) = ui.allocate_exact_size(Vec2::new(width, height), sense);
        if let Some(tip) = tip {
            if pick.is_none() && response.hovered() {
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(4), theme.palette.raised);
            }
            response = response.rich(tip);
        }
        if let Some(chosen) = pick {
            let name = cells.first().map(|c| c.0.clone()).unwrap_or_default();
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::accesskit::Role::Button, true, chosen, &name)
            });
            if chosen {
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(4), theme.palette.selection);
            } else if response.hovered() {
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(4), theme.palette.raised);
            }
            if response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }
        let size = if header {
            theme.text_size - 1.0
        } else {
            theme.text_size
        };
        let mut x = rect.left();
        for (i, ((text, color), (_, share, right))) in cells.into_iter().zip(columns).enumerate() {
            let w = share * width;
            let cell = egui::Rect::from_x_y_ranges(x + pad..=x + w - pad, rect.y_range());
            if let Some((_, tone)) = badge.filter(|(column, _)| *column == i) {
                if !text.is_empty() {
                    let layout = if *right {
                        egui::Layout::right_to_left(egui::Align::Center)
                    } else {
                        egui::Layout::left_to_right(egui::Align::Center)
                    };
                    ui.scope_builder(egui::UiBuilder::new().max_rect(cell).layout(layout), |ui| {
                        ui.add(bevel_widgets::kit::Badge::new(&text, tone).strong())
                    });
                }
                x += w;
                continue;
            }
            let font = if i == 0 && pick == Some(true) {
                bevel_theme::fonts::semibold(size)
            } else {
                egui::FontId::proportional(size)
            };
            let galley = ui.painter().layout(text, font, color, f32::INFINITY);
            let at = if *right {
                egui::pos2(
                    cell.right() - galley.size().x,
                    rect.center().y - galley.size().y / 2.0,
                )
            } else {
                egui::pos2(cell.left(), rect.center().y - galley.size().y / 2.0)
            };
            ui.painter().with_clip_rect(cell).galley(at, galley, color);
            x += w;
        }
        (rect, response.clicked())
    };
    let spacing = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = 0.0;
    let headings = columns
        .iter()
        .map(|(name, _, _)| (name.to_string(), theme.palette.text_muted))
        .collect();
    let (rect, _) = row(ui, headings, true, None, None, None);
    ui.painter()
        .hairline_h(rect.x_range(), rect.bottom(), theme.palette.border);
    let count = rows.len();
    let mut tips = tips.into_iter();
    for (i, cells) in rows.into_iter().enumerate() {
        let pick = selected.map(|s| s == i);
        let badge = badges
            .as_ref()
            .and_then(|(column, tones)| Some((*column, *tones.get(i)?)));
        let (rect, hit) = row(ui, cells, false, pick, tips.next(), badge);
        if hit {
            clicked = Some(i);
        }
        if i + 1 < count {
            ui.painter()
                .hairline_h(rect.x_range(), rect.bottom(), theme.palette.border);
        }
    }
    ui.spacing_mut().item_spacing.y = spacing;
    clicked
}

/// How many columns of at least `min` points fit.
pub(super) fn fit(ui: &Ui, min: f32, most: usize) -> usize {
    (((ui.available_width() + GAP) / (min + GAP)).floor() as usize).clamp(1, most)
}

pub(super) fn hours(value: Option<f64>) -> String {
    match value {
        Some(h) if h >= 24.0 => days(h / 24.0, 1),
        Some(h) => tf("{n} h", &[("n", &format!("{h:.1}"))]),
        None => "—".into(),
    }
}

/// "3.5 d": `value` days with `decimals` decimals.
pub(super) fn days(value: f64, decimals: usize) -> String {
    tf("{n} d", &[("n", &format!("{value:.decimals$}"))])
}

/// "2.5 / week".
pub(super) fn per_week(value: f64) -> String {
    tf("{n} / week", &[("n", &format!("{value:.1}"))])
}

pub(super) fn percent(value: Option<f64>) -> String {
    value.map_or("—".into(), |v| format!("{:.1}%", v * 100.0))
}

/// A labelled horizontal bar: caption and value above, the bar below.
pub(super) fn meter(
    ui: &mut Ui,
    theme: &Theme,
    label: &str,
    value: &str,
    fraction: f32,
    color: Color32,
) {
    ui.spacing_mut().item_spacing.y = 5.0;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(theme.palette.text_secondary));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(semibold(value, theme.text_size));
        });
    });
    super::super::widgets::bar(ui, theme, fraction, color, 6.0);
    ui.add_space(6.0);
}

/// Which way a figure is good news.
#[derive(Clone, Copy)]
pub(super) enum Better {
    Lower,
    Higher,
    Neither,
}

/// How a figure compares with the previous window: shares (0..1) by points,
/// everything else by relative change.
#[derive(Clone, Copy)]
pub(super) enum Change {
    Relative,
    Points,
}

/// A figure's move since the previous window: "▲ 12%", colored by whether it is
/// good news, with the previous value for the tooltip.
pub(super) struct Trend {
    pub(super) text: String,
    pub(super) color: Color32,
    /// Now, before and the move, on hover.
    pub(super) tip: Tip,
}

/// The MRs that had pipeline data, of `s`'s.
pub(super) fn with_pipelines(s: &gitlab_tracker_stats::AggregatedStats) -> usize {
    (s.pipeline_data_coverage * s.total_mrs as f64).round() as usize
}

/// `samples`: the cases each window's figure stands on; below
/// [`super::super::delivery::MIN_SAMPLE`] on either side, the move is greyed: too few
/// to tell, as on the Delivery page.
pub(super) fn trend(
    theme: &Theme,
    current: Option<f64>,
    previous: Option<f64>,
    samples: (usize, usize),
    change: Change,
    better: Better,
    format: impl Fn(f64) -> String,
) -> Option<Trend> {
    let (current, previous) = (current?, previous?);
    let delta = match change {
        Change::Relative if previous.abs() < f64::EPSILON => return None,
        Change::Relative => (current - previous) / previous * 100.0,
        Change::Points => (current - previous) * 100.0,
    };
    let amount = match change {
        Change::Relative => format!("{:.0}%", delta.abs()),
        Change::Points => tf("{n} pt", &[("n", &format!("{:.1}", delta.abs()))]),
    };
    let steady = delta.abs() < 0.5;
    let up = delta > 0.0;
    let few = samples.0 < super::super::delivery::MIN_SAMPLE
        || samples.1 < super::super::delivery::MIN_SAMPLE;
    let color = match better {
        _ if steady || few => theme.palette.text_muted,
        Better::Neither => theme.palette.text_secondary,
        Better::Higher if up => theme.tones.green.fg,
        Better::Lower if !up => theme.tones.green.fg,
        _ => theme.tones.orange.fg,
    };
    let text = if steady {
        "≈".to_string()
    } else {
        format!("{} {amount}", if up { "▲" } else { "▼" })
    };
    let tip = Tip::new()
        .stat(Stat::new(tl("This period"), format(current)))
        .stat(Stat::new(tl("Previous period"), format(previous)))
        .stat(
            Stat::new(tl("Difference"), text.clone())
                .color(color)
                .strong(),
        )
        .note(if few && !steady {
            tl("Too few MRs on one side to tell.")
        } else {
            ""
        });
    Some(Trend { text, color, tip })
}

/// How much a severity weighs, to keep the worst of several signals.
pub(super) fn rank(severity: &AnomalySeverity) -> u8 {
    match severity {
        AnomalySeverity::Normal => 0,
        AnomalySeverity::Elevated => 1,
        AnomalySeverity::Warning => 2,
        AnomalySeverity::Critical => 3,
    }
}

/// The worst anomaly raised on a metric: the signals named `metric`, `metric_spike`…
pub(super) fn flagged<'a>(report: &'a StatReport, metric: &str) -> Option<&'a AnomalySeverity> {
    report
        .poisson
        .anomalies
        .iter()
        .filter(|s| s.is_anomalous() && s.metric.starts_with(metric))
        .map(|s| &s.severity)
        .max_by_key(|s| rank(s))
}

/// One row of [`figures()`].
pub(super) struct Figure<'a> {
    pub(super) caption: &'a str,
    pub(super) value: String,
    /// What the figure means, on hovering its caption.
    pub(super) hint: &'a str,
    pub(super) severity: Option<&'a AnomalySeverity>,
    pub(super) trend: Option<Trend>,
    /// Its line over the window, under the row.
    pub(super) spark: Option<crate::gui::board::Spark>,
}

impl<'a> Figure<'a> {
    pub(super) fn new(caption: &'a str, value: String, hint: &'a str) -> Self {
        Self {
            caption,
            value,
            hint,
            severity: None,
            trend: None,
            spark: None,
        }
    }

    pub(super) fn spark(mut self, spark: Option<crate::gui::board::Spark>) -> Self {
        self.spark = spark;
        self
    }

    pub(super) fn flag(mut self, severity: Option<&'a AnomalySeverity>) -> Self {
        self.severity = severity;
        self
    }

    pub(super) fn trend(mut self, trend: Option<Trend>) -> Self {
        self.trend = trend;
        self
    }
}

/// A list of figures: caption on the left, value pushed to the right edge, a hairline
/// between rows, so each value reads against its caption across the card's width.
/// A flagged figure gets its signal's badge and color; a trend sits left of its value.
pub(super) fn figures(ui: &mut Ui, theme: &Theme, rows: Vec<Figure<'_>>) {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (i, row) in rows.into_iter().enumerate() {
            if i > 0 {
                let x = ui.max_rect().x_range();
                let y = ui.cursor().top();
                ui.painter().hairline_h(x, y, theme.palette.border_soft);
            }
            let flag = row
                .severity
                .filter(|s| s.is_anomalous())
                .map(|s| severity(s, theme));
            ui.horizontal(|ui| {
                ui.set_height(30.0);
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(RichText::new(row.caption).color(theme.palette.text_secondary))
                    .on_hover_cursor(egui::CursorIcon::Help)
                    .rich(Tip::new().title(row.caption).text(row.hint));
                if let Some((label, tone)) = flag {
                    badge(ui, theme, label, tone);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let color = flag.map_or(theme.palette.text, |(_, tone)| tone.fg);
                    ui.label(semibold(&row.value, theme.text_size).color(color));
                    if let Some(trend) = row.trend {
                        ui.label(
                            RichText::new(trend.text)
                                .size(theme.text_size - 1.5)
                                .color(trend.color),
                        )
                        .rich(trend.tip);
                    }
                });
            });
            if let Some(spark) = &row.spark {
                spark_band(ui, theme, spark, row.caption);
                ui.add_space(6.0);
            }
        }
    });
}

/// `spark` across the available width, at the height of a card's line.
pub(super) fn spark_band(ui: &mut Ui, theme: &Theme, spark: &crate::gui::board::Spark, id: &str) {
    let (band, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), crate::gui::board::SPARK_HEIGHT - 8.0),
        Sense::hover(),
    );
    crate::gui::board::paint_spark(ui, theme, band, spark, id);
}

/// One row of a bar list: label on the left, bar in the middle, value on the right.
pub(super) fn bar_row(
    ui: &mut Ui,
    theme: &Theme,
    label: &str,
    fraction: f32,
    color: Color32,
    value: &str,
) -> egui::Response {
    ui.horizontal(|ui| {
        ui.set_height(22.0);
        let label_width = (ui.available_width() * 0.36).clamp(120.0, 260.0);
        ui.allocate_ui_with_layout(
            Vec2::new(label_width, 22.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                // Keeps the column's width whatever the label's: the bars of a list line up.
                ui.set_min_width(label_width);
                ui.add(
                    egui::Label::new(RichText::new(label).color(theme.palette.text_secondary))
                        .truncate(),
                );
            },
        );
        let value_width = 90.0;
        let bar_width = (ui.available_width() - value_width - 12.0).max(40.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(bar_width, 10.0), Sense::hover());
        ui.painter()
            .rect_filled(rect, CornerRadius::same(5), theme.palette.content);
        let mut filled = rect;
        filled.set_width(rect.width() * fraction.clamp(0.0, 1.0));
        if filled.width() > 0.5 {
            ui.painter()
                .rect_filled(filled, CornerRadius::same(5), color);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(mono(value, theme.text_size - 1.0));
        });
    })
    .response
}

/// The top `limit` entries of a map, largest value first.
pub(super) fn top(
    map: &std::collections::HashMap<String, f64>,
    limit: usize,
) -> Vec<(String, f64)> {
    let mut entries: Vec<_> = map.iter().map(|(k, v)| (k.clone(), *v)).collect();
    entries.sort_by(|a, b| b.1.total_cmp(&a.1));
    entries.truncate(limit);
    entries
}

pub(super) fn bar_list(
    ui: &mut Ui,
    theme: &Theme,
    title: &str,
    entries: &[(String, f64)],
    color: Color32,
    format: impl Fn(f64) -> String,
) {
    card(ui, theme, title, |ui| {
        if entries.is_empty() {
            ui.label(muted(theme, tl("Not enough data yet.")));
            return;
        }
        let max = entries
            .iter()
            .map(|e| e.1)
            .fold(0.0, f64::max)
            .max(f64::EPSILON);
        for (label, value) in entries {
            let fraction = (*value / max) as f32;
            let value = format(*value);
            bar_row(ui, theme, label, fraction, color, &value).rich(
                Tip::new()
                    .title(label)
                    .stat(Stat::new(title, value).square(color)),
            );
        }
    });
}

// ── Overview ─────────────────────────────────────────────────────────────────

/// What a KPI tile draws at its bottom, under its line.
#[derive(Clone, Copy)]
pub(super) enum Foot<'a> {
    /// The line's legend: the median solid, the P90 dashed.
    Tail,
    /// A short note.
    Note(&'a str),
}

/// [`super::super::widgets::kpi`] with the figure's trend on the label's line,
/// its confidence interval under the value, its caption in its colour and, at
/// the bottom, its line over the window and what reads it.
/// `interval`, `spark` and `foot`: `None` when no tile of the row has one,
/// `Some(None)` to keep the room of one so the tiles of a row keep the same
/// height.
#[allow(clippy::too_many_arguments)]
pub(super) fn kpi(
    ui: &mut Ui,
    theme: &Theme,
    label: &str,
    value: &str,
    interval: Option<Option<&str>>,
    (caption, caption_color): (&str, Color32),
    trend: Option<&Trend>,
    spark: Option<Option<&crate::gui::board::Spark>>,
    foot: Option<Option<Foot<'_>>>,
) {
    crate::gui::widgets::card_frame(ui, theme)
        .inner_margin(Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            // The trend first, from the right: the label truncates in what is left.
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(trend) = trend {
                        ui.label(
                            RichText::new(&trend.text)
                                .size(theme.text_size - 1.5)
                                .color(trend.color),
                        )
                        .rich(trend.tip.clone());
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(
                            egui::Label::new(muted(theme, label))
                                .truncate()
                                .show_tooltip_when_elided(false),
                        )
                        .rich(Tip::new().title(label).text(kpi_hint(label)));
                    });
                });
            });
            ui.label(semibold(value, 24.0).color(theme.palette.text));
            let small = |text: &str, color: Color32| {
                egui::Label::new(RichText::new(text).size(theme.text_size - 1.5).color(color))
                    .truncate()
                    .show_tooltip_when_elided(false)
            };
            if let Some(interval) = interval {
                // One line whether or not there is one: the row keeps its height.
                ui.add(small(interval.unwrap_or(" "), theme.palette.text_secondary))
                    .rich(Tip::new().title(tl("95% confidence interval")).text(tl(
                        "Of the median, by bootstrap on the sample: the wider, the fewer MRs it stands on.",
                    )));
            }
            // One line, so the tiles of a row keep the same height.
            ui.add(small(caption, caption_color)).tip(caption);
            if let Some(spark) = spark {
                let (band, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), crate::gui::board::SPARK_HEIGHT - 8.0),
                    Sense::hover(),
                );
                if let Some(spark) = spark {
                    crate::gui::board::paint_spark(ui, theme, band, spark, label);
                }
            }
            if let Some(foot) = foot {
                // A band of one height, whatever it holds: the row's tiles line up.
                let (band, hovered) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 14.0), Sense::hover());
                if let Some(Foot::Note(note)) = foot {
                    hovered.tip(note);
                }
                let font = egui::FontId::proportional(theme.text_size - 2.5);
                let muted = theme.palette.text_muted;
                let painter = ui.painter();
                let y = band.center().y;
                match foot {
                    Some(Foot::Tail) => {
                        let mut x = band.left();
                        for (color, dashed, text) in [
                            (theme.palette.accent, false, tl("median")),
                            (theme.tones.purple.fg, true, tl("P90 (tail)")),
                        ] {
                            swatch(painter, egui::pos2(x, y), color, dashed);
                            let galley = painter.layout_no_wrap(text.to_string(), font.clone(), muted);
                            let width = galley.size().x;
                            painter.galley(egui::pos2(x + 18.0, y - galley.size().y / 2.0), galley, muted);
                            x += 18.0 + width + 12.0;
                        }
                    }
                    Some(Foot::Note(note)) => {
                        // One line, cut with an ellipsis: the whole note on hover.
                        let mut job =
                            egui::text::LayoutJob::simple_singleline(note.to_string(), font, muted);
                        job.wrap.max_width = band.width();
                        job.wrap.max_rows = 1;
                        job.wrap.break_anywhere = true;
                        job.wrap.overflow_character = Some('…');
                        let galley = painter.layout_job(job);
                        painter.galley(egui::pos2(band.left(), y - galley.size().y / 2.0), galley, muted);
                    }
                    None => {}
                }
            }
        });
}

/// A legend's sample of a line from `at` (its left end): solid, or dashed.
pub(super) fn swatch(painter: &egui::Painter, at: egui::Pos2, color: Color32, dashed: bool) {
    let end = egui::pos2(at.x + 14.0, at.y);
    if dashed {
        painter.extend(egui::Shape::dashed_line(
            &[at, end],
            egui::Stroke::new(1.5, color),
            4.0,
            3.0,
        ));
    } else {
        painter.line_segment([at, end], egui::Stroke::new(2.0, color));
    }
}

/// "95% CI 2.2 – 3.8 d": both ends in the unit of the higher.
pub(super) fn interval(ci: Option<[f64; 2]>) -> Option<String> {
    let [low, high] = ci?;
    let (low, high) = if high >= 24.0 {
        (format!("{:.1}", low / 24.0), days(high / 24.0, 1))
    } else {
        (
            format!("{low:.1}"),
            tf("{n} h", &[("n", &format!("{high:.1}"))]),
        )
    };
    Some(tf(
        "95% CI {low} – {high}",
        &[("low", &low), ("high", &high)],
    ))
}

/// What a tile measures, on hovering its name; empty when the name says it.
pub(super) fn kpi_hint(label: &str) -> &'static str {
    if label == tl("Median time to merge") {
        tl("From the opening to the merge: the whole cycle. An MR opened as a draft when the work starts has its development in it.")
    } else if label == tl("Ready → merge") {
        tl("From up for review to the merge: out of draft for an MR opened as a draft, else its first review request. The time to merge without the development. MRs recorded before this was known are not in it.")
    } else {
        ""
    }
}
