//! Small building blocks shared by the window's views.

use bevel_theme::{fonts, Chip, Theme, Tone};
use bevel_widgets::buttons::{IconButton, IconButtonStyle};
use egui::{Color32, CornerRadius, FontId, Margin, Rect, RichText, Sense, Stroke, Ui, Vec2};

use super::icons::{self, Icon};
use super::tip::TipExt;
use crate::app::App;
use bevel_widgets::kit::paint::Crisp as _;

/// The most time between the two clicks of a double click, in seconds. egui's
/// own 0.3 s is shorter than the desktops' (GNOME and Windows take 0.4–0.5 s).
pub const DOUBLE_CLICK: f64 = 0.5;

/// Whether this click on a row is the second of a double click: the same `row`
/// clicked twice within [`DOUBLE_CLICK`], wherever on it. egui's own double
/// click also wants both clicks within 6 points of each other, which a hand
/// often misses between the two: the first click selected the row, the second
/// did nothing more. Call it once a frame for each row that opens on a double
/// click, `row` naming it (an MR id, a login…).
pub fn double_clicked(
    ui: &Ui,
    response: &egui::Response,
    row: impl std::hash::Hash + std::fmt::Debug,
) -> bool {
    if !response.clicked() {
        return false;
    }
    let memory = egui::Id::unique("row_double_click");
    let row = egui::Id::unique(row);
    let now = ui.input(|i| i.time);
    let last: Option<(egui::Id, f64)> = ui.data(|d| d.get_temp(memory));
    let double = last.is_some_and(|(id, at)| id == row && now - at <= DOUBLE_CLICK);
    ui.data_mut(|d| {
        if double {
            // A third click starts over rather than opening again.
            d.remove::<(egui::Id, f64)>(memory);
        } else {
            d.insert_temp(memory, (row, now));
        }
    });
    double
}

pub fn icon_button(
    ui: &mut Ui,
    label: &str,
    icon: Icon,
    style: &IconButtonStyle,
    size: f32,
) -> egui::Response {
    icon_toggle(ui, label, icon, style, size, false)
}

/// An icon button with `tip` on hover instead of its label: one tooltip, not
/// the label's stacked over the caller's.
pub fn icon_button_tip(
    ui: &mut Ui,
    label: &str,
    icon: Icon,
    style: &IconButtonStyle,
    size: f32,
    tip: super::tip::Tip,
) -> egui::Response {
    IconButton::new(label, Vec2::splat(size), style)
        .show(ui, |ui, rect, tint| {
            icons::paint(ui.painter(), rect.shrink(size * 0.26), icon, tint)
        })
        .rich(tip)
}

/// An icon button drawn as selected when `selected`.
pub fn icon_toggle(
    ui: &mut Ui,
    label: &str,
    icon: Icon,
    style: &IconButtonStyle,
    size: f32,
    selected: bool,
) -> egui::Response {
    IconButton::new(label, Vec2::splat(size), style)
        .selected(selected)
        .show(ui, |ui, rect, tint| {
            icons::paint(ui.painter(), rect.shrink(size * 0.26), icon, tint)
        })
        .tip(label)
}

/// Text in Inter SemiBold: titles, headings, badges.
pub fn semibold(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(fonts::semibold(size))
}

/// Lays out `add` top-down, centered on the height left in `ui`: a block of
/// lines (a title over a detail) in the middle of its row. Its height is the
/// one measured on the previous frame, under `key` (one per row and cell).
pub fn centered_block<R>(
    ui: &mut Ui,
    key: impl std::hash::Hash + std::fmt::Debug,
    add: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    let id = egui::Id::unique(("centered_block", key));
    let height: Option<f32> = ui.data(|d| d.get_temp(id));
    let room = ui.available_height();
    ui.vertical(|ui| {
        ui.spacing_mut().interact_size.y = 0.0;
        ui.add_space(((room - height.unwrap_or(room)) / 2.0).max(0.0).floor());
        let top = ui.cursor().top();
        let inner = add(ui);
        let measured = (ui.min_rect().bottom() - top).round();
        if height != Some(measured) {
            ui.data_mut(|d| d.insert_temp(id, measured));
            ui.ctx().request_repaint();
        }
        inner
    })
}

pub fn mono(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(FontId::monospace(size))
}

pub fn muted(theme: &Theme, text: impl Into<String>) -> RichText {
    RichText::new(text)
        .size(theme.text_size - 1.0)
        .color(theme.palette.text_muted)
}

/// A button with an optional leading icon. `primary` fills it with the accent;
/// otherwise it is outlined.
pub fn button(
    ui: &mut Ui,
    theme: &Theme,
    icon: Option<Icon>,
    text: &str,
    primary: bool,
) -> egui::Response {
    let p = &theme.palette;
    let (fill, border, color) = if primary {
        (p.accent_fill, Color32::TRANSPARENT, Color32::WHITE)
    } else {
        (Color32::TRANSPARENT, p.border, p.text_secondary)
    };
    let font = fonts::medium(theme.text_size - 0.5);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), color);
    let size = Vec2::new(
        button_width(galley.size().x, icon.is_some(), text.is_empty(), primary),
        theme.spacing.control_height + 2.0,
    );
    let icon_room = if icon.is_some() { 20.0 } else { 0.0 };
    let padding = if primary { 12.0 } else { 10.0 };
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    // Its text names it for a screen reader (an icon alone: its tooltip's caller names it).
    if !text.is_empty() {
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), text));
    }
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let fill = match (primary, hovered) {
            (true, true) => p.accent_fill.gamma_multiply(1.15),
            (false, true) => p.raised,
            _ => fill,
        };
        let radius = CornerRadius::same(theme.radii.medium);
        ui.painter().crisp_frame(rect, radius, fill, border);
        let mut x = rect.left() + padding;
        if let Some(icon) = icon {
            let icon_rect =
                Rect::from_center_size(egui::pos2(x + 7.0, rect.center().y), Vec2::splat(14.0));
            let tint = if hovered && !primary { p.text } else { color };
            icons::paint(ui.painter(), icon_rect, icon, tint);
            x += icon_room;
        }
        let tint = if hovered && !primary { p.text } else { color };
        ui.painter().galley(
            egui::pos2(x, rect.center().y - galley.size().y / 2.0),
            galley,
            tint,
        );
    }
    focus_ring(ui, theme, &response, theme.radii.medium);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The width of a [`button`] whose text is `text_width` wide. Without text, the
/// icon alone, centered.
fn button_width(text_width: f32, icon: bool, no_text: bool, primary: bool) -> f32 {
    let padding = if primary { 12.0 } else { 10.0 };
    let icon_room = match (icon, no_text) {
        (false, _) => 0.0,
        (true, true) => 14.0,
        (true, false) => 20.0,
    };
    text_width + icon_room + padding * 2.0
}

/// The width [`button`] takes for `text` (empty: the icon alone), to plan a
/// row before drawing it.
pub fn button_width_for(ui: &Ui, theme: &Theme, icon: bool, text: &str, primary: bool) -> f32 {
    let text_width = if text.is_empty() {
        0.0
    } else {
        ui.painter()
            .layout_no_wrap(
                text.to_owned(),
                fonts::medium(theme.text_size - 0.5),
                Color32::WHITE,
            )
            .size()
            .x
    };
    button_width(text_width, icon, text.is_empty(), primary)
}

pub fn primary_button(ui: &mut Ui, theme: &Theme, text: &str) -> egui::Response {
    button(ui, theme, None, text, true)
}

/// A page's heading: its title, the subtitle below it.
pub fn page_title(ui: &mut Ui, theme: &Theme, title: &str, subtitle: impl Into<String>) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.label(semibold(title, theme.text_size + 5.0));
        ui.label(muted(theme, subtitle));
    });
}

/// A panel or inspector section heading.
pub fn section_title(ui: &mut Ui, theme: &Theme, text: &str) {
    ui.label(semibold(text, theme.text_size - 1.0).color(theme.palette.text_secondary));
}

/// A section of a side panel: a soft rule above, then the title and the body.
/// A click on the title folds the section away; it stays folded for every MR
/// (and across restarts) until unfolded.
pub fn section(ui: &mut Ui, theme: &Theme, title: &str, body: impl FnOnce(&mut Ui)) {
    rule(ui, theme);
    let open = !folded_sections().contains(title);
    egui::Frame::new()
        .inner_margin(Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.0;
            let (rect, response) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), theme.text_size + 4.0),
                Sense::click(),
            );
            let color = if response.hovered() {
                theme.palette.text
            } else {
                theme.palette.text_secondary
            };
            let galley = ui.painter().layout_no_wrap(
                title.to_owned(),
                fonts::semibold(theme.text_size - 1.0),
                color,
            );
            ui.painter().galley(
                egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0),
                galley,
                color,
            );
            ui.painter().text(
                egui::pos2(rect.right() - 4.0, rect.center().y),
                egui::Align2::RIGHT_CENTER,
                if open { "▾" } else { "▸" },
                FontId::proportional(theme.text_size - 1.0),
                theme.palette.text_muted,
            );
            focus_ring(ui, theme, &response, theme.radii.small);
            let response = response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .tip(crate::i18n::tl(if open { "Fold" } else { "Unfold" }));
            if response.clicked() {
                let mut folded = folded_sections();
                if open {
                    folded.insert(title.to_string());
                } else {
                    folded.remove(title);
                }
            }
            if open {
                body(ui);
            }
        });
}

/// The inspector sections folded away, by title: saved with the window's
/// preferences (see `prefs`).
static FOLDED_SECTIONS: std::sync::Mutex<std::collections::BTreeSet<String>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

pub fn folded_sections() -> std::sync::MutexGuard<'static, std::collections::BTreeSet<String>> {
    FOLDED_SECTIONS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The accent ring around a widget that has the keyboard focus (Tab): the
/// window's own widgets paint themselves, so they draw it too.
pub fn focus_ring(ui: &Ui, theme: &Theme, response: &egui::Response, radius: u8) {
    if response.has_focus() {
        ui.painter().rect_stroke(
            response.rect.expand(2.0),
            CornerRadius::same(radius.saturating_add(2)),
            Stroke::new(2.0, theme.palette.accent),
            egui::StrokeKind::Outside,
        );
    }
}

/// A one-device-pixel stroke in `color`, for a frame's border: with the frame's rect
/// on the pixel grid (egui rounds it), the border is one sharp pixel at any scale,
/// where a 1-point stroke tints a second, paler pixel row at 125 % or 150 %.
pub fn hairline(ctx: &egui::Context, color: Color32) -> Stroke {
    Stroke::new(
        bevel_widgets::kit::paint::hairline_width(ctx.pixels_per_point()),
        color,
    )
}

/// The theme's card frame with its border one device pixel wide (see [`hairline`]).
pub fn card_frame(ui: &Ui, theme: &Theme) -> egui::Frame {
    theme
        .card_frame()
        .stroke(hairline(ui.ctx(), theme.palette.border_soft))
}

/// A full-width soft line between sections.
pub fn rule(ui: &mut Ui, theme: &Theme) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .hairline_h(rect.x_range(), rect.top(), theme.palette.border_soft);
}

/// Caption / value rows, captions in a fixed column, as in the inspector's Review
/// section. Long values wrap in their own column.
pub fn key_values(ui: &mut Ui, theme: &Theme, rows: impl FnOnce(&mut KeyValues<'_>)) {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 7.0;
        rows(&mut KeyValues { ui, theme });
    });
}

pub struct KeyValues<'a> {
    ui: &'a mut Ui,
    theme: &'a Theme,
}

/// Width of the caption column of [`key_values`].
const CAPTION_WIDTH: f32 = 84.0;

impl KeyValues<'_> {
    pub fn row(&mut self, caption: &str, value: impl FnOnce(&mut Ui)) {
        let theme = self.theme;
        self.ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui_with_layout(
                Vec2::new(CAPTION_WIDTH, 18.0),
                egui::Layout::left_to_right(egui::Align::Min),
                |ui| {
                    ui.set_width(CAPTION_WIDTH);
                    ui.label(RichText::new(caption).color(theme.palette.text_muted));
                },
            );
            let width = ui.available_width();
            ui.allocate_ui_with_layout(
                Vec2::new(width, 0.0),
                egui::Layout::left_to_right(egui::Align::Min).with_main_wrap(true),
                |ui| {
                    ui.set_max_width(width);
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                    value(ui);
                },
            );
        });
    }
}

/// How a [`field`] looks.
pub struct FieldLook<'a> {
    /// Shown, muted, while the field is empty.
    pub hint: &'a str,
    /// Drawn before the text.
    pub icon: Option<Icon>,
    pub width: f32,
    /// Keeps the accent border without focus (a filter in use).
    pub active: bool,
}

/// A text field drawn like the mockup's inputs: input fill, a border that turns
/// to the accent when focused or active, an optional leading icon, a muted hint.
pub fn field(
    ui: &mut Ui,
    theme: &Theme,
    text: &mut String,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    look: FieldLook<'_>,
) -> egui::Response {
    let FieldLook {
        hint,
        icon,
        width,
        active,
    } = look;
    let height = theme.spacing.control_height + 2.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let radius = CornerRadius::same(theme.radii.medium);
    ui.painter().rect_filled(rect, radius, theme.palette.input);
    let mut inner = rect.shrink2(Vec2::new(10.0, 0.0));
    if let Some(icon) = icon {
        let icon_rect = Rect::from_center_size(
            egui::pos2(inner.left() + 7.0, rect.center().y),
            Vec2::splat(14.0),
        );
        icons::paint(ui.painter(), icon_rect, icon, theme.palette.text_muted);
        inner.min.x += 22.0;
    }
    let edit = egui::TextEdit::singleline(text)
        .id_salt(id_salt)
        .frame(egui::Frame::NONE)
        .margin(Margin::ZERO)
        .hint_text(RichText::new(hint).color(theme.palette.text_muted))
        .align(egui::Align2::LEFT_CENTER);
    let response = ui.put(inner, edit);
    let border = if active || response.has_focus() {
        theme.palette.accent
    } else {
        theme.palette.border
    };
    ui.painter()
        .crisp_frame(rect, radius, egui::Color32::TRANSPARENT, border);
    response
}

/// A card on the content area, with a title.
pub fn card(ui: &mut Ui, theme: &Theme, title: &str, body: impl FnOnce(&mut Ui)) {
    crate::gui::widgets::card_frame(ui, theme).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.vertical(|ui| {
            ui.label(semibold(title, theme.text_size));
            ui.add_space(8.0);
            body(ui);
        });
    });
}

/// A status dot followed by a caption.
/// A figure in a card: its name, the value in large, and a caption below.
pub fn kpi(
    ui: &mut Ui,
    theme: &Theme,
    label: &str,
    value: &str,
    value_color: Color32,
    caption: &str,
    caption_color: Color32,
) {
    crate::gui::widgets::card_frame(ui, theme)
        .inner_margin(Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(muted(theme, label));
            ui.label(semibold(value, 24.0).color(value_color));
            ui.label(
                RichText::new(caption)
                    .size(theme.text_size - 1.5)
                    .color(caption_color),
            );
        });
}

pub fn dot_label(ui: &mut Ui, theme: &Theme, color: Color32, text: impl Into<String>) {
    ui.horizontal(|ui| {
        dot(ui, color, 7.0);
        ui.label(muted(theme, text));
    });
}

pub fn dot(ui: &mut Ui, color: Color32, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    ui.painter().circle_filled(rect.center(), size / 2.0, color);
}

/// An on/off switch with its label; returns whether it was clicked.
pub fn switch(ui: &mut Ui, theme: &Theme, on: bool, label: &str) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        FontId::proportional(theme.text_size),
        theme.palette.text,
    );
    // No gap after the track without a label (a switch beside its caption).
    let gap = if label.is_empty() { 0.0 } else { 10.0 };
    let size = Vec2::new(30.0 + gap + galley.size().x, 28.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool(response.id, on);
        let track = switch_track(ui, theme, egui::pos2(rect.left(), rect.center().y), how_on);
        ui.painter().galley(
            egui::pos2(
                track.right() + 10.0,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            theme.palette.text,
        );
    }
    focus_ring(ui, theme, &response, 9);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Paints a switch's track, 30 × 17, its left edge's middle at `left_center`,
/// `how_on` from 0 (off) to 1 (on); returns its rectangle.
pub fn switch_track(ui: &Ui, theme: &Theme, left_center: egui::Pos2, how_on: f32) -> Rect {
    let track = Rect::from_min_size(left_center - Vec2::new(0.0, 8.5), Vec2::new(30.0, 17.0));
    let fill = lerp_color(theme.palette.border, theme.palette.accent_fill, how_on);
    ui.painter().rect_filled(track, CornerRadius::same(9), fill);
    // Off, an outline: the track reads on any panel, not only its knob.
    if how_on < 1.0 {
        ui.painter().crisp_frame(
            track,
            CornerRadius::same(9),
            egui::Color32::TRANSPARENT,
            theme
                .palette
                .text_muted
                .gamma_multiply(0.55 * (1.0 - how_on)),
        );
    }
    let x = egui::lerp(track.left() + 8.5..=track.right() - 8.5, how_on);
    ui.painter()
        .circle_filled(egui::pos2(x, track.center().y), 6.5, Color32::WHITE);
    track
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

/// A rounded toggle in a tone: the effort pills of the views panel.
pub fn pill_toggle(ui: &mut Ui, theme: &Theme, text: &str, tone: Tone, on: bool) -> egui::Response {
    let font = FontId::proportional(theme.text_size - 1.0);
    let color = if on {
        tone.fg
    } else {
        theme.palette.text_secondary
    };
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let size = Vec2::new(galley.size().x + 20.0, 26.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let (fill, stroke) = if on {
            (tone.bg, tone.fg)
        } else if response.hovered() {
            (theme.palette.raised, theme.palette.text_muted)
        } else {
            (Color32::TRANSPARENT, theme.palette.border)
        };
        let radius = CornerRadius::same(13);
        ui.painter().crisp_frame(rect, radius, fill, stroke);
        ui.painter()
            .galley(rect.center() - galley.size() / 2.0, galley, color);
    }
    focus_ring(ui, theme, &response, 13);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A state badge (`OPEN`, `MERGED`…): semibold caps on a tone.
pub fn badge(ui: &mut Ui, theme: &Theme, text: &str, tone: Tone) -> egui::Response {
    ui.add(
        Chip::new(text, tone)
            .strong()
            .font(fonts::semibold(theme.text_size - 2.5)),
    )
}

/// A thin horizontal bar filled to `fraction`.
pub fn bar(ui: &mut Ui, theme: &Theme, fraction: f32, color: Color32, height: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let radius = CornerRadius::same((height / 2.0).round() as u8);
    ui.painter()
        .rect_filled(rect, radius, theme.palette.border_soft);
    let mut filled = rect;
    filled.set_width(rect.width() * fraction.clamp(0.0, 1.0));
    if filled.width() > 0.5 {
        ui.painter().rect_filled(filled, radius, color);
    }
}

/// The colors of a GitLab label chip: the project's `label_colors`, else the
/// label's GitLab color, else a tone by scope.
pub fn label_tone(app: &App, label: &str, theme: &Theme) -> Tone {
    let gitlab = app
        .config
        .gitlab_label_colors
        .get(&label.to_lowercase())
        .map(String::as_str);
    let configured = app.config.label_colors.keys().any(|pattern| {
        let pattern = pattern.to_lowercase();
        let label = label.to_lowercase();
        match pattern.strip_suffix('*') {
            Some(prefix) => label.starts_with(prefix),
            None => label == pattern,
        }
    });
    if configured || gitlab.is_some() {
        let (bg, fg) = app.config.get_label_style(label, gitlab);
        if let (ratatui::style::Color::Rgb(br, bgc, bb), ratatui::style::Color::Rgb(fr, fgc, fb)) =
            (bg, fg)
        {
            return Tone {
                bg: Color32::from_rgb(br, bgc, bb),
                fg: Color32::from_rgb(fr, fgc, fb),
            };
        }
        if let Some(fg) = super::colors::foreground(bg, theme) {
            return Tone {
                bg: fg.gamma_multiply(0.2),
                fg,
            };
        }
    }
    super::tones::label(label, &theme.tones)
}

/// A label chip in its GitLab or configured colors, in monospace as in GitLab;
/// clickable: a click lists the MRs carrying that label.
pub fn label_chip(ui: &mut Ui, app: &App, label: &str, theme: &Theme) -> egui::Response {
    toned_label_chip(ui, theme, label, label_tone(app, label, theme))
}

/// [`label_chip`] in a tone already worked out.
pub fn toned_label_chip(ui: &mut Ui, theme: &Theme, label: &str, tone: Tone) -> egui::Response {
    ui.add(Chip::new(label, tone).font(FontId::monospace(theme.text_size - 2.5)))
        .interact(egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .tip(crate::i18n::tl("Show only the MRs with this label"))
}

/// The activity badge of an MR (`Active`, `Slowing`, `Stale`), from the project's
/// activity thresholds.
pub fn activity(app: &App, updated_at: Option<&str>, theme: &Theme) -> (&'static str, Tone) {
    let (label, _) = app.config.activity_badge(updated_at);
    let t = &theme.tones;
    let (label, tone) = if label.contains("Active") {
        ("Active", t.green)
    } else if label.contains("Stale") {
        ("Stale", t.red)
    } else if label.contains("Unknown") {
        ("Unknown", t.gray)
    } else {
        ("Slowing", t.amber)
    };
    (crate::i18n::tl(label), tone)
}

/// "Display Name" and "handle" out of GitLab's "Display Name (@handle)".
pub fn split_person(display: &str) -> (&str, Option<&str>) {
    match display.split_once(" (@") {
        Some((name, handle)) => (name, Some(handle.trim_end_matches(')'))),
        None => (display, None),
    }
}

/// A round avatar with the initials of `name`, in a tone picked from the name so
/// each person keeps theirs.
pub fn avatar(ui: &mut Ui, theme: &Theme, name: &str, diameter: f32) -> egui::Response {
    let t = &theme.tones;
    let palette = [t.blue, t.purple, t.teal, t.orange, t.green, t.amber];
    let hash = name
        .bytes()
        .fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(u32::from(b)));
    let tone = palette[hash as usize % palette.len()];
    let initials: String = name
        .split_whitespace()
        .filter_map(|word| word.chars().find(|c| c.is_alphanumeric()))
        .take(2)
        .flat_map(char::to_uppercase)
        .collect();
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::hover());
    ui.painter()
        .circle_filled(rect.center(), diameter / 2.0, tone.bg);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        initials,
        fonts::semibold(diameter * 0.45),
        tone.fg,
    );
    response
}

/// Frames per second of [`spinner`]: enough to read as motion.
const SPINNER_FPS: f64 = 10.0;

/// A spinner like `egui::Spinner`, animated at [`SPINNER_FPS`]: egui's repaints
/// the whole window at the display rate for as long as it shows (a whole sync).
pub fn spinner(ui: &mut Ui, size: f32, color: Color32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let time = ui.input(|i| i.time);
    let step = (time * SPINNER_FPS).floor();
    let next = std::time::Duration::from_secs_f64((step + 1.0) / SPINNER_FPS - time);
    ui.ctx().request_repaint_after(next);

    // egui's arc, at the step's time.
    let time = step / SPINNER_FPS;
    let radius = size * 0.5 - 2.0;
    let points = (radius.round() as u32).clamp(8, 128);
    let start = time * std::f64::consts::TAU;
    let end = start + 240f64.to_radians() * time.sin();
    let points: Vec<egui::Pos2> = (0..points)
        .map(|i| {
            let angle = egui::emath::lerp(start..=end, f64::from(i) / f64::from(points));
            let (sin, cos) = angle.sin_cos();
            rect.center() + radius * Vec2::new(cos as f32, sin as f32)
        })
        .collect();
    ui.painter()
        .add(egui::Shape::line(points, Stroke::new(3.0, color)));
    response
}

/// The name of the month `month0` (0: January), in the window's language.
pub fn month_name(month0: usize) -> &'static str {
    crate::i18n::tc(
        "date",
        [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ][month0 % 12],
    )
}

/// The short name of the month `month0` (0: Jan), in the window's language.
#[cfg_attr(not(feature = "stats"), allow(dead_code))]
pub fn month_short(month0: usize) -> &'static str {
    crate::i18n::tc(
        "date",
        [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ][month0 % 12],
    )
}

/// A day in words, in the window's language: "Wednesday 18 November", with
/// the year after it when `year` ("Wednesday 18 November 2026").
pub fn long_date(day: chrono::NaiveDate, year: bool) -> String {
    use chrono::Datelike;
    let weekday = crate::i18n::tc(
        "date",
        match day.weekday() {
            chrono::Weekday::Mon => "Monday",
            chrono::Weekday::Tue => "Tuesday",
            chrono::Weekday::Wed => "Wednesday",
            chrono::Weekday::Thu => "Thursday",
            chrono::Weekday::Fri => "Friday",
            chrono::Weekday::Sat => "Saturday",
            chrono::Weekday::Sun => "Sunday",
        },
    );
    let month = month_name(day.month0() as usize);
    let vars = [
        ("weekday", weekday),
        ("day", &day.day().to_string()),
        ("month", month),
        ("year", &day.year().to_string()),
    ];
    if year {
        crate::i18n::tf("{weekday} {day} {month} {year}", &vars)
    } else {
        crate::i18n::tf("{weekday} {day} {month}", &vars)
    }
}

/// An offset from UTC as people write it: "UTC", "UTC+1", "UTC−5", "UTC+5:30".
pub fn utc_offset(seconds: i32) -> String {
    if seconds == 0 {
        return "UTC".into();
    }
    let sign = if seconds < 0 { '−' } else { '+' };
    let minutes = seconds.unsigned_abs() / 60;
    match minutes % 60 {
        0 => format!("UTC{sign}{}", minutes / 60),
        m => format!("UTC{sign}{}:{m:02}", minutes / 60),
    }
}
