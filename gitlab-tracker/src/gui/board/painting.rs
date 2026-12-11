//! Painted text, tags, MR pills, chips, stacked bars, legends, rows.

use super::*;
use bevel_widgets::kit;

/// `text` on one line, cut with an ellipsis to `max_width`.
pub fn one_line(ui: &Ui, text: &str, font: FontId, color: Color32, max_width: f32) -> Arc<Galley> {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_owned(),
        egui::TextFormat::simple(font, color),
    );
    job.wrap = egui::text::TextWrapping {
        max_width: max_width.max(0.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    ui.painter().layout_job(job)
}

/// The top at which to paint a one-line `galley` so that its capitals sit
/// centred on `center_y`. Centring the galley's box puts the letters a little
/// high, the box keeping room for the descenders under them.
pub fn optical_top(galley: &Galley, center_y: f32) -> f32 {
    let baseline = galley
        .rows
        .first()
        .and_then(|row| row.glyphs.first().map(|g| row.pos.y + g.pos.y));
    match baseline {
        // The capitals are about 0.73 of the font's size (Inter): their
        // middle is half of that above the baseline.
        Some(baseline) => {
            let size = galley
                .job
                .sections
                .first()
                .map_or(0.0, |s| s.format.font_id.size);
            center_y - (baseline - 0.365 * size)
        }
        None => center_y - galley.size().y / 2.0,
    }
}

/// Paints `text` cut to `max_width`, anchored at `pos` by `align`; its width.
pub fn paint_text(
    ui: &Ui,
    pos: egui::Pos2,
    align: Align2,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> f32 {
    let galley = one_line(ui, text, font, color, max_width);
    let size = galley.size();
    let rect = align.anchor_size(pos, size);
    let width = size.x;
    ui.painter().galley(rect.min, galley, color);
    width
}

/// A small rounded tag of `text` in `tone`, painted at `pos` (its left, its
/// vertical center); its width. Monospace for MR ids.
pub fn paint_tag(
    ui: &Ui,
    theme: &Theme,
    pos: egui::Pos2,
    text: &str,
    tone: Tone,
    mono: bool,
) -> f32 {
    paint_tag_within(ui, theme, pos, text, tone, mono, f32::INFINITY)
}

/// [`paint_tag`] no wider than `max_width`: its text cut short.
pub fn paint_tag_within(
    ui: &Ui,
    theme: &Theme,
    pos: egui::Pos2,
    text: &str,
    tone: Tone,
    mono: bool,
    max_width: f32,
) -> f32 {
    let font = if mono {
        FontId::monospace(theme.text_size - 2.0)
    } else {
        fonts::medium(theme.text_size - 2.5)
    };
    let galley = one_line(ui, text, font, tone.fg, (max_width - 12.0).max(10.0));
    let size = Vec2::new(galley.size().x + 12.0, 20.0);
    let rect = Rect::from_min_size(egui::pos2(pos.x, pos.y - size.y / 2.0), size);
    ui.painter()
        .rect_filled(rect, CornerRadius::same(theme.radii.small), tone.bg);
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, tone.fg);
    size.x
}

/// The tone of an MR id pill: the raised ground, the text color.
pub fn id_tone(theme: &Theme) -> Tone {
    Tone {
        bg: theme.palette.raised,
        fg: theme.palette.text,
    }
}

/// An MR id as a clickable pill, `!123`; with `title` on hover.
pub fn mr_pill(ui: &mut Ui, theme: &Theme, id: &str, title: &str) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(
        format!("!{id}"),
        FontId::monospace(theme.text_size - 2.0),
        theme.palette.text,
    );
    let size = Vec2::new(galley.size().x + 12.0, 20.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let border = if response.hovered() {
        theme.palette.text_muted
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().crisp_frame(
        rect,
        CornerRadius::same(theme.radii.small),
        theme.palette.raised,
        border,
    );
    ui.painter().galley(
        rect.center() - galley.size() / 2.0,
        galley,
        theme.palette.text,
    );
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    response.rich(Tip::new().mr(id, title))
}

/// A chip of `text` in `tone`, the size of the table's chips ([`kit::Badge`]).
pub fn chip(ui: &mut Ui, _theme: &Theme, text: &str, tone: Tone) -> egui::Response {
    ui.add(kit::Badge::new(text, tone))
}

/// A bar split in `parts` (value, color), each segment as wide as its share
/// ([`kit::StackedBar`]); the empty track when every value is zero. `gap`
/// zero: the segments touch, else one device pixel apart.
pub fn stacked_bar(ui: &mut Ui, _theme: &Theme, parts: &[(f32, Color32)], height: f32, gap: f32) {
    let bar = kit::StackedBar::new(parts).height(height);
    ui.add(if gap > 0.0 { bar } else { bar.no_gap() });
}

/// [`stacked_bar`] in a given rect.
pub fn put_stacked_bar(ui: &mut Ui, theme: &Theme, rect: Rect, parts: &[(f32, Color32)], gap: f32) {
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        stacked_bar(ui, theme, parts, rect.height(), gap);
    });
}

/// A line of colored dots and their captions ([`kit::LegendItem`]), wrapping.
pub fn legend(ui: &mut Ui, _theme: &Theme, items: &[(Color32, String)]) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(14.0, 4.0);
        for (color, text) in items {
            ui.add(kit::LegendItem::new(*color, text));
        }
    });
}

/// A row of a list: the full width, `height` tall, filled when hovered or
/// `selected`; the rect and the response.
pub fn row(ui: &mut Ui, theme: &Theme, height: f32, selected: bool) -> (Rect, egui::Response) {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
    if selected {
        ui.painter().crisp_frame(
            rect,
            CornerRadius::same(theme.radii.medium),
            theme.palette.selection,
            theme.palette.accent.gamma_multiply(0.6),
        );
    } else if response.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(theme.radii.medium),
            theme.palette.raised,
        );
    }
    (
        rect,
        response.on_hover_cursor(egui::CursorIcon::PointingHand),
    )
}

/// A soft line across `rect`'s top.
pub fn row_rule(ui: &Ui, theme: &Theme, rect: Rect) {
    ui.painter()
        .hairline_h(rect.x_range(), rect.top(), theme.palette.border_soft);
}

/// A child ui laid out left to right inside `rect`, its labels not selectable:
/// to put widgets (pills, chips) in a painted row.
pub fn inside(ui: &mut Ui, rect: Rect) -> Ui {
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.style_mut().interaction.selectable_labels = false;
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    child
}
