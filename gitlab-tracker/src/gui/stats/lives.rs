//! The Overview's two cards on the MRs' lives: where the time of an MR goes
//! (in draft, up for review), and what each period adds to the backlog.

use super::*;
use crate::gui::board::Spark;
use gitlab_tracker_stats::series::review_share;
use gitlab_tracker_stats::{SeriesStep, StatSeries};

/// The text that reads on `fill`: the theme's text or its ground, whichever
/// stands out more.
pub(super) fn ink_on(theme: &Theme, fill: Color32) -> Color32 {
    let lum = |c: Color32| {
        let f = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
    };
    let contrast = |a: Color32, b: Color32| {
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    };
    let (text, ground) = (theme.palette.text, theme.palette.content);
    if contrast(text, fill) >= contrast(ground, fill) {
        text
    } else {
        ground
    }
}

/// A caption under a card's title: small, muted, wrapped.
pub(super) fn caption(ui: &mut Ui, theme: &Theme, text: &str) {
    ui.add(
        egui::Label::new(
            RichText::new(text)
                .size(theme.text_size - 1.0)
                .color(theme.palette.text_muted),
        )
        .wrap(),
    );
}

/// A small figure: its name muted above, its value large.
pub(super) fn small_figure(ui: &mut Ui, theme: &Theme, name: &str, value: &str) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(
            RichText::new(name)
                .size(theme.text_size - 1.0)
                .color(theme.palette.text_muted),
        );
        ui.label(semibold(value, 18.0).color(theme.palette.text));
    });
}

/// The body of the card "Where the time goes": its median life split into draft and up for
/// review → merge, the two medians, how many were opened ready, and the
/// review's share period by period.
pub(super) fn where_the_time_goes(ui: &mut Ui, theme: &Theme, report: &StatReport) {
    let a = &report.aggregated;
    {
        ui.spacing_mut().item_spacing.y = 8.0;
        caption(
            ui,
            theme,
            tl("Median MR life split in two: in draft (the work) and up for review → merge (the wait and the review)."),
        );
        let Some(share) = review_share(a.draft_median_hours, a.ready_to_merge_median_hours) else {
            ui.label(muted(theme, tl("Not enough data yet.")));
            return;
        };
        split_bar(ui, theme, share);
        columns(ui, 3, |ui, i| match i {
            0 => small_figure(
                ui,
                theme,
                tl("Draft (median)"),
                &hours(a.draft_median_hours),
            ),
            1 => small_figure(
                ui,
                theme,
                tl("In review (median)"),
                &hours(a.ready_to_merge_median_hours),
            ),
            _ => small_figure(
                ui,
                theme,
                tl("Opened ready"),
                &format!("{} / {}", a.opened_ready, a.draft_sample_size),
            ),
        });
        if let Some(series) = report.series.as_ref().filter(|s| s.periods.len() >= 2) {
            share_line(ui, theme, series);
        }
    }
}

/// The life as one bar: draft on the left, up for review on the right, each
/// with its share written in when it has the room.
fn split_bar(ui: &mut Ui, theme: &Theme, review: f64) {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::hover());
    let split = rect.left() + rect.width() * (1.0 - review as f32);
    let draft_fill = theme.tones.purple.fg;
    let review_fill = theme.palette.accent;
    let r = 6;
    let left = egui::Rect::from_min_max(rect.min, egui::pos2(split, rect.bottom()));
    let right = egui::Rect::from_min_max(egui::pos2(split, rect.top()), rect.max);
    let painter = ui.painter();
    if left.width() > 0.5 {
        let radius = CornerRadius {
            nw: r,
            sw: r,
            ne: if right.width() > 0.5 { 0 } else { r },
            se: if right.width() > 0.5 { 0 } else { r },
        };
        painter.rect_filled(left, radius, draft_fill);
    }
    if right.width() > 0.5 {
        let radius = CornerRadius {
            ne: r,
            se: r,
            nw: if left.width() > 0.5 { 0 } else { r },
            sw: if left.width() > 0.5 { 0 } else { r },
        };
        painter.rect_filled(right, radius, review_fill);
    }
    let font = bevel_theme::fonts::semibold(theme.text_size - 1.0);
    let draft_share = format!("{:.0}%", (1.0 - review) * 100.0);
    let review_share = format!("{:.0}%", review * 100.0);
    for (part, fill, name, share) in [
        (left, draft_fill, tl("Draft"), &draft_share),
        (
            right,
            review_fill,
            tl("Up for review → merge"),
            &review_share,
        ),
    ] {
        let ink = ink_on(theme, fill);
        // The whole name when it fits, else the share alone, else nothing.
        for text in [format!("{name} {share}"), share.clone()] {
            let galley = painter.layout_no_wrap(text, font.clone(), ink);
            if galley.size().x + 20.0 <= part.width() {
                let at = egui::pos2(part.left() + 10.0, part.center().y - galley.size().y / 2.0);
                painter.galley(at, galley, ink);
                break;
            }
        }
    }
    response.rich(
        Tip::new()
            .bar([(1.0 - review, draft_fill), (review, review_fill)])
            .stat(Stat::new(tc("state", "Draft"), draft_share).square(draft_fill))
            .stat(Stat::new(tl("Up for review → merge"), review_share).square(review_fill)),
    );
}

/// The review's share of the life, period by period, and how it moved.
fn share_line(ui: &mut Ui, theme: &Theme, series: &StatSeries) {
    let points: Vec<Option<f64>> = series.periods.iter().map(|p| p.review_share()).collect();
    let known: Vec<f64> = points.iter().flatten().copied().collect();
    let (Some(first), Some(last)) = (known.first(), known.last()) else {
        return;
    };
    let Some(Spark {
        first: start,
        last: end,
        ..
    }) = sparks(theme, Some(series)).throughput
    else {
        return;
    };
    let spark = Spark {
        tips: series
            .periods
            .iter()
            .map(|p| {
                let tip = Tip::new().title(period_range(p));
                match p.review_share() {
                    Some(share) => tip.stat(
                        Stat::new(tl("Review share"), format!("{:.0}%", share * 100.0))
                            .dot(theme.palette.accent),
                    ),
                    None => tip.note(tl("No MR merged")),
                }
            })
            .collect(),
        points: points.iter().map(|p| p.map(|v| v * 100.0)).collect(),
        first: start,
        last: end,
        color: theme.palette.accent,
        tail: None,
    };
    let (band, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 60.0), Sense::hover());
    crate::gui::board::paint_spark(ui, theme, band, &spark, "review_share");
    let moved = (last - first) * 100.0;
    let how = if moved.abs() < 2.0 {
        tl("steady")
    } else if moved > 0.0 {
        tl("MRs wait longer once ready")
    } else {
        tl("MRs get through sooner once ready")
    };
    let text = tf(
        "review share {from} → {to}: {how}",
        &[
            ("from", &format!("{:.0}%", first * 100.0)),
            ("to", &format!("{:.0}%", last * 100.0)),
            ("how", how),
        ],
    );
    // Between the line's two dates, under it.
    let font = egui::FontId::proportional(theme.text_size - 3.0);
    let mut job = egui::text::LayoutJob::simple_singleline(text, font, theme.palette.text_muted);
    job.wrap.max_width = (band.width() - 120.0).max(40.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    job.halign = egui::Align::Center;
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(
        egui::pos2(band.center().x, band.bottom() - 5.0 - galley.size().y / 2.0),
        galley,
        theme.palette.text_muted,
    );
}

/// The body of the card "Net flow", what each period added to the backlog: MRs opened minus MRs merged or
/// closed, as bars above (it grew) or below (it shrank) the line.
pub(super) fn net_flow(ui: &mut Ui, theme: &Theme, report: &StatReport) {
    {
        ui.spacing_mut().item_spacing.y = 8.0;
        let Some(series) = report.series.as_ref().filter(|s| !s.periods.is_empty()) else {
            caption(ui, theme, net_caption(SeriesStep::Week));
            ui.label(muted(theme, tl("Not enough data yet.")));
            return;
        };
        caption(ui, theme, net_caption(series.step));
        let flows: Vec<i64> = series.periods.iter().map(|p| p.net_flow()).collect();
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 150.0), Sense::hover());
        let plot = egui::Rect::from_min_max(
            egui::pos2(rect.left(), rect.top() + 20.0),
            egui::pos2(rect.right(), rect.bottom() - 34.0),
        );
        let zero = plot.center().y;
        ui.painter()
            .hairline_h(rect.x_range(), zero, theme.palette.border);
        let most = flows.iter().map(|f| f.abs()).max().unwrap_or(0).max(1) as f32;
        let reach = plot.height() / 2.0;
        let slot = rect.width() / flows.len() as f32;
        let width = (slot * 0.6).min(56.0);
        let font = egui::FontId::proportional(theme.text_size - 1.0);
        let small = egui::FontId::proportional(theme.text_size - 2.0);
        for (i, (period, flow)) in series.periods.iter().zip(&flows).enumerate() {
            let center = rect.left() + slot * (i as f32 + 0.5);
            let height = *flow as f32 / most * reach;
            let (top, bottom) = if *flow >= 0 {
                (zero - height, zero)
            } else {
                (zero, zero - height)
            };
            let bar = egui::Rect::from_min_max(
                egui::pos2(center - width / 2.0, top),
                egui::pos2(center + width / 2.0, bottom),
            );
            let color = if *flow > 0 {
                theme.tones.orange.fg
            } else {
                theme.palette.accent
            };
            if bar.height() > 0.5 {
                ui.painter().rect_filled(bar, CornerRadius::same(3), color);
            }
            let label = signed(*flow);
            let (at, align) = if *flow >= 0 {
                (
                    egui::pos2(center, bar.top() - 4.0),
                    egui::Align2::CENTER_BOTTOM,
                )
            } else {
                (
                    egui::pos2(center, bar.bottom() + 4.0),
                    egui::Align2::CENTER_TOP,
                )
            };
            ui.painter()
                .text(at, align, label, font.clone(), theme.palette.text);
            ui.painter().text(
                egui::pos2(center, rect.bottom() - 8.0),
                egui::Align2::CENTER_CENTER,
                period_name(series.step, period),
                small.clone(),
                theme.palette.text_muted,
            );
            let column = egui::Rect::from_x_y_ranges(
                (center - slot / 2.0)..=(center + slot / 2.0),
                rect.y_range(),
            );
            ui.interact(column, ui.scope_id().with(("net_flow", i)), Sense::hover())
                .rich_at_pointer(
                    Tip::new()
                        .title(period_range(period))
                        .stat(Stat::new(tc("count", "Opened"), period.opened.to_string()))
                        .stat(Stat::new(tl("Merged"), period.merged.to_string()))
                        .stat(Stat::new(tl("Closed"), period.closed.to_string()))
                        .stat(
                            Stat::new(tl("Net flow"), signed(*flow))
                                .square(color)
                                .strong(),
                        )
                        .note(if *flow > 0 {
                            tl("More MRs came in than went out: the backlog grew.")
                        } else if *flow < 0 {
                            tl("More MRs went out than came in: the backlog shrank.")
                        } else {
                            ""
                        }),
                );
        }
        let total: i64 = flows.iter().sum();
        ui.horizontal(|ui| {
            ui.label(muted(theme, tl("Over the window")));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (text, color) = match total {
                    0 => (
                        tl("No change in the backlog").to_string(),
                        theme.palette.text,
                    ),
                    n if n > 0 => (
                        tn(
                            n as u64,
                            "+{n} MR in the backlog",
                            "+{n} MRs in the backlog",
                        ),
                        theme.tones.orange.fg,
                    ),
                    n => (
                        tn(
                            n.unsigned_abs(),
                            "−{n} MR in the backlog",
                            "−{n} MRs in the backlog",
                        ),
                        theme.palette.accent,
                    ),
                };
                ui.label(semibold(text, theme.text_size).color(color));
            });
        });
    }
}

fn net_caption(step: SeriesStep) -> &'static str {
    match step {
        SeriesStep::Week => tl(
            "MRs opened minus MRs merged or closed, each week. Above the line the backlog grows, below it shrinks.",
        ),
        SeriesStep::Month => tl(
            "MRs opened minus MRs merged or closed, each month. Above the line the backlog grows, below it shrinks.",
        ),
    }
}

/// "+3", "−2", "0".
pub(super) fn signed(n: i64) -> String {
    match n {
        0 => "0".into(),
        n if n > 0 => format!("+{n}"),
        n => format!("−{}", n.unsigned_abs()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flow_reads_with_its_sign() {
        assert_eq!(signed(3), "+3");
        assert_eq!(signed(-2), "−2");
        assert_eq!(signed(0), "0");
    }

    #[test]
    fn text_on_a_bar_takes_the_ink_that_stands_out() {
        for theme in [Theme::dark(), Theme::light()] {
            let on_white = ink_on(&theme, Color32::WHITE);
            let on_black = ink_on(&theme, Color32::BLACK);
            assert_ne!(on_white, on_black);
        }
    }
}
