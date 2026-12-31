//! Tooltips in the app's look: a raised card with room to breathe, a header
//! (an MR id pill and its title, a person with their avatar), a body in the
//! secondary text color, facts, tone chips, a key's cap for the shortcut, and
//! a muted footer for what a click does.
//!
//! ```ignore
//! Tip::new().mr(id, title).chip(tag, tone).hint(tl("Open its page")).show(response)
//! response.tip(tl("Settings (,)")) // "Settings" and a "," key cap
//! ```

use bevel_theme::{fonts, Theme, Tone};
use egui::{Color32, CornerRadius, FontId, Margin, Response, RichText, Ui, Vec2};

use super::icons::Icon;
use super::widgets::{avatar, split_person};
use bevel_widgets::kit::paint::Crisp as _;

/// Widest a tooltip grows before its text wraps.
const MAX_WIDTH: f32 = 320.0;
/// Narrowest a tooltip with figures is: the values line up on its right edge.
const FIGURES_MIN_WIDTH: f32 = 220.0;
/// A figure's row height.
const STAT_HEIGHT: f32 = 20.0;

/// How a figure's row is marked, as its chart draws it: a band or a bar (a
/// square), a point (a dot), a dashed line.
#[derive(Clone, Copy)]
#[cfg_attr(not(feature = "stats"), allow(dead_code))]
pub enum Swatch {
    Square(Color32),
    Dot(Color32),
    Dash(Color32),
}

/// A figure in a tooltip: its label on the left, its value lined up on the
/// right with the others, an optional muted note after it (the sample, say),
/// a swatch in its chart's colour before the label.
#[derive(Clone)]
#[must_use]
#[cfg_attr(not(feature = "stats"), allow(dead_code))]
pub struct Stat {
    swatch: Option<Swatch>,
    label: String,
    value: String,
    color: Option<Color32>,
    note: Option<String>,
    strong: bool,
}

#[cfg_attr(not(feature = "stats"), allow(dead_code))]
impl Stat {
    pub fn new(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            swatch: None,
            label: label.into(),
            value: value.into(),
            color: None,
            note: None,
            strong: false,
        }
    }

    /// A square in `color`: the figure's band or bar.
    pub fn square(mut self, color: Color32) -> Self {
        self.swatch = Some(Swatch::Square(color));
        self
    }

    /// A dot in `color`: the figure's point.
    pub fn dot(mut self, color: Color32) -> Self {
        self.swatch = Some(Swatch::Dot(color));
        self
    }

    /// A dash in `color`: the figure's dashed line.
    pub fn dash(mut self, color: Color32) -> Self {
        self.swatch = Some(Swatch::Dash(color));
        self
    }

    /// The value in `color` (a good or a bad sign) instead of the text's.
    pub fn color(mut self, color: Color32) -> Self {
        self.color = Some(color);
        self
    }

    /// A muted note after the value: what it stands on.
    pub fn note(mut self, note: impl Into<String>) -> Self {
        let note = note.into();
        if !note.is_empty() {
            self.note = Some(note);
        }
        self
    }

    /// A total or a result: its label in the text colour, under a rule when
    /// other figures come before it.
    pub fn strong(mut self) -> Self {
        self.strong = true;
        self
    }
}

#[derive(Clone)]
enum Part {
    /// An id pill (`!12`, `#34`) and a title.
    Item {
        id: String,
        title: String,
    },
    Person(String),
    Pair(String, String),
    Title(String),
    Text(String),
    /// A line led by a colored dot.
    Dot(Color32, String),
    /// Code-like text: a path, a branch, a URL, a command.
    Mono(String),
    /// A muted line under the title: the period, the scope.
    Subtitle(String),
    /// A muted caveat, smaller than the text.
    Note(String),
    /// Figures lined up in a table (the stats page's, for now).
    #[cfg_attr(not(feature = "stats"), allow(dead_code))]
    Stats(Vec<Stat>),
    /// Shares as one stacked bar, each in its colour.
    #[cfg_attr(not(feature = "stats"), allow(dead_code))]
    Bar(Vec<(f32, Color32)>),
    Chips(Vec<(String, Tone)>),
    /// A moment to the minute: the day in words, then the time and its zone.
    Moment {
        date: String,
        time: String,
        zone: String,
    },
}

/// A tooltip's content, laid out top-down; shown with [`Tip::show`].
#[derive(Clone, Default)]
#[must_use]
pub struct Tip {
    parts: Vec<Part>,
    key: Option<String>,
    hint: Option<String>,
}

impl Tip {
    pub fn new() -> Self {
        Self::default()
    }

    /// An MR: its `!id` pill and its title, whole.
    pub fn mr(self, id: impl std::fmt::Display, title: &str) -> Self {
        self.item(format!("!{id}"), title)
    }

    /// A ticket: its `#id` pill and its subject, whole.
    pub fn ticket(self, id: impl std::fmt::Display, subject: &str) -> Self {
        self.item(format!("#{id}"), subject)
    }

    /// Any id pill (a commit's short sha…) and a title.
    pub fn item(mut self, id: String, title: &str) -> Self {
        self.parts.push(Part::Item {
            id,
            title: title.to_string(),
        });
        self
    }

    /// A person, from a "Full Name (@login)" string: avatar, name, handle.
    pub fn person(mut self, display: &str) -> Self {
        self.parts.push(Part::Person(display.to_string()));
        self
    }

    /// Two people, "from → to", from "Full Name (@login)" strings.
    pub fn pair(mut self, from: &str, to: &str) -> Self {
        self.parts
            .push(Part::Pair(from.to_string(), to.to_string()));
        self
    }

    /// A semibold line: what the tooltip is about.
    pub fn title(mut self, text: impl Into<String>) -> Self {
        self.parts.push(Part::Title(text.into()));
        self
    }

    /// A line of explanation, wrapped. Alone, it reads in the text color; under
    /// a title, in the secondary one.
    pub fn text(mut self, text: impl Into<String>) -> Self {
        let text = text.into();
        if !text.is_empty() {
            self.parts.push(Part::Text(text));
        }
        self
    }

    /// A title over its explanation, from "title\nexplanation" text; a single
    /// line stays plain text.
    pub fn lines(self, text: &str) -> Self {
        match text.split_once('\n') {
            Some((title, rest)) => self.title(title).text(rest.trim()),
            None => self.text(text),
        }
    }

    /// A line led by a dot in `color`.
    pub fn dot(mut self, color: Color32, text: impl Into<String>) -> Self {
        self.parts.push(Part::Dot(color, text.into()));
        self
    }

    /// Code-like text in the monospace face: a path, a branch, a URL, a command.
    pub fn mono(mut self, text: impl Into<String>) -> Self {
        self.parts.push(Part::Mono(text.into()));
        self
    }

    /// A label and its value, as a plain [`Stat`].
    #[cfg_attr(not(feature = "stats"), allow(dead_code))]
    pub fn fact(self, label: impl Into<String>, value: impl Into<String>) -> Self {
        self.stat(Stat::new(label, value))
    }

    /// A figure; figures added one after another share a table, their values
    /// lined up on the right.
    #[cfg_attr(not(feature = "stats"), allow(dead_code))]
    pub fn stat(mut self, stat: Stat) -> Self {
        match self.parts.last_mut() {
            Some(Part::Stats(rows)) => rows.push(stat),
            _ => self.parts.push(Part::Stats(vec![stat])),
        }
        self
    }

    /// A muted line right under the title: the period, the scope.
    #[cfg_attr(not(feature = "stats"), allow(dead_code))]
    pub fn subtitle(mut self, text: impl Into<String>) -> Self {
        self.parts.push(Part::Subtitle(text.into()));
        self
    }

    /// A caveat in small muted text: too few to tell, how it is counted.
    #[cfg_attr(not(feature = "stats"), allow(dead_code))]
    pub fn note(mut self, text: impl Into<String>) -> Self {
        let text = text.into();
        if !text.is_empty() {
            self.parts.push(Part::Note(text));
        }
        self
    }

    /// Shares as one stacked bar across the tooltip, each in its colour; the
    /// shares need not add up to one.
    #[cfg_attr(not(feature = "stats"), allow(dead_code))]
    pub fn bar(mut self, shares: impl IntoIterator<Item = (f64, Color32)>) -> Self {
        let shares: Vec<(f32, Color32)> = shares
            .into_iter()
            .filter(|(share, _)| *share > 0.0)
            .map(|(share, color)| (share as f32, color))
            .collect();
        if !shares.is_empty() {
            self.parts.push(Part::Bar(shares));
        }
        self
    }

    /// A tone chip; chips added one after another share a row.
    pub fn chip(mut self, text: impl Into<String>, tone: Tone) -> Self {
        let chip = (text.into(), tone);
        match self.parts.last_mut() {
            Some(Part::Chips(chips)) => chips.push(chip),
            _ => self.parts.push(Part::Chips(vec![chip])),
        }
        self
    }

    /// When `at` was, in the machine's time zone: the day in words, then the
    /// time and the zone ("14:32 · UTC+1, local time").
    pub fn moment(mut self, at: chrono::DateTime<chrono::Utc>) -> Self {
        use chrono::Offset;
        let local = at.with_timezone(&chrono::Local);
        let offset = local.offset().fix().local_minus_utc();
        self.parts.push(Part::Moment {
            date: super::widgets::long_date(local.date_naive(), true),
            time: local.format("%H:%M").to_string(),
            zone: format!(
                "{}, {}",
                super::widgets::utc_offset(offset),
                crate::i18n::tl("local time")
            ),
        });
        self
    }

    /// The keyboard shortcut, as a key's cap at the end of the first line.
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// What a click does, under a rule at the bottom.
    pub fn hint(mut self, text: impl Into<String>) -> Self {
        self.hint = Some(text.into());
        self
    }

    /// Plain text, its trailing "(K)" shortcut as a key cap: "Settings (,)".
    pub fn plain(text: &str) -> Self {
        match split_key(text) {
            Some((text, key)) => Self::new().text(text).key(key),
            None => Self::new().text(text),
        }
    }

    /// What the tooltip says, as one line of text ("·" between its parts):
    /// for tests to read it.
    #[cfg(test)]
    pub fn plain_text(&self) -> String {
        let mut out: Vec<String> = Vec::new();
        for part in &self.parts {
            match part {
                Part::Item { id, title } => out.push(format!("{id} {title}")),
                Part::Person(text)
                | Part::Title(text)
                | Part::Text(text)
                | Part::Dot(_, text)
                | Part::Mono(text)
                | Part::Subtitle(text)
                | Part::Note(text) => out.push(text.clone()),
                Part::Pair(from, to) => out.push(format!("{from} → {to}")),
                Part::Stats(rows) => out.extend(rows.iter().map(|r| {
                    let mut row = format!("{} {}", r.label, r.value);
                    if let Some(note) = &r.note {
                        row = format!("{row} ({note})");
                    }
                    row
                })),
                Part::Bar(_) => {}
                Part::Chips(chips) => out.extend(chips.iter().map(|(text, _)| text.clone())),
                Part::Moment { date, time, zone } => out.push(format!("{date} {time} {zone}")),
            }
        }
        out.extend(self.key.iter().cloned());
        out.extend(self.hint.iter().cloned());
        out.join(" · ")
    }

    /// Attaches the tooltip to `response`.
    pub fn show(self, response: Response) -> Response {
        response.on_hover_ui(move |ui| self.ui(ui))
    }

    /// Attaches the tooltip to `response`, beside the pointer and at once (no
    /// delay, still shown while the pointer moves): for a chart read by
    /// sweeping across it.
    #[cfg_attr(not(feature = "stats"), allow(dead_code))]
    pub fn show_at_pointer(self, response: Response) -> Response {
        if response.hovered() {
            egui::Tooltip::for_widget(&response)
                .at_pointer()
                .gap(12.0)
                .show(move |ui| self.ui(ui));
        }
        response
    }

    /// Attaches the tooltip to `response`, shown while it is disabled.
    pub fn show_disabled(self, response: Response) -> Response {
        response.on_disabled_hover_ui(move |ui| self.ui(ui))
    }

    /// The width of a tooltip with figures or a bar, its table's natural one
    /// within bounds, for its text to wrap to and its values to line up on;
    /// none for a tooltip of words alone, which takes what its text needs.
    fn table_width(&self, ui: &Ui, theme: &Theme) -> Option<f32> {
        let mut table = None;
        for part in &self.parts {
            match part {
                Part::Stats(rows) => {
                    let w = Columns::measure(ui, theme, rows).total();
                    table = Some(table.unwrap_or(0.0_f32).max(w));
                }
                Part::Bar(_) => table = Some(table.unwrap_or(0.0_f32)),
                _ => {}
            }
        }
        table.map(|w| w.clamp(FIGURES_MIN_WIDTH, MAX_WIDTH))
    }

    fn ui(self, ui: &mut Ui) {
        let theme = Theme::get(ui.ctx());
        let width = self.table_width(ui, &theme);
        // The popup frame brings 6 points; this makes it 12 × 10.
        egui::Frame::new()
            .inner_margin(Margin::symmetric(6, 4))
            .show(ui, |ui| {
                match width {
                    Some(width) => {
                        ui.set_min_width(width);
                        ui.set_max_width(width);
                    }
                    None => ui.set_max_width(MAX_WIDTH),
                }
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 7.0);
                let mut key = self.key.as_deref();
                for (i, part) in self.parts.iter().enumerate() {
                    let lead = i == 0;
                    if let Some(k) = key.take_if(|_| lead) {
                        ui.horizontal(|ui| {
                            part_ui(ui, &theme, part, lead);
                            ui.add_space(4.0);
                            key_cap(ui, &theme, k);
                        });
                    } else {
                        part_ui(ui, &theme, part, lead);
                    }
                }
                if let Some(k) = key {
                    key_cap(ui, &theme, k);
                }
                if let Some(hint) = &self.hint {
                    if !self.parts.is_empty() {
                        ui.add_space(1.0);
                        let width = ui.min_rect().width().max(120.0);
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(width, 1.0), egui::Sense::hover());
                        ui.painter().hairline_h(
                            rect.x_range(),
                            rect.center().y,
                            theme.palette.border_soft,
                        );
                    }
                    ui.label(
                        RichText::new(hint)
                            .size(theme.text_size - 2.0)
                            .color(theme.palette.text_muted),
                    );
                }
            });
    }
}

/// `text` without its trailing shortcut, and the shortcut: "Settings (,)",
/// "Flag (Space)", "取消标记（空格）". Only one character or a named key counts,
/// so "To review (me)" stays whole.
pub(super) fn split_key(text: &str) -> Option<(&str, &str)> {
    const NAMED: [&str; 18] = [
        "Space",
        "Espace",
        "Espacio",
        "Espaço",
        "Leertaste",
        "空格",
        "Spacja",
        "Пробіл",
        "Del",
        "Suppr",
        "Supr",
        "Entf",
        "Enter",
        "Entrée",
        "Esc",
        "Échap",
        "Tab",
        "Ctrl",
    ];
    let (open, close) = if text.ends_with('）') {
        ('（', '）')
    } else {
        ('(', ')')
    };
    let body = text.strip_suffix(close)?;
    let at = body.rfind(open)?;
    let key = &body[at + open.len_utf8()..];
    let rest = body[..at].trim_end();
    let named = NAMED.iter().any(|n| key == *n || key.starts_with("Ctrl+"));
    (!rest.is_empty() && (key.chars().count() == 1 || named)).then_some((rest, key))
}

/// The tooltip of `self`, in the app's look.
pub trait TipExt {
    /// Plain text; a trailing "(K)" shortcut shows as a key cap.
    fn tip(self, text: impl AsRef<str>) -> Response;
    /// [`TipExt::tip`], shown while the widget is disabled.
    fn tip_disabled(self, text: impl AsRef<str>) -> Response;
    /// "title\nexplanation" text as a title over its explanation.
    fn tip_lines(self, text: impl AsRef<str>) -> Response;
    /// A tooltip built with [`Tip`].
    fn rich(self, tip: Tip) -> Response;
    /// [`TipExt::rich`] beside the pointer, at once: see [`Tip::show_at_pointer`].
    #[cfg_attr(not(feature = "stats"), allow(dead_code))]
    fn rich_at_pointer(self, tip: Tip) -> Response;
}

impl TipExt for Response {
    fn tip(self, text: impl AsRef<str>) -> Response {
        Tip::plain(text.as_ref()).show(self)
    }

    fn tip_disabled(self, text: impl AsRef<str>) -> Response {
        Tip::plain(text.as_ref()).show_disabled(self)
    }

    fn tip_lines(self, text: impl AsRef<str>) -> Response {
        Tip::new().lines(text.as_ref()).show(self)
    }

    fn rich(self, tip: Tip) -> Response {
        tip.show(self)
    }

    fn rich_at_pointer(self, tip: Tip) -> Response {
        tip.show_at_pointer(self)
    }
}

fn semibold_label(ui: &mut Ui, theme: &Theme, text: &str) {
    ui.add(
        egui::Label::new(
            RichText::new(text)
                .font(fonts::semibold(theme.text_size - 0.5))
                .color(theme.palette.text),
        )
        .wrap(),
    );
}

fn part_ui(ui: &mut Ui, theme: &Theme, part: &Part, lead: bool) {
    match part {
        Part::Item { id, title } => {
            ui.horizontal_top(|ui| {
                // The id pill on the content ground: the tooltip is itself raised.
                let tone = Tone {
                    bg: theme.palette.content,
                    fg: theme.palette.text,
                };
                ui.add(bevel_widgets::kit::Badge::new(id, tone).mono());
                if !title.is_empty() {
                    semibold_label(ui, theme, title);
                }
            });
        }
        Part::Person(display) => {
            let (name, handle) = split_person(display);
            let name = name.trim_start_matches('@');
            ui.horizontal(|ui| {
                avatar(ui, theme, name, 26.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(
                        RichText::new(name)
                            .font(fonts::semibold(theme.text_size - 0.5))
                            .color(theme.palette.text),
                    );
                    if let Some(handle) = handle {
                        ui.label(
                            RichText::new(format!("@{handle}"))
                                .size(theme.text_size - 2.0)
                                .color(theme.palette.text_muted),
                        );
                    }
                });
            });
        }
        Part::Pair(from, to) => {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (i, display) in [from, to].into_iter().enumerate() {
                    if i == 1 {
                        ui.label(
                            RichText::new("→")
                                .size(theme.text_size)
                                .color(theme.palette.text_muted),
                        );
                    }
                    let name = split_person(display).0;
                    avatar(ui, theme, name, 20.0);
                    ui.label(
                        RichText::new(name)
                            .font(fonts::semibold(theme.text_size - 0.5))
                            .color(theme.palette.text),
                    );
                }
            });
        }
        Part::Title(text) => semibold_label(ui, theme, text),
        Part::Text(text) => {
            let color = if lead {
                theme.palette.text
            } else {
                theme.palette.text_secondary
            };
            ui.add(
                egui::Label::new(RichText::new(text).size(theme.text_size - 1.0).color(color))
                    .wrap(),
            );
        }
        Part::Dot(color, text) => {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.vertical(|ui| {
                    ui.add_space(5.0);
                    super::widgets::dot(ui, *color, 7.0);
                });
                ui.add(
                    egui::Label::new(
                        RichText::new(text)
                            .size(theme.text_size - 1.0)
                            .color(theme.palette.text_secondary),
                    )
                    .wrap(),
                );
            });
        }
        Part::Mono(text) => {
            egui::Frame::new()
                .fill(theme.palette.content)
                .corner_radius(CornerRadius::same(theme.radii.small))
                .inner_margin(Margin::symmetric(7, 4))
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(text)
                                .font(FontId::monospace(theme.text_size - 2.0))
                                .color(theme.palette.text),
                        )
                        .wrap_mode(egui::TextWrapMode::Wrap),
                    );
                });
        }
        Part::Subtitle(text) => {
            // Close under the title it qualifies.
            ui.add_space(-5.0);
            ui.add(
                egui::Label::new(
                    RichText::new(text)
                        .size(theme.text_size - 2.0)
                        .color(theme.palette.text_muted),
                )
                .wrap(),
            );
        }
        Part::Note(text) => {
            ui.add(
                egui::Label::new(
                    RichText::new(text)
                        .size(theme.text_size - 2.0)
                        .color(theme.palette.text_muted),
                )
                .wrap(),
            );
        }
        Part::Stats(rows) => stats_ui(ui, theme, rows),
        Part::Bar(shares) => bar_ui(ui, theme, shares),
        Part::Moment { date, time, zone } => {
            let icon_line = |ui: &mut Ui, icon: Icon, add: &mut dyn FnMut(&mut Ui)| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 7.0;
                    let size = theme.text_size;
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
                    super::icons::paint(ui.painter(), rect, icon, theme.palette.text_muted);
                    add(ui);
                });
            };
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                icon_line(ui, Icon::Calendar, &mut |ui| {
                    ui.label(
                        RichText::new(date)
                            .font(fonts::medium(theme.text_size - 0.5))
                            .color(if lead {
                                theme.palette.text
                            } else {
                                theme.palette.text_secondary
                            }),
                    );
                });
                icon_line(ui, Icon::Clock, &mut |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(
                        RichText::new(time)
                            .font(fonts::semibold(theme.text_size - 0.5))
                            .color(theme.palette.text),
                    );
                    ui.label(
                        RichText::new(zone)
                            .size(theme.text_size - 2.0)
                            .color(theme.palette.text_muted),
                    );
                });
            });
        }
        Part::Chips(chips) => {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (text, tone) in chips {
                    ui.add(bevel_widgets::kit::Badge::new(text, *tone));
                }
            });
        }
    }
}

/// The columns of a table of figures: the swatches, the labels, the values
/// (right-aligned), the notes.
struct Columns {
    swatch: f32,
    label: f32,
    value: f32,
    note: f32,
}

impl Columns {
    const GAP: f32 = 24.0;
    const NOTE_GAP: f32 = 6.0;
    const SWATCH: f32 = 16.0;

    /// After the notes: a note measured to the point is clipped by the
    /// popup's edge.
    const SLACK: f32 = 4.0;

    fn measure(ui: &Ui, theme: &Theme, rows: &[Stat]) -> Self {
        let width = |text: &str, font: FontId| {
            ui.fonts_mut(|f| {
                f.layout_no_wrap(text.to_string(), font, Color32::WHITE)
                    .size()
                    .x
            })
        };
        let mut columns = Self {
            swatch: 0.0,
            label: 0.0,
            value: 0.0,
            note: 0.0,
        };
        for row in rows {
            if row.swatch.is_some() {
                columns.swatch = Self::SWATCH;
            }
            columns.label = columns.label.max(width(&row.label, label_font(theme, row)));
            columns.value = columns.value.max(width(&row.value, value_font(theme)));
            if let Some(note) = &row.note {
                columns.note = columns
                    .note
                    .max(width(note, note_font(theme)) + Self::NOTE_GAP);
            }
        }
        columns
    }

    fn total(&self) -> f32 {
        self.swatch + self.label + Self::GAP + self.value + self.note + Self::SLACK
    }
}

fn label_font(theme: &Theme, row: &Stat) -> FontId {
    if row.strong {
        fonts::semibold(theme.text_size - 1.0)
    } else {
        FontId::proportional(theme.text_size - 1.0)
    }
}

fn value_font(theme: &Theme) -> FontId {
    fonts::semibold(theme.text_size - 1.0)
}

fn note_font(theme: &Theme) -> FontId {
    FontId::proportional(theme.text_size - 2.0)
}

/// Figures as a table across the tooltip: a swatch, the label, the value on
/// the right edge (before the notes' column), a total under a rule.
fn stats_ui(ui: &mut Ui, theme: &Theme, rows: &[Stat]) {
    let columns = Columns::measure(ui, theme, rows);
    let width = ui.available_width().max(columns.total());
    // A strong row under others brings its rule and room around it.
    let rule = 7.0;
    let ruled = |i: usize, row: &Stat| row.strong && i > 0;
    let height: f32 = rows
        .iter()
        .enumerate()
        .map(|(i, r)| STAT_HEIGHT + if ruled(i, r) { rule } else { 0.0 })
        .sum();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::hover());
    let painter = ui.painter();
    let value_right = rect.right() - columns.note - Columns::SLACK;
    let mut top = rect.top();
    for (i, row) in rows.iter().enumerate() {
        if ruled(i, row) {
            painter.hairline_h(rect.x_range(), top + rule / 2.0, theme.palette.border_soft);
            top += rule;
        }
        let y = top + STAT_HEIGHT / 2.0;
        let mut x = rect.left();
        if let Some(swatch) = row.swatch {
            let at = egui::pos2(x + 4.0, y);
            match swatch {
                Swatch::Square(color) => {
                    painter.rect_filled(
                        egui::Rect::from_center_size(at, Vec2::splat(8.0)),
                        CornerRadius::same(2),
                        color,
                    );
                }
                Swatch::Dot(color) => {
                    painter.circle_filled(at, 4.0, color);
                }
                Swatch::Dash(color) => {
                    for dx in [-4.0, 1.5] {
                        painter.line_segment(
                            [egui::pos2(at.x + dx, y), egui::pos2(at.x + dx + 3.0, y)],
                            egui::Stroke::new(2.0, color),
                        );
                    }
                }
            }
        }
        x += columns.swatch;
        let (label_color, value_color) = if row.strong {
            (theme.palette.text, row.color.unwrap_or(theme.palette.text))
        } else {
            (
                theme.palette.text_secondary,
                row.color.unwrap_or(theme.palette.text),
            )
        };
        painter.text(
            egui::pos2(x, y),
            egui::Align2::LEFT_CENTER,
            &row.label,
            label_font(theme, row),
            label_color,
        );
        painter.text(
            egui::pos2(value_right, y),
            egui::Align2::RIGHT_CENTER,
            &row.value,
            value_font(theme),
            value_color,
        );
        if let Some(note) = &row.note {
            painter.text(
                egui::pos2(value_right + Columns::NOTE_GAP, y),
                egui::Align2::LEFT_CENTER,
                note,
                note_font(theme),
                theme.palette.text_muted,
            );
        }
        top += STAT_HEIGHT;
    }
}

/// Shares as one rounded bar across the tooltip, a hair of the ground
/// between them.
fn bar_ui(ui: &mut Ui, theme: &Theme, shares: &[(f32, Color32)]) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 6.0), egui::Sense::hover());
    let total: f32 = shares.iter().map(|(share, _)| share).sum();
    if total <= 0.0 {
        return;
    }
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(3), theme.palette.content);
    let gap = 2.0;
    let room = rect.width() - gap * (shares.len() - 1) as f32;
    let mut x = rect.left();
    for (i, (share, color)) in shares.iter().enumerate() {
        let w = room * share / total;
        let last = i + 1 == shares.len();
        let part = egui::Rect::from_min_max(
            egui::pos2(x, rect.top()),
            egui::pos2(if last { rect.right() } else { x + w }, rect.bottom()),
        );
        let radius = CornerRadius {
            nw: if i == 0 { 3 } else { 0 },
            sw: if i == 0 { 3 } else { 0 },
            ne: if last { 3 } else { 0 },
            se: if last { 3 } else { 0 },
        };
        painter.rect_filled(part, radius, *color);
        x += w + gap;
    }
}

/// A key's cap, as the shortcuts dialog draws it ([`bevel_widgets::kit::Keycap`]).
fn key_cap(ui: &mut Ui, _theme: &Theme, key: &str) {
    ui.add(bevel_widgets::kit::Keycap::new(key));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn figures_in_a_row_share_one_table_and_empty_notes_are_dropped() {
        let tip = Tip::new()
            .title("05/12")
            .stat(Stat::new("Draft", "1").square(Color32::RED))
            .stat(Stat::new("Merged", "11").note("of 20"))
            .note("")
            .bar([(0.0, Color32::RED), (1.0, Color32::GREEN)])
            .stat(Stat::new("Still open", "8").strong());
        let tables: Vec<usize> = tip
            .parts
            .iter()
            .filter_map(|p| match p {
                Part::Stats(rows) => Some(rows.len()),
                _ => None,
            })
            .collect();
        // The bar between them starts a second table.
        assert_eq!(tables, vec![2, 1]);
        // A zero share leaves the bar.
        assert!(tip
            .parts
            .iter()
            .any(|p| matches!(p, Part::Bar(shares) if shares.len() == 1)));
        assert_eq!(
            tip.plain_text(),
            "05/12 · Draft 1 · Merged 11 (of 20) · Still open 8"
        );
    }

    #[test]
    fn shortcuts_come_off_the_end() {
        assert_eq!(split_key("Settings (,)"), Some(("Settings", ",")));
        assert_eq!(split_key("Flag (Space)"), Some(("Flag", "Space")));
        assert_eq!(
            split_key("Démarquer (Espace)"),
            Some(("Démarquer", "Espace"))
        );
        assert_eq!(split_key("取消标记（空格）"), Some(("取消标记", "空格")));
        assert_eq!(split_key("Oznacz (Spacja)"), Some(("Oznacz", "Spacja")));
        assert_eq!(
            split_key("Позначити (Пробіл)"),
            Some(("Позначити", "Пробіл"))
        );
        assert_eq!(split_key("To review (me)"), None);
        assert_eq!(split_key("Remove"), None);
        assert_eq!(split_key("(R)"), None);
    }
}
