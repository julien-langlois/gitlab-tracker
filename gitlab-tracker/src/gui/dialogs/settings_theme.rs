//! Settings › Interface › Theme: a card per theme with a small window drawn in
//! its colors, and one to follow the desktop's appearance; then the well-known
//! schemes (`bevel-schemes`), grouped by appearance, on smaller cards.

use super::*;
use crate::gui::themes::{ThemeChoice, ThemeId};
use crate::gui::tip::Tip;
use bevel_widgets::kit::paint::Crisp as _;
use egui::{Pos2, StrokeKind};

/// Height of the small window drawn on each card.
const PREVIEW_HEIGHT: f32 = 84.0;
/// Room between two cards.
const GAP: f32 = 12.0;
/// Height of the small window on a scheme's card.
const MINI_HEIGHT: f32 = 46.0;
/// Scheme cards on a line.
const PER_LINE: usize = 4;
/// Room between two scheme cards.
const MINI_GAP: f32 = 10.0;

/// The theme cards, the whole row's width; a click applies at once.
pub(super) fn cards(g: &mut GuiApp, ui: &mut Ui) {
    let theme = g.theme;
    let system = g.system_appearance.mode(&g.ctx);
    let choices = [
        ThemeChoice::Fixed(ThemeId::TrackerDark),
        ThemeChoice::Fixed(ThemeId::TrackerLight),
        ThemeChoice::System,
    ];
    let width = ((ui.available_width() - GAP * 2.0) / 3.0).floor();
    let size = Vec2::new(width, 10.0 + PREVIEW_HEIGHT + 10.0 + 18.0 + 16.0 + 10.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        for choice in choices {
            let on = g.theme_choice == choice;
            if card(ui, &theme, choice, system, on, size).clicked() && !on {
                g.set_theme_choice(choice);
            }
        }
    });
    for (heading, mode) in [
        (tl("Dark schemes"), bevel_theme::Mode::Dark),
        (tl("Light schemes"), bevel_theme::Mode::Light),
    ] {
        ui.add_space(14.0);
        ui.label(
            RichText::new(heading)
                .size(theme.text_size - 1.0)
                .strong()
                .color(theme.palette.text_secondary),
        );
        ui.add_space(6.0);
        let ids: Vec<ThemeId> = ThemeId::schemes().filter(|id| id.mode() == mode).collect();
        let width =
            ((ui.available_width() - MINI_GAP * (PER_LINE - 1) as f32) / PER_LINE as f32).floor();
        let size = Vec2::new(width, 8.0 + MINI_HEIGHT + 8.0 + 18.0 + 8.0);
        for line in ids.chunks(PER_LINE) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = MINI_GAP;
                for &id in line {
                    let choice = ThemeChoice::Fixed(id);
                    let on = g.theme_choice == choice;
                    if scheme_card(ui, &theme, id, on, size).clicked() && !on {
                        g.set_theme_choice(choice);
                    }
                }
            });
            ui.add_space(MINI_GAP);
        }
    }
}

/// A theme's name, as offered.
fn name(choice: ThemeChoice) -> &'static str {
    match choice {
        ThemeChoice::Fixed(id) => id.name(),
        ThemeChoice::System => tl("Same as the system"),
    }
}

/// A scheme's card: its small window, the radio and its name.
fn scheme_card(ui: &mut Ui, theme: &Theme, id: ThemeId, on: bool, size: Vec2) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, id.name()));
    if ui.is_rect_visible(rect) {
        let p = &theme.palette;
        let painter = ui.painter();
        let radius = CornerRadius::same(theme.radii.large);
        if on {
            painter.rect(
                rect,
                radius,
                p.selection,
                Stroke::new(1.5, p.accent),
                StrokeKind::Inside,
            );
        } else if response.hovered() {
            painter.crisp_frame(rect, radius, p.raised, p.text_muted);
        } else {
            painter.crisp_frame(rect, radius, p.panel, p.border);
        }
        let inner = rect.shrink(8.0);
        let preview = Rect::from_min_size(inner.min, Vec2::new(inner.width(), MINI_HEIGHT));
        paint_mini(painter, preview, &id.theme());
        let line_y = preview.bottom() + 8.0 + 9.0;
        let dot = Pos2::new(inner.left() + 7.0, line_y);
        painter.circle_stroke(
            dot,
            6.0,
            Stroke::new(1.5, if on { p.accent } else { p.text_muted }),
        );
        if on {
            painter.circle_filled(dot, 3.5, p.accent);
        }
        let left = dot.x + 12.0;
        let mut job = egui::text::LayoutJob::simple_singleline(
            id.name().to_string(),
            bevel_theme::fonts::semibold(theme.text_size - 1.0),
            p.text,
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width((inner.right() - left).max(20.0));
        let galley = painter.layout_job(job);
        painter.galley(
            Pos2::new(left, line_y - galley.size().y / 2.0),
            galley,
            p.text,
        );
        super::super::widgets::focus_ring(ui, theme, &response, theme.radii.large);
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .rich(
            Tip::new()
                .title(id.name())
                .note(tl("Adjusted so every text and badge reads at WCAG AA."))
                .hint(tl("Click to use it")),
        )
}

/// A smaller window in `theme`'s colors: title bar, a row with three badges,
/// a muted row with the accent.
fn paint_mini(painter: &egui::Painter, rect: Rect, theme: &Theme) {
    let p = &theme.palette;
    let t = &theme.tones;
    let radius = CornerRadius::same(theme.radii.medium);
    painter.crisp_frame(rect, radius, p.content, p.border);
    let body = rect.shrink(1.0);
    let bar = Rect::from_min_size(body.min, Vec2::new(body.width(), 9.0));
    let top = CornerRadius {
        nw: theme.radii.medium,
        ne: theme.radii.medium,
        sw: 0,
        se: 0,
    };
    painter.rect_filled(bar, top, p.chrome);
    let pill = |x: f32, y: f32, w: f32, h: f32, color: Color32| {
        painter.rect_filled(
            Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h)),
            CornerRadius::same(2),
            color,
        );
    };
    let (left, right) = (body.left() + 7.0, body.right() - 7.0);
    let y = bar.bottom() + 9.0;
    pill(left, y, (right - left) * 0.45, 4.0, p.text);
    for (i, badge) in [t.green.fg, t.amber.fg, t.red.fg].into_iter().enumerate() {
        pill(right - 10.0 - i as f32 * 13.0, y - 1.0, 10.0, 6.0, badge);
    }
    let y = y + 13.0;
    pill(left, y, (right - left) * 0.35, 4.0, p.text_muted);
    pill(right - 22.0, y - 0.5, 22.0, 5.0, p.accent);
}

/// The muted line under the name: the default, or what the desktop is now.
fn tag(choice: ThemeChoice, system: Option<bevel_theme::Mode>) -> &'static str {
    match (choice, system) {
        (ThemeChoice::Fixed(id), _) if id == ThemeId::default() => tl("Default"),
        (ThemeChoice::Fixed(_), _) => "",
        (ThemeChoice::System, Some(bevel_theme::Mode::Dark)) => tl("Dark now"),
        (ThemeChoice::System, Some(bevel_theme::Mode::Light)) => tl("Light now"),
        (ThemeChoice::System, None) => tl("Not known here"),
    }
}

fn card(
    ui: &mut Ui,
    theme: &Theme,
    choice: ThemeChoice,
    system: Option<bevel_theme::Mode>,
    on: bool,
    size: Vec2,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name(choice))
    });
    if ui.is_rect_visible(rect) {
        paint_card(ui, theme, rect, &response, choice, system, on);
    }
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    match (choice, system) {
        (ThemeChoice::System, None) => response.rich(
            Tip::new()
                .title(tl("Same as the system"))
                .note(tl(
                    "Your desktop doesn't say whether it is dark or light: the window stays dark.",
                ))
                .hint(tl("Click to follow it once it says")),
        ),
        (ThemeChoice::System, Some(_)) => response.rich(
            Tip::new()
                .title(tl("Same as the system"))
                .note(tl("Dark or light as the desktop is, and as it changes."))
                .hint(tl("Click to follow it")),
        ),
        _ => response,
    }
}

fn paint_card(
    ui: &Ui,
    theme: &Theme,
    rect: Rect,
    response: &egui::Response,
    choice: ThemeChoice,
    system: Option<bevel_theme::Mode>,
    on: bool,
) {
    let p = &theme.palette;
    let painter = ui.painter();
    let radius = CornerRadius::same(theme.radii.large);
    if on {
        painter.rect(
            rect,
            radius,
            p.selection,
            Stroke::new(1.5, p.accent),
            StrokeKind::Inside,
        );
    } else if response.hovered() {
        painter.crisp_frame(rect, radius, p.raised, p.text_muted);
    } else {
        painter.crisp_frame(rect, radius, p.panel, p.border);
    }
    let inner = rect.shrink(10.0);
    let preview = Rect::from_min_size(inner.min, Vec2::new(inner.width(), PREVIEW_HEIGHT));
    match choice {
        ThemeChoice::Fixed(id) => paint_preview(painter, preview, &id.theme()),
        ThemeChoice::System => {
            // Half the window dark, half light.
            let (left, right) = preview.split_left_right_at_fraction(0.5);
            paint_preview(
                &painter.with_clip_rect(left),
                preview,
                &ThemeId::TrackerDark.theme(),
            );
            paint_preview(
                &painter.with_clip_rect(right),
                preview,
                &ThemeId::TrackerLight.theme(),
            );
            painter.hairline_v(preview.center().x, preview.y_range(), p.border);
        }
    }
    // The radio and the name, the tag under the name.
    let line_y = preview.bottom() + 10.0 + 9.0;
    let dot = Pos2::new(inner.left() + 8.0, line_y);
    let ring = if on { p.accent } else { p.text_muted };
    painter.circle_stroke(dot, 7.0, Stroke::new(1.5, ring));
    if on {
        painter.circle_filled(dot, 4.0, p.accent);
    }
    let name_left = dot.x + 14.0;
    let room = (inner.right() - name_left).max(20.0);
    let one_line = |text: &str, font: egui::FontId, color: Color32| {
        let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
        job.wrap = egui::text::TextWrapping::truncate_at_width(room);
        painter.layout_job(job)
    };
    let name = one_line(
        name(choice),
        bevel_theme::fonts::semibold(theme.text_size),
        p.text,
    );
    let name_top = line_y - name.size().y / 2.0;
    let name_bottom = name_top + name.size().y;
    painter.galley(Pos2::new(name_left, name_top), name, p.text);
    let tag = one_line(
        tag(choice, system),
        egui::FontId::proportional(theme.text_size - 2.0),
        p.text_muted,
    );
    painter.galley(Pos2::new(name_left, name_bottom + 1.0), tag, p.text_muted);
    super::super::widgets::focus_ring(ui, theme, response, theme.radii.large);
}

/// A small window in `theme`'s colors: title bar, rail, a few rows with their
/// badges, the second one selected.
fn paint_preview(painter: &egui::Painter, rect: Rect, theme: &Theme) {
    let p = &theme.palette;
    let t = &theme.tones;
    let radius = CornerRadius::same(theme.radii.medium);
    painter.crisp_frame(rect, radius, p.content, p.border);
    let body = rect.shrink(1.0);
    let bar = Rect::from_min_size(body.min, Vec2::new(body.width(), 14.0));
    painter.rect_filled(
        bar,
        CornerRadius {
            nw: theme.radii.medium,
            ne: theme.radii.medium,
            sw: 0,
            se: 0,
        },
        p.chrome,
    );
    let pill = |x: f32, y: f32, w: f32, h: f32, color: Color32| {
        painter.rect_filled(
            Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h)),
            CornerRadius::same(2),
            color,
        );
    };
    pill(
        bar.left() + 8.0,
        bar.center().y - 2.0,
        30.0,
        4.0,
        p.text_muted,
    );
    painter.circle_filled(Pos2::new(bar.right() - 10.0, bar.center().y), 3.0, p.accent);
    let rail = Rect::from_min_max(
        Pos2::new(body.left(), bar.bottom()),
        Pos2::new(body.left() + 18.0, body.bottom()),
    );
    painter.rect_filled(
        rail,
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: theme.radii.medium,
            se: 0,
        },
        p.rail,
    );
    pill(
        rail.left() + 4.0,
        rail.top() + 6.0,
        10.0,
        10.0,
        p.rail_active,
    );
    for i in 0..3 {
        pill(
            rail.left() + 5.0,
            rail.top() + 22.0 + i as f32 * 12.0,
            8.0,
            6.0,
            p.text_muted,
        );
    }
    let left = rail.right() + 8.0;
    let right = body.right() - 8.0;
    let rows = [
        (0.62, p.text, t.green.fg),
        (0.48, p.text, t.purple.fg),
        (0.55, p.text_muted, t.amber.fg),
        (0.40, p.text_muted, t.red.fg),
    ];
    for (i, (share, ink, badge)) in rows.into_iter().enumerate() {
        let y = bar.bottom() + 8.0 + i as f32 * 15.0;
        if i == 1 {
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(left - 4.0, y - 4.0),
                    Pos2::new(right + 4.0, y + 9.0),
                ),
                CornerRadius::same(3),
                p.selection,
            );
        }
        pill(left, y, (right - left - 34.0) * share, 5.0, ink);
        pill(right - 24.0, y - 1.0, 24.0, 7.0, badge);
    }
}
