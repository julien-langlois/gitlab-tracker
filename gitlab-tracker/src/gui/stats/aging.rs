//! The Flow tab's two charts of the MRs in flight: the age of each open MR
//! against how long the merged ones took, and how many MRs sat in each stage
//! day by day.

use super::*;
use egui::{pos2, Align2, FontId, Pos2, Rect, Stroke};
use gitlab_tracker_stats::{FlowPoint, WorkCalendar};

/// An open MR, as the aging chart places it.
pub(super) struct Open {
    /// Its id (`!` + id is its reference).
    pub id: String,
    pub title: String,
    /// Still a draft: the left column, else up for review.
    pub draft: bool,
    /// Hours since its opening (working hours with a calendar).
    pub age: f64,
}

/// The open MRs of `app`, aged at `now` (in working hours with `calendar`).
pub(super) fn open_mrs(
    app: &crate::app::App,
    calendar: Option<&WorkCalendar>,
    now: chrono::DateTime<chrono::Utc>,
) -> Vec<Open> {
    app.mrs
        .iter()
        .filter(|mr| mr.state == crate::models::GitlabMrState::Opened)
        .filter_map(|mr| {
            let opened = mr
                .created_at
                .as_deref()?
                .parse::<chrono::DateTime<chrono::Utc>>()
                .ok()?;
            let age = match calendar {
                Some(calendar) => calendar.hours_between(opened, now),
                None => (now - opened).num_seconds().max(0) as f64 / 3600.0,
            };
            Some(Open {
                id: mr.id.clone(),
                title: mr.title.clone(),
                draft: mr.mergeability == crate::models::MergeabilityStatus::Draft,
                age,
            })
        })
        .collect()
}

/// Where an open MR stands against the merged ones.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Past {
    /// Under P85.
    No,
    /// Past P85, under P95.
    P85,
    /// Past P95.
    P95,
}

pub(super) fn past(age: f64, p85: Option<f64>, p95: Option<f64>) -> Past {
    if p95.is_some_and(|p| age > p) {
        Past::P95
    } else if p85.is_some_and(|p| age > p) {
        Past::P85
    } else {
        Past::No
    }
}

/// A round top for an axis of days: 2, 4, 8, 12, 16, 24, 32… days.
pub(super) fn nice_days(days: f64) -> f64 {
    [
        1.0, 2.0, 4.0, 6.0, 8.0, 12.0, 16.0, 24.0, 32.0, 48.0, 64.0, 96.0, 128.0,
    ]
    .into_iter()
    .find(|top| *top >= days)
    .unwrap_or_else(|| (days / 64.0).ceil() * 64.0)
}

/// The aging chart: each open MR a dot, in its stage's column, as high as
/// its age, against the P50, P85 and P95 of the merged MRs' time to merge.
/// Returns the MR whose dot was clicked.
pub(super) fn aging(
    ui: &mut Ui,
    theme: &Theme,
    report: &StatReport,
    open: &[Open],
) -> Option<String> {
    let a = &report.aggregated;
    let (p50, p85, p95) = (
        a.cycle_time_median_hours,
        a.cycle_time_p85_hours,
        a.cycle_time_p95_hours,
    );
    let mut picked = None;
    card(ui, theme, tl("Aging of the open MRs"), |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        caption(
            ui,
            theme,
            tl("Each dot is an open MR, by its stage and its age. The lines are how long the merged MRs of the window took: an MR above P85 is already slower than 85% of them. Click a dot to open the MR."),
        );
        if open.is_empty() {
            ui.label(muted(theme, tl("No open MR.")));
            return;
        }
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 270.0), Sense::hover());
        let font = FontId::proportional(theme.text_size - 2.0);
        let painter = ui.painter().clone();
        let oldest = open.iter().map(|o| o.age).fold(0.0, f64::max);
        let top_days = nice_days(oldest.max(p95.unwrap_or(0.0) * 1.15).max(1.0) / 24.0 * 1.05);
        let plot = Rect::from_min_max(
            pos2(rect.left() + 40.0, rect.top() + 20.0),
            pos2(rect.right() - 20.0, rect.top() + 240.0),
        );
        let y_of = |hours: f64| plot.bottom() - (hours / 24.0 / top_days) as f32 * plot.height();
        // The axis: 0, half, top.
        for days in [0.0, top_days / 2.0, top_days] {
            painter.text(
                pos2(rect.left(), y_of(days * 24.0)),
                Align2::LEFT_CENTER,
                super::figures::days(days, 0),
                font.clone(),
                theme.palette.text_muted,
            );
        }
        painter.hairline_h(plot.x_range(), plot.bottom(), theme.palette.border);
        // The lines of the merged MRs, each named above it, or below it when the
        // name of a line just above would cover it (P85 and P95 close together).
        let mut lines: Vec<(f32, String, Color32)> = [
            (p50, "P50", theme.tones.green.fg),
            (p85, "P85", theme.tones.amber.fg),
            (p95, "P95", theme.tones.red.fg),
        ]
        .into_iter()
        .filter_map(|(value, name, color)| {
            value.map(|v| (y_of(v), format!("{name} · {}", hours(Some(v))), color))
        })
        .collect();
        lines.sort_by(|a, b| a.0.total_cmp(&b.0));
        let height = font.size + 2.0;
        let slots = label_slots(&lines.iter().map(|l| l.0).collect::<Vec<_>>(), height);
        for ((y, text, color), (top, above)) in lines.into_iter().zip(slots) {
            painter.extend(egui::Shape::dashed_line(
                &[pos2(plot.left(), y), pos2(plot.right(), y)],
                Stroke::new(1.0, color),
                5.0,
                4.0,
            ));
            let (anchor, align) = if above {
                (top + height, Align2::RIGHT_BOTTOM)
            } else {
                (top, Align2::RIGHT_TOP)
            };
            painter.text(pos2(plot.right(), anchor), align, text, font.clone(), color);
        }
        // Two columns: draft, up for review.
        let middle = plot.center().x;
        painter.hairline_v(middle, plot.y_range(), theme.palette.border_soft);
        let mut oldest_id: Option<&str> = None;
        if let Some(o) = open.iter().max_by(|x, y| x.age.total_cmp(&y.age)) {
            oldest_id = Some(&o.id);
        }
        let mut dots: Vec<Rect> = Vec::new();
        let mut labels: Vec<(Pos2, String, f64)> = Vec::new();
        for (draft, left, right, name) in [
            (true, plot.left(), middle, tl("Draft")),
            (false, middle, plot.right(), tl("Up for review")),
        ] {
            let mut column: Vec<&Open> = open.iter().filter(|o| o.draft == draft).collect();
            column.sort_by(|x, y| x.age.total_cmp(&y.age));
            painter.text(
                pos2((left + right) / 2.0, rect.bottom() - 8.0),
                Align2::CENTER_CENTER,
                format!("{name} · {}", column.len()),
                FontId::proportional(theme.text_size - 1.0),
                theme.palette.text_secondary,
            );
            // The dots spread over the column, youngest first; room on the
            // right for the last one's name.
            let (from, to) = (left + 40.0, right - 80.0);
            let step = if column.len() > 1 {
                ((to - from) / (column.len() - 1) as f32).min(50.0)
            } else {
                0.0
            };
            for (k, o) in column.iter().enumerate() {
                let at = pos2(from + step * k as f32, y_of(o.age).max(plot.top()));
                let status = past(o.age, p85, p95);
                let (color, radius) = match status {
                    Past::No => (theme.tones.blue.fg, 6.0),
                    Past::P85 => (theme.tones.orange.fg, 7.0),
                    Past::P95 => (theme.tones.red.fg, 7.0),
                };
                painter.circle_filled(at, radius, color);
                dots.push(Rect::from_center_size(at, Vec2::splat(2.0 * radius)));
                if status != Past::No {
                    let label = if Some(o.id.as_str()) == oldest_id {
                        format!("!{} · {}", o.id, hours(Some(o.age)))
                    } else {
                        format!("!{}", o.id)
                    };
                    labels.push((at, label, o.age));
                }
                let hit = Rect::from_center_size(at, Vec2::splat(18.0));
                let response = ui
                    .interact(hit, ui.scope_id().with(("aging", &o.id)), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, format!("!{}", o.id))
                });
                // Its stage and how late it is, then its age against the lines.
                let tip = Tip::new().mr(&o.id, &o.title);
                let tip = if draft {
                    tip.chip(tc("state", "Draft"), theme.tones.purple)
                } else {
                    tip.chip(tl("Up for review"), theme.tones.blue)
                };
                let mut tip = match status {
                    Past::No => tip,
                    Past::P85 => tip.chip(tl("Past P85"), theme.tones.orange),
                    Past::P95 => tip.chip(tl("Past P95"), theme.tones.red),
                }
                .stat(
                    Stat::new(tl("Open for"), hours(Some(o.age)))
                        .dot(color)
                        .strong(),
                );
                for (line, value, name, tone) in [
                    (Past::P85, p85, "P85", theme.tones.orange),
                    (Past::P95, p95, "P95", theme.tones.red),
                ] {
                    if let Some(value) = value.filter(|_| status >= line) {
                        tip = tip.stat(Stat::new(name, hours(Some(value))).dash(tone.fg));
                    }
                }
                let response = response.rich_at_pointer(tip.hint(tl("Open the MR")));
                if response.clicked() {
                    picked = Some(o.id.clone());
                }
            }
        }
        // The names of the late MRs, oldest first, each where it hides
        // neither another name nor a dot.
        labels.sort_by(|x, y| y.2.total_cmp(&x.2));
        let mut placed: Vec<Rect> = Vec::new();
        for (at, label, _) in labels {
            let galley = painter.layout_no_wrap(label, font.clone(), theme.palette.text);
            let spot = Rect::from_min_size(
                pos2(at.x + 10.0, at.y - 4.0 - galley.size().y),
                galley.size(),
            );
            let clear = |r: &Rect| !r.expand(1.0).intersects(spot);
            if placed.iter().all(clear) && dots.iter().all(clear) && spot.right() <= rect.right() {
                painter.galley(spot.min, galley, theme.palette.text);
                placed.push(spot);
            }
        }
        let p85_count = open
            .iter()
            .filter(|o| past(o.age, p85, p95) == Past::P85)
            .count();
        let p95_count = open
            .iter()
            .filter(|o| past(o.age, p85, p95) == Past::P95)
            .count();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            let small =
                |text: String, color| RichText::new(text).size(theme.text_size - 1.0).color(color);
            ui.label(small(
                tf("● {n} past P85", &[("n", &p85_count.to_string())]),
                theme.tones.orange.fg,
            ));
            ui.label(small(
                tf("● {n} past P95", &[("n", &p95_count.to_string())]),
                theme.tones.red.fg,
            ));
            if let Some(o) = open.iter().max_by(|x, y| x.age.total_cmp(&y.age)) {
                let where_ = if o.draft {
                    tl("The oldest is still a draft.")
                } else {
                    tl("The oldest waits in review, not in draft.")
                };
                ui.label(small(where_.to_string(), theme.palette.text_muted));
            }
        });
    });
    picked
}

/// The cumulative flow: MRs in draft, up for review and merged since the
/// window's start, stacked, day by day.
pub(super) fn cumulative_flow(ui: &mut Ui, theme: &Theme, points: &[FlowPoint]) {
    card(ui, theme, tl("Cumulative flow"), |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        caption(
            ui,
            theme,
            tl("How many MRs sit in each stage, day by day. A band that widens is a stage that piles up; parallel bands are a steady flow. Rebuilt from the opened, ready and merged dates already recorded."),
        );
        if points.len() < 2 {
            ui.label(muted(theme, tl("Not enough data yet.")));
            return;
        }
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 210.0), Sense::hover());
        let most = points
            .iter()
            .map(|p| p.draft + p.review + p.merged)
            .max()
            .unwrap_or(0)
            .max(1) as f32;
        // Headroom above, as on the mockup.
        let scale = rect.height() * 0.85 / most;
        let x_of = |k: usize| rect.left() + rect.width() * k as f32 / (points.len() - 1) as f32;
        let level = |k: usize, upto: usize| -> f32 {
            let p = &points[k];
            let total = [p.merged, p.review, p.draft][..upto].iter().sum::<usize>();
            rect.bottom() - total as f32 * scale
        };
        let draft = theme.tones.purple.fg;
        let review = theme.tones.blue.fg;
        let merged = theme.tones.green.fg.gamma_multiply(0.75);
        // Each stage's top edge, a smooth curve through the daily counts that
        // never overshoots them (monotone cubic), sampled every few points.
        let steps = ((rect.width() / 3.0).ceil() as usize).max(points.len());
        let xs: Vec<f32> = (0..=steps)
            .map(|i| rect.left() + rect.width() * i as f32 / steps as f32)
            .collect();
        let edge = |upto: usize| -> Vec<f32> {
            if upto == 0 {
                return vec![rect.bottom(); xs.len()];
            }
            let ys: Vec<f32> = (0..points.len()).map(|k| level(k, upto)).collect();
            let curve = monotone(&ys);
            xs.iter()
                .map(|x| {
                    let t = (x - rect.left()) / rect.width() * (points.len() - 1) as f32;
                    curve(t)
                })
                .collect()
        };
        let edges: Vec<Vec<f32>> = (0..=3).map(edge).collect();
        for (upto, color) in [(1, merged), (2, review), (3, draft)] {
            let (low, high) = (&edges[upto - 1], &edges[upto]);
            let mut mesh = egui::Mesh::default();
            for (i, x) in xs.iter().enumerate() {
                mesh.colored_vertex(pos2(*x, low[i]), color);
                mesh.colored_vertex(pos2(*x, high[i]), color);
            }
            for i in 0..xs.len() as u32 - 1 {
                let (a, b, c, d) = (2 * i, 2 * i + 1, 2 * i + 2, 2 * i + 3);
                mesh.add_triangle(a, b, c);
                mesh.add_triangle(b, d, c);
            }
            ui.painter().add(egui::Shape::mesh(mesh));
            // A mesh has no anti-aliasing: a thin line of the same colour along
            // the top edge, which the tessellator feathers, smooths it.
            let line: Vec<Pos2> = xs.iter().zip(high).map(|(x, y)| pos2(*x, *y)).collect();
            ui.painter()
                .add(egui::Shape::line(line, Stroke::new(1.0, color)));
        }
        // The day under the pointer.
        if let Some(pointer) = response.hover_pos() {
            let k = (((pointer.x - rect.left()) / rect.width()) * (points.len() - 1) as f32)
                .round()
                .clamp(0.0, (points.len() - 1) as f32) as usize;
            let x = x_of(k);
            ui.painter()
                .hairline_v(x, rect.y_range(), theme.palette.text_muted);
            let p = &points[k];
            response.rich_at_pointer(
                Tip::new()
                    .title(point_day(p))
                    .bar([
                        (p.draft as f64, draft),
                        (p.review as f64, review),
                        (p.merged as f64, merged),
                    ])
                    .stat(Stat::new(tc("state", "Draft"), p.draft.to_string()).square(draft))
                    .stat(Stat::new(tl("Up for review"), p.review.to_string()).square(review))
                    .stat(Stat::new(tl("Merged"), p.merged.to_string()).square(merged))
                    .stat(Stat::new(tl("Still open"), (p.draft + p.review).to_string()).strong()),
            );
        }
        // Five dates under it.
        ui.horizontal(|ui| {
            let width = ui.available_width();
            let (band, _) = ui.allocate_exact_size(Vec2::new(width, 14.0), Sense::hover());
            for i in 0..5 {
                let k = i * (points.len() - 1) / 4;
                let align = match i {
                    0 => Align2::LEFT_CENTER,
                    4 => Align2::RIGHT_CENTER,
                    _ => Align2::CENTER_CENTER,
                };
                ui.painter().text(
                    pos2(x_of(k), band.center().y),
                    align,
                    point_day(&points[k]),
                    FontId::proportional(theme.text_size - 2.0),
                    theme.palette.text_muted,
                );
            }
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            for (color, name) in [
                (draft, tl("Draft")),
                (review, tl("Up for review")),
                (merged, tl("Merged")),
            ] {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (square, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                    ui.painter()
                        .rect_filled(square, CornerRadius::same(2), color);
                    ui.label(RichText::new(name).size(theme.text_size - 1.0));
                });
            }
            if let Some(text) = review_moved(points) {
                ui.label(
                    RichText::new(text)
                        .size(theme.text_size - 1.0)
                        .color(theme.palette.text_muted),
                );
            }
        });
    });
}

/// A monotone cubic (Fritsch–Carlson) through `ys` at 0, 1, 2…: smooth, and
/// never above or below the two values it joins, so a flat stretch stays flat.
fn monotone(ys: &[f32]) -> impl Fn(f32) -> f32 + '_ {
    let n = ys.len();
    let delta: Vec<f32> = ys.windows(2).map(|w| w[1] - w[0]).collect();
    let mut m = vec![0.0f32; n];
    if n > 1 {
        m[0] = delta[0];
        m[n - 1] = delta[n - 2];
    }
    for k in 1..n.saturating_sub(1) {
        let (a, b) = (delta[k - 1], delta[k]);
        m[k] = if a * b <= 0.0 {
            0.0
        } else {
            2.0 * a * b / (a + b)
        };
    }
    for (k, d) in delta.iter().enumerate() {
        if *d == 0.0 {
            m[k] = 0.0;
            m[k + 1] = 0.0;
        }
    }
    move |t: f32| {
        if n < 2 {
            return ys.first().copied().unwrap_or_default();
        }
        let t = t.clamp(0.0, (n - 1) as f32);
        let k = (t.floor() as usize).min(n - 2);
        let s = t - k as f32;
        let (s2, s3) = (s * s, s * s * s);
        (2.0 * s3 - 3.0 * s2 + 1.0) * ys[k]
            + (s3 - 2.0 * s2 + s) * m[k]
            + (-2.0 * s3 + 3.0 * s2) * ys[k + 1]
            + (s3 - s2) * m[k + 1]
    }
}

fn point_day(p: &FlowPoint) -> String {
    super::sparks::local(&p.at)
        .map(super::sparks::day)
        .unwrap_or_default()
}

/// How the review stage moved over the last two thirds of the window, when
/// it doubled or halved: "· Up for review doubled since 29/11 (5 → 10)."
fn review_moved(points: &[FlowPoint]) -> Option<String> {
    let from = &points[points.len() / 3];
    let to = points.last()?;
    let (a, b) = (from.review, to.review);
    let text = if a > 0 && b >= 2 * a {
        "· Up for review doubled since {date} ({from} → {to})."
    } else if b > 0 && a >= 2 * b {
        "· Up for review halved since {date} ({from} → {to})."
    } else {
        "· Up for review: {from} on {date}, {to} now."
    };
    Some(tf(
        text,
        &[
            ("date", &point_day(from)),
            ("from", &a.to_string()),
            ("to", &b.to_string()),
        ],
    ))
}

/// A middle-half bar: the P25–P75 of a group on a track, its median a dot.
pub(super) fn spread_bar(
    ui: &mut Ui,
    theme: &Theme,
    width: f32,
    top: f64,
    s: &gitlab_tracker_stats::Spread,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 16.0), Sense::hover());
    let track = Rect::from_center_size(rect.center(), Vec2::new(rect.width(), 10.0));
    let x_of =
        |hours: f64| track.left() + (hours / 24.0 / top).clamp(0.0, 1.0) as f32 * track.width();
    let painter = ui.painter();
    painter.rect_filled(track, CornerRadius::same(5), theme.palette.raised);
    let few = s.count < gitlab_tracker_stats::spread::MIN_INTERVAL_SAMPLE;
    if !few {
        let bar = Rect::from_x_y_ranges(
            x_of(s.p25)..=x_of(s.p75).max(x_of(s.p25) + 10.0),
            track.y_range(),
        );
        painter.rect_filled(bar, CornerRadius::same(5), theme.tones.blue.fg);
    }
    let dot: Pos2 = pos2(x_of(s.median).max(track.left() + 8.0), track.center().y);
    let color = if few {
        theme.palette.text_muted
    } else {
        theme.palette.text
    };
    painter.circle_filled(dot, 8.0, color);
    response
}

/// Where to name horizontal lines at `ys` (top to bottom): each name, `height` tall,
/// above its line, or below it when a name already placed would be covered; a line
/// crowded on both sides takes the first free place under the names above it. The top
/// of each name, and whether it is above its line.
fn label_slots(ys: &[f32], height: f32) -> Vec<(f32, bool)> {
    const GAP: f32 = 3.0;
    let mut taken: Vec<egui::Rangef> = Vec::new();
    let mut out = Vec::with_capacity(ys.len());
    for &y in ys {
        let free = |r: egui::Rangef, taken: &[egui::Rangef]| taken.iter().all(|t| !t.intersects(r));
        let above = egui::Rangef::new(y - GAP - height, y - GAP);
        let (slot, is_above) = if free(above, &taken) {
            (above, true)
        } else {
            let mut top = y + GAP;
            while !free(egui::Rangef::new(top, top + height), &taken) {
                top = taken.iter().map(|t| t.max).fold(top, f32::max) + 1.0;
            }
            (egui::Rangef::new(top, top + height), false)
        };
        taken.push(slot);
        out.push((slot.min, is_above));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_close_lines_do_not_cover_each_other() {
        let height = 12.0;
        let overlap = |a: (f32, bool), b: (f32, bool)| a.0 < b.0 + height && b.0 < a.0 + height;
        // Far apart: both above their line.
        let far = label_slots(&[100.0, 200.0], height);
        assert!(far.iter().all(|s| s.1));
        // P95 and P85 four points apart: the second goes below its line.
        let close = label_slots(&[100.0, 104.0], height);
        assert_eq!((close[0].1, close[1].1), (true, false));
        assert!(!overlap(close[0], close[1]));
        // Three lines crowded together: no two names meet.
        let crowded = label_slots(&[100.0, 102.0, 104.0], height);
        for i in 0..3 {
            for j in i + 1..3 {
                assert!(!overlap(crowded[i], crowded[j]), "{crowded:?}");
            }
        }
    }

    #[test]
    fn an_open_mr_is_late_past_p85_and_very_late_past_p95() {
        assert_eq!(past(10.0, Some(20.0), Some(40.0)), Past::No);
        assert_eq!(past(30.0, Some(20.0), Some(40.0)), Past::P85);
        assert_eq!(past(50.0, Some(20.0), Some(40.0)), Past::P95);
        assert_eq!(past(50.0, None, None), Past::No);
    }

    #[test]
    fn the_smoothed_flow_passes_through_each_day_and_never_overshoots() {
        let ys = [10.0, 10.0, 10.0, 6.0, 6.0, 2.0];
        let curve = monotone(&ys);
        for (k, y) in ys.iter().enumerate() {
            assert!((curve(k as f32) - y).abs() < 1e-4);
        }
        for i in 0..=50 {
            let t = i as f32 / 10.0;
            let (k, s) = ((t.floor() as usize).min(4), t);
            let (lo, hi) = (ys[k].min(ys[k + 1]), ys[k].max(ys[k + 1]));
            let y = curve(s);
            assert!(y >= lo - 1e-4 && y <= hi + 1e-4, "t={t} y={y}");
        }
        // A flat stretch stays flat.
        assert!((curve(0.5) - 10.0).abs() < 1e-4);
    }

    #[test]
    fn the_axis_tops_at_a_round_number_of_days() {
        assert_eq!(nice_days(0.5), 1.0);
        assert_eq!(nice_days(13.2), 16.0);
        assert_eq!(nice_days(200.0), 256.0);
    }

    #[test]
    fn the_review_stage_says_when_it_doubled() {
        let point = |review| FlowPoint {
            at: "2026-12-01T12:00:00Z".into(),
            draft: 0,
            review,
            merged: 0,
        };
        let points: Vec<FlowPoint> = [2, 3, 5, 7, 9, 10].into_iter().map(point).collect();
        let text = review_moved(&points).expect("a sentence");
        assert!(
            text.contains("doubled") && text.contains("(5 → 10)"),
            "{text}"
        );
    }
}
