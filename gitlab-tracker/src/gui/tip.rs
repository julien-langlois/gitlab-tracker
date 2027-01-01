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
use egui::{Color32, Response, RichText, Ui, Vec2};

use super::hover_card;
use super::icons::Icon;
use super::widgets::{avatar, split_person};
use bevel_widgets::kit::{Figure, Tooltip};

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

#[cfg_attr(not(feature = "stats"), allow(dead_code))]
impl Stat {
    fn in_kit(self) -> Figure<'static> {
        let mut figure = Figure::new(self.label, self.value);
        figure = match self.swatch {
            Some(Swatch::Square(color)) => figure.square(color),
            Some(Swatch::Dot(color)) => figure.dot(color),
            Some(Swatch::Dash(color)) => figure.dash(color),
            None => figure,
        };
        if let Some(color) = self.color {
            figure = figure.color(color);
        }
        if let Some(note) = self.note {
            figure = figure.note(note);
        }
        if self.strong {
            figure.strong()
        } else {
            figure
        }
    }
}

#[derive(Clone)]
enum Part {
    /// An MR: its id without the "!", and its title.
    Mr {
        id: String,
        title: String,
    },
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
    /// About another project than the one shown.
    elsewhere: bool,
}

impl Tip {
    pub fn new() -> Self {
        Self::default()
    }

    /// An MR: its `!id` pill and its title, whole. Alone in the tooltip, its
    /// status, author, next step and threads follow (see [`hover_card`]).
    pub fn mr(mut self, id: impl std::fmt::Display, title: &str) -> Self {
        self.parts.push(Part::Mr {
            id: id.to_string(),
            title: title.to_string(),
        });
        self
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

    /// A person, from a "Full Name (@login)" string: avatar, name, handle. Alone
    /// in the tooltip, what waits on them follows (see [`hover_card`]).
    pub fn person(mut self, display: &str) -> Self {
        self.parts.push(Part::Person(display.to_string()));
        self
    }

    /// When `other`, what the tooltip is about belongs to another project than
    /// the one shown: nothing is added to it.
    pub fn elsewhere(mut self, other: bool) -> Self {
        self.elsewhere = other;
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
                Part::Mr { id, title } => out.push(format!("!{id} {title}")),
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
        self.with_details(&response).in_kit().show(response)
    }

    /// Adds what the project knows of the one MR or person the tooltip is
    /// about, while it is (about to be) shown; a fact the caller says already
    /// is left out.
    fn with_details(mut self, response: &Response) -> Self {
        if self.elsewhere || !(response.hovered() || response.has_focus()) {
            return self;
        }
        let mut mrs = self.parts.iter().filter_map(|p| match p {
            Part::Mr { id, title } => Some((id, title)),
            _ => None,
        });
        let mut people = self.parts.iter().filter_map(|p| match p {
            Part::Person(display) => Some(display),
            _ => None,
        });
        let (chips, facts) = match (mrs.next(), mrs.next(), people.next(), people.next()) {
            (Some((id, title)), None, ..) => {
                hover_card::mr(id, title, |card| (card.chips.clone(), card.facts.clone()))
            }
            (None, None, Some(display), None) => hover_card::person(display)
                .map(|card| (card.away.iter().cloned().collect(), card.facts.clone())),
            _ => None,
        }
        .unwrap_or_default();
        let said = |text: &str| {
            self.parts.iter().any(|p| match p {
                Part::Chips(chips) => chips.iter().any(|(chip, _)| chip == text),
                Part::Stats(rows) => rows.iter().any(|row| row.label == text),
                Part::Person(display) => split_person(display).0 == text,
                Part::Text(line) | Part::Dot(_, line) => line == text,
                _ => false,
            })
        };
        let chips: Vec<_> = chips.into_iter().filter(|(c, _)| !said(c)).collect();
        let facts: Vec<_> = facts
            .into_iter()
            .filter(|f| !said(&f.label) && !said(&f.value))
            .collect();
        for (text, tone) in chips {
            self = self.chip(text, tone);
        }
        facts.into_iter().fold(self, Self::stat)
    }

    /// Attaches the tooltip to `response`, beside the pointer and at once (no
    /// delay, still shown while the pointer moves): for a chart read by
    /// sweeping across it.
    #[cfg_attr(not(feature = "stats"), allow(dead_code))]
    pub fn show_at_pointer(self, response: Response) -> Response {
        self.in_kit().at_pointer().show(response)
    }

    /// Attaches the tooltip to `response`, shown while it is disabled.
    pub fn show_disabled(self, response: Response) -> Response {
        self.in_kit().show(response)
    }

    /// The kit's tooltip that says it: two people and a moment are the app's own.
    fn in_kit(self) -> Tooltip<'static> {
        let mut out = Tooltip::new();
        for (i, part) in self.parts.into_iter().enumerate() {
            out = match part {
                Part::Mr { id, title } => out.item(format!("!{id}"), title),
                Part::Item { id, title } => out.item(id, title),
                Part::Person(display) => {
                    let (name, handle) = split_person(&display);
                    let handle = handle.map(|h| format!("@{h}")).unwrap_or_default();
                    out.person(name.trim_start_matches('@').to_owned(), handle)
                }
                Part::Title(text) => out.title(text),
                Part::Text(text) => out.text(text),
                Part::Dot(color, text) => out.dot(color, text),
                Part::Mono(text) => out.mono(text),
                Part::Subtitle(text) => out.subtitle(text),
                Part::Note(text) => out.note(text),
                Part::Stats(rows) => rows
                    .into_iter()
                    .fold(out, |out, row| out.figure(row.in_kit())),
                Part::Bar(shares) => out.bar(shares),
                Part::Chips(chips) => chips
                    .into_iter()
                    .fold(out, |out, (text, tone)| out.badge(text, tone)),
                own @ (Part::Pair(..) | Part::Moment { .. }) => out.content(move |ui| {
                    let theme = Theme::get(ui.ctx());
                    part_ui(ui, &theme, &own, i == 0);
                }),
            };
        }
        if let Some(key) = self.key {
            out = out.key(key);
        }
        match self.hint {
            Some(hint) => out.hint(hint),
            None => out,
        }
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

/// The parts the kit has not: two people, a moment.
fn part_ui(ui: &mut Ui, theme: &Theme, part: &Part, lead: bool) {
    match part {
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
        _ => {}
    }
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
