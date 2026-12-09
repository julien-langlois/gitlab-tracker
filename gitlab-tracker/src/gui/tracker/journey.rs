//! The journey: one line per ticket, with its status in the tracker, its MRs
//! placed on their way from draft to production, and the time spent against
//! the estimate. The tickets out of step with their code come first, tinted,
//! with what is wrong under their subject. Every line is the same height, so
//! only the lines in view are drawn.

use bevel_theme::{fonts, Theme, Tone};
use bevel_widgets::kit;
use egui::{Align2, Color32, CornerRadius, FontId, Rangef, Rect, Sense, Ui, Vec2};

use super::super::board::{inside, paint_text, row as list_row, row_rule};
use super::super::icons::{self, Icon};
use super::super::tip::{Tip, TipExt};
use super::super::tones;
use super::super::widgets::{avatar, card_frame, double_clicked, split_person};
use super::drift::{Drift, Drifting};
use super::{consumption_color, fraction_done, time_text, Picks, Row, RowMr};
use crate::app::App;
use crate::i18n::{tf, tl, tn};
use crate::models::{GitlabMrState, TrackedMr};
use bevel_widgets::kit::paint::Crisp as _;
use gitlab_tracker_core::MergeabilityStatus;

/// The height of a ticket's line.
pub(super) const ROW_HEIGHT: f32 = 52.0;
const HEADER_HEIGHT: f32 = 34.0;
const PAD: f32 = 14.0;
const AVATAR: f32 = 22.0;
/// The status column: as wide as the longest status, within these bounds.
const STATUS_MIN: f32 = 80.0;
const STATUS_MAX: f32 = 240.0;
/// A step's column: no wider than its MR chips need, no narrower than one.
const STAGE_MIN: f32 = 64.0;
const STAGE_MAX: f32 = 120.0;
/// The subject never gets narrower than this.
const TICKET_MIN: f32 = 200.0;
/// Nor wider than this: on a very wide window the steps stay by the subject,
/// the room left goes before the time.
const TICKET_MAX: f32 = 640.0;
const TIME_WIDTH: f32 = 116.0;
/// The widths measured from the text they hold: the longest status, the
/// "Log time" button in the window's language.
#[derive(Clone, Copy)]
struct Widths {
    status: f32,
    log: f32,
    /// The narrowest a step may be: its longest name, dot included.
    stage: f32,
}

/// The "Log time" button of a line: small, outlined, a clock before its label.
fn log_button<'a>(text: &'a str) -> kit::Button<'a> {
    kit::Button::new(text)
        .variant(kit::Variant::Secondary)
        .size(kit::ButtonSize::Small)
        .icon(|painter, rect, tint| icons::paint(painter, rect, Icon::Clock, tint))
}

/// The steps of an MR's way: draft, in review, then each tracked branch in
/// the flow's order (production last); "merged" alone when no branch is
/// tracked.
pub(super) struct Stages {
    branches: Vec<String>,
}

impl Stages {
    pub fn new(branches: &[String]) -> Self {
        Self {
            branches: branches.to_vec(),
        }
    }

    /// How many steps there are.
    pub fn count(&self) -> usize {
        2 + self.branches.len().max(1)
    }

    /// How far `mr` went: draft, in review, else the furthest tracked branch
    /// its changes are on (its target while that is not known yet). `None`
    /// for an MR closed unmerged: it is on no way.
    pub fn of(&self, app: &App, mr: &TrackedMr) -> Option<usize> {
        match mr.state {
            GitlabMrState::Closed => None,
            GitlabMrState::Opened if mr.mergeability == MergeabilityStatus::Draft => Some(0),
            GitlabMrState::Opened => Some(1),
            GitlabMrState::Merged => {
                let on = |b: &String| app.branch_presence(mr, b).is_some_and(|p| !p.is_missing());
                let furthest = self.branches.iter().rposition(on);
                let target = self.branches.iter().position(|b| *b == mr.target_branch);
                Some(2 + furthest.or(target).unwrap_or(0))
            }
        }
    }

    /// The step's name: "Draft", "In review", a branch's name.
    fn label(&self, stage: usize) -> String {
        match stage {
            0 => tl("Draft").to_owned(),
            1 => tl("In review").to_owned(),
            n => self
                .branches
                .get(n - 2)
                .cloned()
                .unwrap_or_else(|| tl("Merged").to_owned()),
        }
    }

    /// The step's tone: grey, amber, then blue to purple down the branches.
    fn tone(&self, theme: &Theme, stage: usize) -> Tone {
        let last = self.count() - 1;
        match stage {
            0 => theme.tones.gray,
            1 => theme.tones.amber,
            n if n == last && n > 2 => theme.tones.purple,
            2 => theme.tones.blue,
            _ => theme.tones.teal,
        }
    }
}

/// Where a line's columns go, across the list's width.
struct Columns {
    avatar: Rangef,
    ticket: Rangef,
    status: Rangef,
    stages: Vec<Rangef>,
    /// The "Log time" button's span.
    log: Rangef,
    time: Rangef,
}

impl Columns {
    /// The status takes what its longest label needs, the steps what is left
    /// past 45 % of the room for the subject (within their bounds); the
    /// subject gets the rest, up to [`TICKET_MAX`].
    fn new(x: Rangef, count: usize, widths: Widths) -> Self {
        let status_width = widths.status;
        let left = x.min + PAD;
        let right = x.max - PAD;
        let avatar = Rangef::new(left, left + AVATAR);
        let time = Rangef::new(right - TIME_WIDTH, right);
        let log = Rangef::new(time.min - 12.0 - widths.log, time.min - 12.0);
        // Between the avatar and the button: subject, status, steps, gaps.
        let room = log.min - 12.0 - (avatar.max + 10.0) - 12.0 - status_width - 8.0;
        // The subject keeps at least 45 % of the room: it is what reads.
        let subject = (room * 0.45).max(TICKET_MIN);
        let step = ((room - subject) / count as f32)
            .clamp(widths.stage, STAGE_MAX.max(widths.stage))
            // Short of room, the steps narrow rather than run into the button.
            .min(((room - TICKET_MIN) / count as f32).max(0.0));
        let ticket_width = (room - step * count as f32).clamp(TICKET_MIN, TICKET_MAX);
        let ticket = Rangef::new(avatar.max + 10.0, avatar.max + 10.0 + ticket_width);
        let status = Rangef::new(ticket.max + 12.0, ticket.max + 12.0 + status_width);
        let stages = (0..count)
            .map(|i| {
                let from = status.max + 8.0 + step * i as f32;
                Rangef::new(from, from + step)
            })
            .collect();
        Self {
            avatar,
            ticket,
            status,
            stages,
            log,
            time,
        }
    }
}

/// The narrowest a step's column may be: its name and dot whole, within
/// [`STAGE_MIN`] and [`STAGE_MAX`].
fn stage_width(ui: &Ui, theme: &Theme, stages: &Stages) -> f32 {
    let font = fonts::medium(theme.text_size - 2.0);
    (0..stages.count())
        .map(|i| {
            ui.painter()
                .layout_no_wrap(stages.label(i), font.clone(), Color32::PLACEHOLDER)
                .size()
                .x
                // The dot before it, a gap before the next.
                + 26.0
        })
        .fold(STAGE_MIN, f32::max)
        .min(STAGE_MAX)
}

/// The status column's width: its longest status badge, or its name.
fn status_width(ui: &Ui, theme: &Theme, rows: &[Row]) -> f32 {
    let measure = |text: &str, font: FontId| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER)
            .size()
            .x
    };
    let badge = FontId::proportional(theme.text_size - 1.5);
    let widest = rows
        .iter()
        .map(|r| measure(&r.ticket.status, badge.clone()) + 18.0)
        .fold(0.0, f32::max);
    let name = measure(
        &tl("Status").to_uppercase(),
        fonts::medium(theme.text_size - 2.0),
    );
    widest.max(name).clamp(STATUS_MIN, STATUS_MAX)
}

/// What a drift says, in its tone.
fn drift_line(theme: &Theme, drift: &Drifting, production: &str) -> (String, Color32) {
    let tone = match drift.drift {
        Drift::ClosedMrOpen(_) => theme.tones.red,
        Drift::ClosedNotShipped(_) => theme.tones.orange,
        Drift::ShippedStillOpen(_) => theme.tones.blue,
    };
    (drift.text(production), tone.fg)
}

/// The rows to draw, the tickets out of step first (the most pressing on
/// top), then the others in the list's order; each with its drift.
fn ordered<'a>(rows: &'a [Row], drifting: &'a [Drifting]) -> Vec<(&'a Row, Option<&'a Drifting>)> {
    let mut lines: Vec<(&Row, Option<usize>)> = rows
        .iter()
        .map(|r| (r, drifting.iter().position(|d| d.ticket.id == r.ticket.id)))
        .collect();
    lines.sort_by_key(|(_, d)| d.unwrap_or(usize::MAX));
    lines
        .into_iter()
        .map(|(r, d)| (r, d.map(|i| &drifting[i])))
        .collect()
}

#[allow(clippy::too_many_arguments, reason = "the page's state, read once")]
pub(super) fn view(
    ui: &mut Ui,
    theme: &Theme,
    rows: &[Row],
    stages: &Stages,
    drifting: &[Drifting],
    production: &str,
    selected: Option<usize>,
    picks: &mut Picks,
) {
    let lines = ordered(rows, drifting);
    card_frame(ui, theme)
        .inner_margin(egui::Margin::same(4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let widths = Widths {
                status: status_width(ui, theme, rows),
                log: log_button(tl("Log time")).width(ui),
                stage: stage_width(ui, theme, stages),
            };
            header(ui, theme, stages, widths);
            egui::ScrollArea::vertical().auto_shrink(false).show_rows(
                ui,
                ROW_HEIGHT,
                lines.len(),
                |ui, range| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for i in range {
                        let (row, drift) = lines[i];
                        let drift = drift.map(|d| drift_line(theme, d, production));
                        line(
                            ui,
                            theme,
                            row,
                            drift,
                            (stages, widths),
                            selected,
                            i > 0,
                            picks,
                        );
                    }
                },
            );
        });
}

/// The columns' names over the lines: each step with its tone's dot.
fn header(ui: &mut Ui, theme: &Theme, stages: &Stages, widths: Widths) {
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), HEADER_HEIGHT),
        Sense::hover(),
    );
    let cols = Columns::new(rect.x_range(), stages.count(), widths);
    let y = rect.center().y;
    let font = fonts::medium(theme.text_size - 2.0);
    let color = theme.palette.text_secondary;
    let caps = |s: &str| s.to_uppercase();
    paint_text(
        ui,
        egui::pos2(cols.avatar.min, y),
        Align2::LEFT_CENTER,
        &caps(tl("Ticket")),
        font.clone(),
        color,
        cols.ticket.max - cols.avatar.min,
    );
    paint_text(
        ui,
        egui::pos2(cols.status.min, y),
        Align2::LEFT_CENTER,
        &caps(tl("Status")),
        font.clone(),
        color,
        widths.status,
    );
    for (i, col) in cols.stages.iter().enumerate() {
        let tone = stages.tone(theme, i);
        ui.painter()
            .circle_filled(egui::pos2(col.min + 4.0, y), 3.5, tone.fg);
        paint_text(
            ui,
            egui::pos2(col.min + 12.0, y),
            Align2::LEFT_CENTER,
            &stages.label(i),
            font.clone(),
            color,
            col.span() - 14.0,
        );
    }
    paint_text(
        ui,
        egui::pos2(cols.time.max, y),
        Align2::RIGHT_CENTER,
        &caps(tl("Time")),
        font,
        color,
        TIME_WIDTH,
    );
    ui.painter()
        .hairline_h(rect.x_range(), rect.bottom(), theme.palette.border_soft);
}

/// One ticket's line. A click selects its MR (the chip clicked, else its
/// first), a double click opens the ticket, "+" logs time on it.
#[allow(clippy::too_many_arguments, reason = "one line of the page's state")]
fn line(
    ui: &mut Ui,
    theme: &Theme,
    row: &Row,
    drift: Option<(String, Color32)>,
    (stages, widths): (&Stages, Widths),
    selected: Option<usize>,
    rule: bool,
    picks: &mut Picks,
) {
    let ticket = &row.ticket;
    let held = row.holds(selected);
    let (rect, response) = list_row(ui, theme, ROW_HEIGHT, held);
    if drift.is_some() && !held && !response.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(theme.radii.medium),
            theme.tones.orange.bg.gamma_multiply(0.55),
        );
    }
    if rule {
        row_rule(ui, theme, rect);
    }
    let subject = format!("#{} {}", ticket.id, ticket.subject);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, subject.clone()));
    let cols = Columns::new(rect.x_range(), stages.count(), widths);
    let y = rect.center().y;

    if let Some(assignee) = &ticket.assignee {
        let mut child = inside(ui, Rect::from_x_y_ranges(cols.avatar, rect.y_range()));
        let (name, _) = split_person(assignee);
        avatar(&mut child, theme, name, AVATAR).rich(
            Tip::new()
                .person(assignee)
                .text(tf("Assigned to {name}", &[("name", name)])),
        );
    }

    // The id and subject, then what is out of step (else the type and count).
    let size = theme.text_size;
    let id = paint_text(
        ui,
        egui::pos2(cols.ticket.min, y - 9.0),
        Align2::LEFT_CENTER,
        &format!("#{}", ticket.id),
        FontId::monospace(size - 1.0),
        theme.palette.accent,
        80.0,
    );
    paint_text(
        ui,
        egui::pos2(cols.ticket.min + id + 8.0, y - 9.0),
        Align2::LEFT_CENTER,
        &ticket.subject,
        fonts::medium(size),
        theme.palette.text,
        cols.ticket.span() - id - 8.0,
    );
    let (second, color) = drift.unwrap_or_else(|| {
        let mut parts: Vec<String> = ticket.tracker_type.iter().cloned().collect();
        if row.mrs.len() > 1 {
            parts.push(tn(row.mrs.len() as u64, "{n} MR", "{n} MRs"));
        }
        (parts.join(" · "), theme.palette.text_secondary)
    });
    paint_text(
        ui,
        egui::pos2(cols.ticket.min, y + 10.0),
        Align2::LEFT_CENTER,
        &second,
        fonts::medium(size - 2.0),
        color,
        cols.ticket.span(),
    );

    let mut status = inside(ui, Rect::from_x_y_ranges(cols.status, rect.y_range()));
    let tone = tones::ticket_status(&ticket.status, &theme.tones);
    status.add(kit::Badge::new(&ticket.status, tone).pill());

    let mut chips = Vec::new();
    stage_track(ui, theme, row, &cols, y, stages, &mut chips);

    time_cell(ui, theme, ticket, &cols, y);

    let clicked_chip = chips.iter().find(|(r, _)| r.clicked()).map(|c| c.1);
    if let Some(index) = clicked_chip {
        picks.picked = Some(index);
    } else if response.clicked() {
        picks.picked = Some(row.pick(&[], None, selected));
    }
    if double_clicked(ui, &response, ("ticket", &ticket.id)) {
        picks.opened = Some(row.pick(&[], None, selected));
    }
    let mut cell = inside(ui, Rect::from_x_y_ranges(cols.log, rect.y_range()));
    if cell
        .add(log_button(tl("Log time")))
        .tip(tl("Log time… (L)"))
        .clicked()
    {
        picks.log_time = Some(row.mrs[0].index);
    }
}

/// The MRs on their steps, joined by a line from the least to the furthest
/// along. A step too narrow for its MRs shows the first and "+n".
fn stage_track(
    ui: &mut Ui,
    theme: &Theme,
    row: &Row,
    cols: &Columns,
    y: f32,
    stages: &Stages,
    chips: &mut Vec<(egui::Response, usize)>,
) {
    let placed: Vec<(usize, &RowMr)> = row
        .mrs
        .iter()
        .filter_map(|m| m.stage.map(|s| (s, m)))
        .collect();
    let (Some(lo), Some(hi)) = (
        placed.iter().map(|p| p.0).min(),
        placed.iter().map(|p| p.0).max(),
    ) else {
        return;
    };
    if hi > lo {
        let from = cols.stages[lo].min + 20.0;
        let to = cols.stages[hi].min + 20.0;
        ui.painter().rect_filled(
            Rect::from_x_y_ranges(Rangef::new(from, to), Rangef::new(y - 1.0, y + 1.0)),
            CornerRadius::same(1),
            theme.palette.border,
        );
    }
    let font = FontId::monospace(theme.text_size - 2.0);
    for (stage, col) in cols.stages.iter().enumerate() {
        let here: Vec<&RowMr> = placed
            .iter()
            .filter(|p| p.0 == stage)
            .map(|p| p.1)
            .collect();
        let tone = stages.tone(theme, stage);
        let mut x = col.min;
        for (n, mr) in here.iter().enumerate() {
            let galley = ui
                .painter()
                .layout_no_wrap(format!("!{}", mr.id), font.clone(), tone.fg);
            let width = galley.size().x + 12.0;
            let left = here.len() - n;
            // The last chip that fits leaves room for "+n" when more follow.
            let more = if left > 1 { 30.0 } else { 0.0 };
            if n > 0 && x + width + more > col.max - 4.0 {
                paint_text(
                    ui,
                    egui::pos2(x, y),
                    Align2::LEFT_CENTER,
                    &format!("+{left}"),
                    fonts::medium(theme.text_size - 2.0),
                    theme.palette.text_secondary,
                    30.0,
                );
                break;
            }
            let rect = Rect::from_min_size(egui::pos2(x, y - 11.0), Vec2::new(width, 22.0));
            let response = ui
                .interact(
                    rect,
                    ui.scope_id().with(("journey_mr", &mr.id)),
                    Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let border = if response.hovered() {
                tone.fg
            } else {
                Color32::TRANSPARENT
            };
            ui.painter()
                .crisp_frame(rect, CornerRadius::same(theme.radii.small), tone.bg, border);
            ui.painter()
                .galley(rect.center() - galley.size() / 2.0, galley, tone.fg);
            let label = format!("!{} {}", mr.id, mr.title);
            response
                .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.clone()));
            let response = response.rich(
                Tip::new()
                    .mr(&mr.id, &mr.title)
                    .dot(tone.fg, stages.label(stage))
                    .hint(tl("Click to select it")),
            );
            chips.push((response, mr.index));
            x += width + 4.0;
        }
    }
}

/// Spent / estimated, right-aligned, over a bar of the estimate used: amber
/// near it, red past it.
fn time_cell(
    ui: &mut Ui,
    theme: &Theme,
    ticket: &gitlab_tracker_core::LinkedTicket,
    cols: &Columns,
    y: f32,
) {
    let color = consumption_color(theme, ticket);
    let warn = color != theme.palette.accent;
    let text = match (ticket.time_spent, ticket.time_estimate) {
        (None, None) => tl("No time logged").to_owned(),
        (spent, estimate) => time_text(spent, estimate),
    };
    paint_text(
        ui,
        egui::pos2(cols.time.max, y - 7.0),
        Align2::RIGHT_CENTER,
        &text,
        fonts::medium(theme.text_size - 1.5),
        if warn {
            color
        } else {
            theme.palette.text_secondary
        },
        TIME_WIDTH,
    );
    let track = Rect::from_x_y_ranges(
        Rangef::new(cols.time.max - 100.0, cols.time.max),
        Rangef::new(y + 7.0, y + 11.0),
    );
    ui.painter()
        .rect_filled(track, CornerRadius::same(2), theme.palette.border_soft);
    if let Some(fraction) = fraction_done(ticket) {
        let mut done = track;
        done.set_right(track.left() + track.width() * fraction.clamp(0.0, 1.0));
        ui.painter().rect_filled(done, CornerRadius::same(2), color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_columns_follow_each_other_and_the_steps_stay_compact() {
        for width in [900.0, 1000.0, 1600.0, 3000.0] {
            for status in [STATUS_MIN, 160.0, STATUS_MAX] {
                let widths = Widths {
                    status,
                    log: 86.0,
                    stage: STAGE_MIN,
                };
                let c = Columns::new(Rangef::new(0.0, width), 5, widths);
                let at = format!("{width} wide, status {status}");
                assert!(c.ticket.span() >= TICKET_MIN - 0.5, "{at}");
                assert!(c.ticket.span() <= TICKET_MAX + 0.5, "{at}");
                assert!((c.status.span() - status).abs() < 0.01, "{at}");
                assert!(c.ticket.max < c.status.min, "{at}");
                assert!(c.status.max < c.stages[0].min, "{at}");
                for pair in c.stages.windows(2) {
                    assert!((pair[0].max - pair[1].min).abs() < 0.01, "{at}");
                }
                for s in &c.stages {
                    assert!(s.span() <= STAGE_MAX + 0.5, "{at}");
                    if width >= 1600.0 {
                        assert!(s.span() >= STAGE_MIN - 0.5, "{at}");
                    }
                }
                // The button comes after the steps, whatever the room.
                assert!(c.stages[4].max <= c.log.min + 0.5, "{at}");
                assert!(c.log.max < c.time.min, "{at}");
                assert!((c.log.span() - 86.0).abs() < 0.01, "{at}");
            }
        }
    }
}
