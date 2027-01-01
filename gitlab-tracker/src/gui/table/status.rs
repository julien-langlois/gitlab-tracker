//! The status strip under the toolbar: counts by status, legend, next-step chips.

use super::*;

/// The MRs of the list by status at a glance: a bar, a segment per status as
/// wide as its share; its button unfolds the legend with the counts (the rows'
/// badges name the statuses already). A click on either shows that status alone
/// (again: all of them).
pub(super) fn status_bar(g: &mut GuiApp, ui: &mut Ui) {
    let counts = g.app.status_counts();
    let total: usize = counts.iter().map(|(_, n)| n).sum();
    if total == 0 {
        return;
    }
    let theme = g.theme;
    let picked = g.app.status_pick;
    let mut clicked = None;
    let mut unfold = false;
    egui::Frame::new()
        .inner_margin(Margin {
            left: 16,
            right: 16,
            top: 8,
            bottom: 4,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // The bar.
            const HEIGHT: f32 = 8.0;
            const GAP: f32 = 3.0;
            let (line, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), Sense::hover());
            let button = legend_button(ui, &theme, line, g.status_legend);
            unfold = button.clicked();
            let bar = line.with_max_x(button.rect.left() - 10.0);
            let usable = bar.width() - GAP * (counts.len() - 1) as f32;
            let mut x = bar.left();
            for &(kind, n) in &counts {
                let width = usable * n as f32 / total as f32;
                let segment = Rect::from_min_size(
                    egui::pos2(x, bar.center().y - HEIGHT / 2.0),
                    Vec2::new(width, HEIGHT),
                );
                x += width + GAP;
                let swatch = tones::status_swatch(kind, &theme);
                let response = ui.interact(
                    segment.expand2(Vec2::new(GAP / 2.0, 4.0)),
                    ui.scope_id().with(("status segment", kind)),
                    Sense::click(),
                );
                let on = picked == Some(kind);
                let color = if picked.is_some() && !on {
                    swatch.gamma_multiply(0.25)
                } else if response.hovered() {
                    swatch.gamma_multiply(1.15)
                } else {
                    swatch
                };
                let radius = CornerRadius::same((HEIGHT / 2.0) as u8);
                ui.painter().rect_filled(segment, radius, color);
                if on {
                    ui.painter().rect_stroke(
                        segment.expand(2.0),
                        CornerRadius::same((HEIGHT / 2.0 + 2.0) as u8),
                        Stroke::new(1.5, theme.palette.text),
                        egui::StrokeKind::Middle,
                    );
                }
                if status_hint(response, kind, n, total, on).clicked() {
                    clicked = Some(kind);
                }
            }
            if g.status_legend {
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                    for &(kind, n) in &counts {
                        let on = picked == Some(kind);
                        let dim = picked.is_some() && !on;
                        let response = legend_item(ui, &theme, kind, n, on, dim);
                        if status_hint(response, kind, n, total, on).clicked() {
                            clicked = Some(kind);
                        }
                    }
                });
            }
        });
    if unfold {
        g.status_legend = !g.status_legend;
    }
    if let Some(kind) = clicked {
        let pick = (picked != Some(kind)).then_some(kind);
        g.pending.push(Action::SetStatusPick(pick));
    }
}

/// The button at the end of the bar's line: shows or folds its legend.
fn legend_button(ui: &mut Ui, theme: &Theme, line: Rect, open: bool) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(
        tl("Statuses").to_string(),
        fonts::medium(theme.text_size - 1.5),
        theme.palette.text_secondary,
    );
    let width = galley.size().x + 32.0;
    let rect = Rect::from_min_max(egui::pos2(line.right() - width, line.top()), line.max);
    let name = tl(if open {
        "Hide the count of each status"
    } else {
        "Show the count of each status"
    });
    let response = ui
        .interact(
            rect,
            ui.scope_id().with("status legend button"),
            Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let p = &theme.palette;
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(theme.radii.medium), p.raised);
    }
    ui.painter().galley(
        egui::pos2(rect.left() + 8.0, rect.center().y - galley.size().y / 2.0),
        galley,
        p.text_secondary,
    );
    let chevron = Rect::from_center_size(
        egui::pos2(rect.right() - 13.0, rect.center().y),
        Vec2::splat(12.0),
    );
    let icon = if open {
        Icon::ChevronUp
    } else {
        Icon::ChevronDown
    };
    icons::paint(ui.painter(), chevron, icon, p.text_muted);
    super::super::widgets::focus_ring(ui, theme, &response, theme.radii.medium);
    response.tip(name)
}

/// A status of the legend under the bar: its dot, name and count, filled when
/// it is the filter in use, dimmed when another one is ([`bevel_widgets::kit::LegendChip`]).
pub(super) fn legend_item(
    ui: &mut Ui,
    theme: &Theme,
    kind: crate::status::StatusKind,
    count: usize,
    on: bool,
    dim: bool,
) -> egui::Response {
    let count = count.to_string();
    ui.add(
        bevel_widgets::kit::LegendChip::new(
            tl(kind.name()),
            &count,
            tones::status_tone(kind, theme),
        )
        .dot_color(tones::status_swatch(kind, theme))
        .selected(on)
        .dimmed(dim),
    )
}

/// The tone of a next-step bucket: mine in orange, the rest by stage.
pub fn bucket_tone(bucket: crate::next_step::Bucket, tones: &bevel_theme::Tones) -> Tone {
    use crate::next_step::Bucket;
    match bucket {
        Bucket::OnMe => tones.orange,
        Bucket::OnAuthor => tones.amber,
        Bucket::OnReviewers => tones.purple,
        Bucket::ToMerge => tones.teal,
        Bucket::ToDeploy => tones.blue,
        Bucket::Done => tones.green,
        Bucket::Unknown => tones.gray,
    }
}

/// Who the tracked MRs wait on, a chip per bucket with its count: a click lists
/// that bucket alone (again: all of them).
pub(super) fn next_chips(g: &mut GuiApp, ui: &mut Ui) {
    use crate::next_step::Bucket;
    if g.app.mrs.is_empty() {
        return;
    }
    let theme = g.theme;
    let app = &g.app;
    let steps = g
        .memo
        .next_steps
        .get(&app.project_id, (), || crate::next_step::all(app));
    let current = g.app.focus.as_ref().map(|f| f.key.clone());
    let mut clicked = None;
    egui::Frame::new()
        .inner_margin(Margin {
            left: 16,
            right: 16,
            top: 0,
            bottom: 6,
        })
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                for bucket in Bucket::ALL {
                    let n = steps.values().filter(|s| s.bucket() == bucket).count();
                    if bucket == Bucket::Unknown || bucket == Bucket::ToMerge && n == 0 {
                        continue;
                    }
                    let on = current.as_deref() == Some(bucket.key());
                    let tone = bucket_tone(bucket, &theme.tones);
                    let response = pill(
                        ui,
                        &theme,
                        bucket.label(),
                        n,
                        tone,
                        on,
                        current.is_some() && !on,
                    );
                    if response
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .tip(tl(if on {
                            "Click to show them all"
                        } else {
                            "Click to show only these"
                        }))
                        .clicked()
                    {
                        clicked = Some((bucket, on));
                    }
                }
            });
        });
    match clicked {
        Some((_, true)) => g.next_focus = Some(None),
        Some((bucket, false)) => g.focus_on(bucket.key(), bucket.label()),
        None => {}
    }
}

/// A rounded chip with a dot, a name and a count; filled when `on`
/// ([`bevel_widgets::kit::LegendChip`], outlined, the count in the tone).
pub(super) fn pill(
    ui: &mut Ui,
    _theme: &Theme,
    name: &str,
    count: usize,
    tone: Tone,
    on: bool,
    dim: bool,
) -> egui::Response {
    let count = count.to_string();
    ui.add(
        bevel_widgets::kit::LegendChip::new(name, &count, tone)
            .selected(on)
            .dimmed(dim)
            .outlined()
            .count_in_tone(),
    )
}

/// "Conflict · 1 MR (14 %)" and what a click does, on a segment or a legend item.
pub(super) fn status_hint(
    response: egui::Response,
    kind: crate::status::StatusKind,
    count: usize,
    total: usize,
    on: bool,
) -> egui::Response {
    let share = (count as f32 * 100.0 / total as f32).round();
    let hint = format!(
        "{} · {} ({share} %)\n{}",
        tl(kind.name()),
        tn(count as u64, "{n} MR", "{n} MRs"),
        tl(if on {
            "Click to show them all"
        } else {
            "Click to show only these"
        }),
    );
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .tip(hint)
}
