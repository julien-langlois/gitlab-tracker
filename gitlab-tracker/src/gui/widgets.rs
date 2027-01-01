//! Small building blocks shared by the window's views.

use bevel_theme::{fonts, Theme, Tone};
use bevel_widgets::buttons::{IconButton, IconButtonStyle};
use bevel_widgets::kit;
use egui::{Color32, CornerRadius, FontId, Margin, Rect, RichText, Stroke, Ui, Vec2};

use super::icons::{self, Icon};
use super::tip::{Tip, TipExt};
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
/// otherwise it is outlined. The kit's [`kit::Button`], with the window's icons.
pub fn button(
    ui: &mut Ui,
    _theme: &Theme,
    icon: Option<Icon>,
    text: &str,
    primary: bool,
) -> egui::Response {
    ui.add(kit_button(icon, text, primary))
}

/// A [`button`] that may show its icon alone (`text` empty, a narrow toolbar):
/// `name` still names it for a screen reader.
pub fn button_named(
    ui: &mut Ui,
    _theme: &Theme,
    icon: Option<Icon>,
    text: &str,
    primary: bool,
    name: &str,
) -> egui::Response {
    ui.add(kit_button(icon, text, primary).name(name))
}

/// A small borderless button of `text` (the kit's ghost button): a link-like
/// action beside other content, a calendar's arrows.
pub fn ghost_button(ui: &mut Ui, text: &str) -> egui::Response {
    ui.add(
        kit::Button::new(text)
            .variant(kit::Variant::Ghost)
            .size(kit::ButtonSize::Small),
    )
}

/// A small borderless ✕ (the kit's close glyph on a ghost button); `name` names
/// it for a screen reader.
pub fn close_button(ui: &mut Ui, name: &str) -> egui::Response {
    ghost_icon_button(ui, name, |painter, rect, tint| {
        kit::glyph::close(painter, rect.shrink(2.0), tint);
    })
}

/// A small borderless button showing `icon` alone; `name` names it for a screen
/// reader.
pub fn ghost_icon(ui: &mut Ui, icon: Icon, name: &str) -> egui::Response {
    ghost_icon_button(ui, name, move |painter, rect, tint| {
        icons::paint(painter, rect, icon, tint);
    })
}

fn ghost_icon_button(
    ui: &mut Ui,
    name: &str,
    paint: impl FnOnce(&egui::Painter, Rect, Color32),
) -> egui::Response {
    ui.add(
        kit::Button::new("")
            .variant(kit::Variant::Ghost)
            .size(kit::ButtonSize::Small)
            .icon(paint)
            .name(name),
    )
}

/// The kit button [`button`] draws.
fn kit_button(icon: Option<Icon>, text: &str, primary: bool) -> kit::Button<'_> {
    let variant = if primary {
        kit::Variant::Primary
    } else {
        kit::Variant::Secondary
    };
    let button = kit::Button::new(text).variant(variant);
    match icon {
        Some(icon) => {
            button.icon(move |painter, rect, tint| icons::paint(painter, rect, icon, tint))
        }
        None => button,
    }
}

/// The primary button, stretched to the width left.
pub fn wide_button(ui: &mut Ui, icon: Icon, text: &str) -> egui::Response {
    let button = kit_button(Some(icon), text, true).min_width(ui.available_width());
    ui.add(button)
}

/// A quiet button of a row (the kit's ghost variant): `text` beside `icon`.
pub fn row_button(ui: &mut Ui, icon: Icon, text: &str) -> egui::Response {
    ui.add(
        kit::Button::new(text)
            .variant(kit::Variant::Ghost)
            .icon(move |painter, rect, tint| icons::paint(painter, rect, icon, tint)),
    )
}

/// A button for an action that destroys (the kit's danger variant).
pub fn danger_button(ui: &mut Ui, icon: Option<Icon>, text: &str) -> egui::Response {
    let button = kit::Button::new(text).variant(kit::Variant::Danger);
    ui.add(match icon {
        Some(icon) => {
            button.icon(move |painter, rect, tint| icons::paint(painter, rect, icon, tint))
        }
        None => button,
    })
}

/// Text in the accent that runs an action, in the smaller text of captions (the
/// kit's link): underlined on hover, reached with the keyboard.
pub fn text_link(ui: &mut Ui, text: &str) -> egui::Response {
    ui.add(kit::Link::new(text).small())
}

/// [`text_link`] cut to the width left, with an ellipsis (the kit's link takes
/// its text's whole width); the caller says the whole text on hover.
#[cfg(feature = "stats")]
pub fn text_link_cut(ui: &mut Ui, text: &str) -> egui::Response {
    let font = kit::Kit::for_ui(ui).font(-1.5);
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, Color32::WHITE);
    job.wrap = egui::text::TextWrapping::truncate_at_width(ui.available_width());
    let galley = ui.painter().layout_job(job);
    let cut = galley.rows.first().map(|row| row.text());
    text_link(ui, cut.as_deref().unwrap_or(text))
}

/// An MR's id as a link to its page, its title on hover; whether it was clicked.
pub fn mr_link(ui: &mut Ui, id: &str, title: &str) -> bool {
    text_link(ui, &format!("!{id}"))
        .rich(
            Tip::new()
                .mr(id, title)
                .hint(crate::i18n::tl("Open the MR's page")),
        )
        .clicked()
}

/// A link to a page in the browser (the kit's link, with its sign for leaving the
/// window); the address shows on hover.
pub fn web_link(ui: &mut Ui, text: &str, url: &str) -> egui::Response {
    web_link_sized(ui, text, url, false)
}

/// [`web_link`] in the smaller text of captions and footers.
pub fn web_link_small(ui: &mut Ui, text: &str, url: &str) -> egui::Response {
    web_link_sized(ui, text, url, true)
}

fn web_link_sized(ui: &mut Ui, text: &str, url: &str, small: bool) -> egui::Response {
    let link = kit::Link::new(text).icon(kit::glyph::external);
    let response = ui.add(if small { link.small() } else { link });
    if response.clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(url));
    }
    response.tip(url)
}

/// A secondary button that opens a page in the browser: its icon, its text,
/// then a small arrow out of a box, so it reads as leaving the window.
pub fn link_button(ui: &mut Ui, icon: Icon, text: &str) -> egui::Response {
    const ICON: f32 = 14.0;
    const ARROW: f32 = 10.0;
    const GAP: f32 = 6.0;
    let font = kit::Kit::for_ui(ui).medium_font(-0.5);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER);
    let group = ICON + GAP + galley.size().x + GAP + ARROW;
    // The kit draws the frame, the states and the accessible name; the whole
    // row is painted as its "icon", centered where the kit puts it.
    let button = kit::Button::new("")
        .variant(kit::Variant::Secondary)
        .name(text)
        .min_width(group + 24.0)
        .icon(move |painter, rect, tint| {
            let left = rect.center().x - group / 2.0;
            let y = rect.center().y;
            let side = |x: f32, size: f32| {
                Rect::from_min_size(egui::pos2(x, y - size / 2.0), egui::vec2(size, size))
            };
            icons::paint(painter, side(left, ICON), icon, tint);
            let x = left + ICON + GAP;
            let width = galley.size().x;
            painter.galley(egui::pos2(x, y - galley.size().y / 2.0), galley, tint);
            icons::paint(
                painter,
                side(x + width + GAP, ARROW),
                Icon::ExternalLink,
                tint.gamma_multiply(0.75),
            );
        });
    ui.add(button)
}

/// The width [`button`] takes for `text` (empty: the icon alone), to plan a
/// row before drawing it.
pub fn button_width_for(ui: &Ui, _theme: &Theme, icon: bool, text: &str, primary: bool) -> f32 {
    kit_button(icon.then_some(Icon::Search), text, primary).width(ui)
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
    let was_open = !folded_sections().contains(title);
    let mut open = was_open;
    egui::Frame::new()
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.0;
            let shown = kit::Collapsible::new(title).open(&mut open).show(ui, |ui| {
                egui::Frame::new()
                    .inner_margin(Margin::symmetric(4, 0))
                    .show(ui, body)
            });
            shown
                .header
                .tip(crate::i18n::tl(if was_open { "Fold" } else { "Unfold" }));
        });
    if open != was_open {
        let mut folded = folded_sections();
        if open {
            folded.remove(title);
        } else {
            folded.insert(title.to_string());
        }
    }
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

/// A row of labels that takes a click anywhere, its texts included: they are
/// not selectable (egui would give them the click), it lights up under the
/// pointer, and `name` names it for a screen reader.
pub fn click_row(
    ui: &mut Ui,
    theme: &Theme,
    name: &str,
    add: impl FnOnce(&mut Ui),
) -> egui::Response {
    let light = ui.painter().add(egui::Shape::Noop);
    let width = ui.available_width();
    let response = ui
        .scope_builder(egui::UiBuilder::new().sense(egui::Sense::click()), |ui| {
            ui.style_mut().interaction.selectable_labels = false;
            ui.set_width(width);
            add(ui);
        })
        .response;
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    if response.hovered() {
        ui.painter().set(
            light,
            egui::Shape::rect_filled(
                response.rect.expand2(egui::vec2(6.0, 3.0)),
                CornerRadius::same(theme.radii.small),
                theme.palette.border_soft.gamma_multiply(0.5),
            ),
        );
    }
    focus_ring(ui, theme, &response, theme.radii.small);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The accent ring around a widget that has the keyboard focus (Tab): the
/// window's own hand-drawn widgets paint it as the kit's controls do.
pub fn focus_ring(ui: &Ui, _theme: &Theme, response: &egui::Response, radius: u8) {
    let focus = kit::Kit::for_ui(ui).focus;
    if response.has_focus() && !focus.is_empty() {
        ui.painter().rect_stroke(
            response.rect.expand(2.0),
            CornerRadius::same(radius.saturating_add(2)),
            focus,
            egui::StrokeKind::Outside,
        );
    }
}

/// The accent bar on the left edge of a picked row, as the kit's `ListRow` has it, for
/// the rows the app draws itself.
pub fn picked_bar(painter: &egui::Painter, row: Rect, color: Color32) {
    let bar = Rect::from_min_max(
        egui::pos2(row.left(), row.top() + 8.0),
        egui::pos2(row.left() + 3.0, row.bottom() - 8.0),
    );
    painter.crisp_fill(bar, CornerRadius::same(2), color);
}

/// A click anywhere on `shown` (a card, a tile), said as a button named `name`, with
/// the accent ring inside its edge while it has the keyboard focus.
///
/// Under an id of its own: `shown.interact(Sense::click())` keeps the id of a frame
/// that takes no click, and egui takes the focus back from it on the next frame.
pub fn clickable(ui: &Ui, shown: &egui::Response, name: &str, radius: u8) -> egui::Response {
    let response = ui.interact(shown.rect, shown.id.with("click"), egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), name.to_owned())
    });
    let focus = kit::Kit::for_ui(ui).focus;
    if response.has_focus() && !focus.is_empty() {
        ui.painter().rect_stroke(
            response.rect,
            CornerRadius::same(radius),
            focus,
            egui::StrokeKind::Inside,
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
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

/// The kit's card frame ([`kit::Card`]) with its border one device pixel wide
/// (see [`hairline`]).
pub fn card_frame(ui: &Ui, _theme: &Theme) -> egui::Frame {
    kit::Card::new().frame_for(ui)
}

/// The width of a kit `Select` holding `options`: the widest one, its padding
/// and chevron, at least `min` and at most 320 points.
pub fn select_width(ui: &Ui, options: &[&str], min: f32) -> f32 {
    let kit = kit::Kit::for_ui(ui);
    let widest = options
        .iter()
        .map(|o| {
            ui.painter()
                .layout_no_wrap((*o).to_owned(), kit.font(0.0), Color32::PLACEHOLDER)
                .size()
                .x
        })
        .fold(0.0, f32::max);
    (widest + 48.0).clamp(min, 320.0)
}

/// A full-width soft line between sections: the kit's [`kit::Divider`], flush.
pub fn rule(ui: &mut Ui, _theme: &Theme) {
    ui.add(kit::Divider::new().spacing(0.0));
}

/// Caption / value rows, captions in a fixed column, as in the inspector's Review
/// section. Long values wrap in their own column. The kit's [`kit::KeyValues`].
pub fn key_values(ui: &mut Ui, theme: &Theme, rows: impl FnOnce(&mut KeyValues<'_>)) {
    key_values_with(ui, theme, &[], rows);
}

/// [`key_values`] with captions of its own (`extra`, in English) that may be
/// longer than the usual ones: the column makes room for them.
pub fn key_values_with(
    ui: &mut Ui,
    _theme: &Theme,
    extra: &[&'static str],
    rows: impl FnOnce(&mut KeyValues<'_>),
) {
    let width = caption_width(ui, extra);
    kit::KeyValues::new().caption_width(width).show(ui, rows);
}

pub type KeyValues<'a> = kit::KeyValueRows<'a>;

/// Width of the caption column of [`key_values`]: the widest of the inspector's
/// usual captions, and of `extra`, in the window's language, so that the sections
/// line up and no caption runs into its value.
fn caption_width(ui: &Ui, extra: &[&'static str]) -> f32 {
    const CAPTIONS: [&str; 6] = [
        "Assignee",
        "Reviewers",
        "Milestone",
        "Pipeline",
        "Behind",
        "Threads",
    ];
    let font = kit::Kit::for_ui(ui).font(0.0);
    let widest = CAPTIONS
        .iter()
        .chain(extra)
        .map(|caption| {
            let text = crate::i18n::tl(caption).to_string();
            ui.painter()
                .layout_no_wrap(text, font.clone(), Color32::PLACEHOLDER)
                .size()
                .x
        })
        .fold(0.0, f32::max);
    (widest + 10.0).ceil().clamp(84.0, 130.0)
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

/// A text field: the kit's [`kit::Field`] (input fill, a border that turns to the
/// accent when focused or active, an optional leading icon, a muted hint).
pub fn field(
    ui: &mut Ui,
    _theme: &Theme,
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
    let field = kit::Field::new(text)
        .hint(hint)
        .width(width)
        .active(active)
        .clear_button(None)
        .id_salt(id_salt);
    match icon {
        Some(icon) => {
            field.icon(move |painter, rect, tint| icons::paint(painter, rect, icon, tint))
        }
        None => field,
    }
    .show(ui)
}

/// A card on the content area, with a title.
pub fn card(ui: &mut Ui, theme: &Theme, title: &str, body: impl FnOnce(&mut Ui)) {
    card_frame(ui, theme).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.vertical(|ui| {
            let kit = kit::Kit::for_ui(ui);
            ui.label(
                RichText::new(title)
                    .font(kit.strong_font(0.0))
                    .color(kit.text),
            );
            ui.add_space(8.0);
            body(ui);
        });
    });
}

/// A figure in a card: its name, the value in large, and a caption below
/// ([`kit::Stat`]).
pub fn kpi(
    ui: &mut Ui,
    _theme: &Theme,
    label: &str,
    value: &str,
    value_color: Color32,
    caption: &str,
    caption_color: Color32,
) {
    kit::Stat::new(label, value)
        .value_color(value_color)
        .caption(caption)
        .caption_color(caption_color)
        .show(ui);
}

/// A status dot followed by a caption: the kit's [`kit::LegendItem`].
pub fn dot_label(ui: &mut Ui, _theme: &Theme, color: Color32, text: impl Into<String>) {
    let text = text.into();
    ui.add(kit::LegendItem::new(color, &text));
}

/// A round dot: the kit's [`kit::StatusDot`].
pub fn dot(ui: &mut Ui, color: Color32, size: f32) {
    ui.add(kit::StatusDot::new(color).diameter(size));
}

/// An on/off switch with its label (none: the track alone): the kit's
/// [`kit::Switch`]. It does not change `on` itself: the caller acts on the click.
pub fn switch(ui: &mut Ui, _theme: &Theme, on: bool, label: &str) -> egui::Response {
    let mut shown = on;
    let switch = kit::Switch::new(&mut shown, label);
    if label.is_empty() {
        ui.add(switch.hide_label())
    } else {
        ui.add(switch)
    }
}

/// Paints a switch's track as the kit's [`kit::Switch`] draws it, 30 × 17, its
/// left edge's middle at `left_center`, `how_on` from 0 (off) to 1 (on), for a
/// row that is itself the switch; returns its rectangle.
pub fn switch_track(ui: &Ui, _theme: &Theme, left_center: egui::Pos2, how_on: f32) -> Rect {
    let kit = kit::Kit::for_ui(ui);
    let track = Rect::from_min_size(left_center - Vec2::new(0.0, 8.5), Vec2::new(30.0, 17.0));
    let radius = CornerRadius::same(9);
    ui.painter().rect_filled(
        track,
        radius,
        lerp_color(kit.border, kit.accent_fill, how_on),
    );
    // Off, an outline: the track reads on any panel, not only its knob.
    if how_on < 1.0 {
        ui.painter().crisp_frame(
            track,
            radius,
            Color32::TRANSPARENT,
            kit.text_muted.gamma_multiply(0.55 * (1.0 - how_on)),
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

/// A rounded toggle in a tone: the effort pills of the views panel. The kit's
/// [`kit::FilterChip`]; it does not change `on` itself: the caller acts on the click.
pub fn pill_toggle(
    ui: &mut Ui,
    _theme: &Theme,
    text: &str,
    tone: Tone,
    on: bool,
) -> egui::Response {
    let mut shown = on;
    ui.add(kit::FilterChip::new(&mut shown, text).tone(tone))
}

/// A state badge (`OPEN`, `MERGED`…): semibold caps on a tone ([`kit::Badge`]).
pub fn badge(ui: &mut Ui, _theme: &Theme, text: &str, tone: Tone) -> egui::Response {
    ui.add(kit::Badge::new(text, tone).strong())
}

/// A thin horizontal bar filled to `fraction` ([`kit::ProgressBar`]).
pub fn bar(ui: &mut Ui, _theme: &Theme, fraction: f32, color: Color32, height: f32) {
    ui.add(kit::ProgressBar::new(fraction).color(color).height(height));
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
            // The colours asked for; the text the theme's, or white or black,
            // when they would not read at AA.
            let (bg, fg) = (
                Color32::from_rgb(br, bgc, bb),
                Color32::from_rgb(fr, fgc, fb),
            );
            let fg = if bevel_theme::contrast::ratio(fg, bg) >= bevel_theme::contrast::AA {
                fg
            } else {
                theme.text_on(bg)
            };
            return Tone { bg, fg };
        }
        if let ratatui::style::Color::Rgb(r, g, b) = bg {
            return theme.tone(Color32::from_rgb(r, g, b));
        }
        if let Some(fg) = super::colors::foreground(bg, theme) {
            return theme.tone(fg);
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
pub fn toned_label_chip(ui: &mut Ui, _theme: &Theme, label: &str, tone: Tone) -> egui::Response {
    ui.add(kit::Badge::new(label, tone).mono().clickable(true))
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
/// each person keeps theirs ([`kit::Avatar`]).
pub fn avatar(ui: &mut Ui, theme: &Theme, name: &str, diameter: f32) -> egui::Response {
    let t = &theme.tones;
    let tones = [t.blue, t.purple, t.teal, t.orange, t.green, t.amber].map(kit::Tone::from);
    ui.add(kit::Avatar::new(name).diameter(diameter).tones(&tones))
}

/// A spinner ([`kit::Spinner`]): it repaints at a modest, steady rate, where
/// egui's repaints the whole window at the display rate for as long as it shows.
pub fn spinner(ui: &mut Ui, size: f32, color: Color32) -> egui::Response {
    ui.add(kit::Spinner::new().size(size).color(color))
}

const MONTHS: [&str; 12] = [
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
];

/// The name of the month `month0` (0: January) on its own, in the window's
/// language ("listopad 2026" over a calendar). In a date, some languages
/// decline it ("18 listopada"): see [`long_date`].
pub fn month_name(month0: usize) -> &'static str {
    crate::i18n::tc("month", MONTHS[month0 % 12])
}

/// The short name of the month `month0` (0: Jan), in the window's language.
#[cfg_attr(not(feature = "stats"), allow(dead_code))]
pub fn month_short(month0: usize) -> &'static str {
    // "May" is also the long name, declined in a date in some languages.
    if month0 % 12 == 4 {
        return crate::i18n::tc("month short", "May");
    }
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
    let month = crate::i18n::tc("date", MONTHS[day.month0() as usize]);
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A long milestone title fits its select, beside the chevron, instead of
    /// being cut by a fixed width (Retro's "Compared with" was 150 points).
    #[test]
    fn a_select_is_as_wide_as_its_longest_option_up_to_a_cap() {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let kit = kit::Kit::for_ui(ui);
            let text = |s: &str| {
                ui.painter()
                    .layout_no_wrap(s.to_owned(), kit.font(0.0), Color32::PLACEHOLDER)
                    .size()
                    .x
            };
            let long = "Sleek Signal - 3.6.0 · ended Tue 24/11";
            let width = select_width(ui, &["None", long], 150.0);
            // 10 points before the text, 38 for the chevron and its gaps.
            assert!(width >= text(long) + 38.0, "{width}");
            assert_eq!(select_width(ui, &["None"], 150.0), 150.0);
            assert_eq!(select_width(ui, &[&"x".repeat(200)], 150.0), 320.0);
        });
        output.textures_delta.clear();
    }
}
