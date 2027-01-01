//! The tracker page: the tickets linked to the listed MRs. On top, where they
//! stand (their statuses, the time used, how many agree with their code and
//! reached production) and where the time went; under it, each ticket on the
//! way of its MRs from draft to production (the journey), or a board of
//! columns by status. A row narrows to a GitLab milestone, GitLab's being the
//! one kept up to date. A click selects the MR, whose ticket the inspector
//! shows.

use bevel_theme::Theme;
use egui::{Align, CornerRadius, Layout, Margin, Rect, Sense, Ui, Vec2};
use gitlab_tracker_core::LinkedTicket;

use super::icons::{self, Icon};
use super::inspector::duration;
use super::tip::TipExt;
use super::widgets::{icon_toggle, muted, page_title};
use super::GuiApp;
use crate::actions::Action;
use crate::i18n::{tf, tl};
use crate::models::TrackedMr;
use bevel_widgets::kit::paint::Crisp as _;

mod board;
mod drift;
mod journey;
mod summary;
mod to_check;

/// A linked ticket with the listed MRs that reference it, in list order.
struct Row {
    ticket: LinkedTicket,
    mrs: Vec<RowMr>,
}

/// One MR under its ticket: its index in the list, id and title, how far it
/// went (a column of the journey; `None`: closed unmerged) and its GitLab
/// milestone with that milestone's due date.
struct RowMr {
    index: usize,
    id: String,
    title: String,
    stage: Option<usize>,
    milestone: Option<String>,
    due: Option<String>,
}

impl Row {
    /// Whether the selected MR is one of this ticket's.
    fn holds(&self, selected: Option<usize>) -> bool {
        self.mrs.iter().any(|m| Some(m.index) == selected)
    }

    /// The MR a click on the card picks: the one under the pointer, else the
    /// selected one if it is the ticket's, else the first.
    fn pick(
        &self,
        lines: &[(egui::Rect, usize)],
        at: Option<egui::Pos2>,
        selected: Option<usize>,
    ) -> usize {
        at.and_then(|at| lines.iter().find(|(r, _)| r.contains(at)).map(|l| l.1))
            .or(selected.filter(|_| self.holds(selected)))
            .unwrap_or(self.mrs[0].index)
    }
}

/// The GitLab milestone the page narrows its tickets to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    /// Every ticket.
    #[default]
    All,
    /// The tickets with an MR in this milestone.
    Milestone(String),
    /// The tickets none of whose MRs has a milestone.
    NoMilestone,
}

impl Scope {
    fn holds(&self, row: &Row) -> bool {
        match self {
            Scope::All => true,
            Scope::Milestone(title) => row
                .mrs
                .iter()
                .any(|m| m.milestone.as_deref() == Some(title.as_str())),
            Scope::NoMilestone => row.mrs.iter().all(|m| m.milestone.is_none()),
        }
    }

    /// Whether an MR (with no ticket) belongs to the scope.
    fn holds_mr(&self, mr: &TrackedMr) -> bool {
        match self {
            Scope::All => true,
            Scope::Milestone(title) => mr.milestone.as_deref() == Some(title.as_str()),
            Scope::NoMilestone => mr.milestone.is_none(),
        }
    }
}

/// The listed MRs with a ticket, one row per ticket, tickets in the order of
/// their first MR; `stage` says how far each MR went.
fn rows_by_ticket<'a>(
    mrs: impl Iterator<Item = (usize, &'a TrackedMr)>,
    stage: impl Fn(&TrackedMr) -> Option<usize>,
) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    for (index, mr) in mrs {
        let Some(ticket) = &mr.linked_ticket else {
            continue;
        };
        let line = RowMr {
            index,
            id: mr.id.clone(),
            title: mr.title.clone(),
            stage: stage(mr),
            milestone: mr.milestone.clone().filter(|m| !m.is_empty()),
            due: mr.milestone_due_date.clone(),
        };
        match rows.iter_mut().find(|r| r.ticket.id == ticket.id) {
            Some(row) => row.mrs.push(line),
            None => rows.push(Row {
                ticket: ticket.clone(),
                mrs: vec![line],
            }),
        }
    }
    rows
}

/// The milestones of the tickets' MRs, by due date (none last) then title,
/// each with its due date; then whether some ticket has none.
fn milestones_of(rows: &[Row]) -> (Vec<(String, Option<String>)>, bool) {
    let mut found: Vec<(String, Option<String>)> = Vec::new();
    for mr in rows.iter().flat_map(|r| &r.mrs) {
        let Some(title) = &mr.milestone else { continue };
        if !found.iter().any(|(t, _)| t == title) {
            found.push((title.clone(), mr.due.clone()));
        }
    }
    found.sort_by(|a, b| match (&a.1, &b.1) {
        (Some(x), Some(y)) => x.cmp(y).then(a.0.cmp(&b.0)),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => a.0.cmp(&b.0),
    });
    let none = rows.iter().any(|r| Scope::NoMilestone.holds(r));
    (found, none)
}

/// What the page's frame collects from a frame, acted on after it.
#[derive(Default)]
struct Picks {
    /// The MR clicked.
    picked: Option<usize>,
    /// The MR whose ticket was double-clicked: opened in the browser.
    opened: Option<usize>,
    /// The MR whose ticket gets time logged.
    log_time: Option<usize>,
    /// A ticket dropped on another column of the board.
    moved: Option<Move>,
}

pub fn page(g: &mut GuiApp, ui: &mut Ui) {
    let theme = g.theme;
    let selected = g.app.table_state.selected();
    let (production, branches) = super::milestones::flow_of(&g.app);
    let stages = journey::Stages::new(&branches);
    let all = rows_by_ticket(g.app.visible_mrs().enumerate(), |mr| stages.of(&g.app, mr));
    let (milestones, unplanned) = milestones_of(&all);
    // A milestone gone from the list (its MRs merged away, a filter) lets go.
    let scope = match &g.tracker_scope {
        Scope::Milestone(t) if !milestones.iter().any(|(m, _)| m == t) => Scope::All,
        Scope::NoMilestone if !unplanned => Scope::All,
        scope => scope.clone(),
    };
    let rows: Vec<Row> = all.into_iter().filter(|r| scope.holds(r)).collect();
    let drifting: Vec<drift::Drifting> = g
        .statuses
        .as_deref()
        .map_or_else(Vec::new, |statuses| {
            drift::drifts(&g.app, statuses, chrono::Utc::now())
        })
        .into_iter()
        .filter(|d| rows.iter().any(|r| r.ticket.id == d.ticket.id))
        .collect();
    let orphans = g
        .app
        .visible_mrs()
        .filter(|mr| mr.linked_ticket.is_none() && scope.holds_mr(mr))
        .count();
    let facts = summary::Facts::new(summary::Inputs {
        rows: &rows,
        scope: &scope,
        milestones: &milestones,
        closed: &g.app.milestones,
        statuses: g.statuses.as_deref(),
        drifting: &drifting,
        production: &production,
        last_stage: stages.count() - 1,
        orphans,
        today: chrono::Local::now().date_naive(),
    });
    let provider = g.app.tracker.as_ref().map_or("Tracker", |t| t.name());

    let mut picks = Picks::default();
    let mut tile = None;
    let board = g.tracker_board;
    let mut set_board = None;
    let mut set_scope = None;
    egui::Frame::new()
        .inner_margin(Margin::symmetric(24, 20))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                page_title(
                    ui,
                    &theme,
                    tl("Linked tickets"),
                    tf("{provider} · live from the list", &[("provider", provider)]),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let style = theme.icon_button();
                    if icon_toggle(ui, tl("Board"), Icon::Board, &style, 30.0, board).clicked() {
                        set_board = Some(true);
                    }
                    if icon_toggle(ui, tl("Journey"), Icon::List, &style, 30.0, !board).clicked() {
                        set_board = Some(false);
                    }
                    if !milestones.is_empty() {
                        ui.add_space(12.0);
                        set_scope = summary::scope_picker(ui, &scope, &milestones, unplanned);
                    }
                    ui.add_space(12.0);
                    super::delivery_note::button_and_panel(g, ui, None);
                });
            });
            ui.add_space(16.0);
            to_check::card(g, ui);
            if rows.is_empty() {
                ui.add_space(32.0);
                ui.vertical_centered(|ui| {
                    ui.label(muted(
                        &theme,
                        tl("No listed merge request references a ticket."),
                    ));
                });
                return;
            }
            tile = summary::show(ui, &theme, &facts);
            ui.add_space(18.0);
            if board {
                let columns = board::columns(&rows, g.statuses.as_deref());
                let movable = g.app.ticket_transitioner.is_some();
                board::view(ui, &theme, &rows, &columns, movable, selected, &mut picks);
            } else {
                journey::view(
                    ui,
                    &theme,
                    &rows,
                    &stages,
                    &drifting,
                    &production,
                    selected,
                    &mut picks,
                );
            }
        });
    if let Some(board) = set_board {
        g.tracker_board = board;
    }
    if let Some(scope) = set_scope {
        g.tracker_scope = scope;
    }
    if let Some((key, label)) = tile {
        g.focus_on(key, tl(label));
    }
    let Picks {
        picked,
        opened,
        log_time,
        moved,
    } = picks;
    if let Some(index) = opened.or(picked).or(log_time) {
        g.app.table_state.select(Some(index));
        g.app.layout.inspector.reset();
    }
    if opened.is_some() {
        g.pending.push(Action::OpenSelectedTicket);
    }
    if log_time.is_some() {
        g.pending.push(Action::OpenLogTime);
    }
    if let Some(m) = moved {
        g.move_ticket(m.ticket, m.target, m.label);
    }
    g.ensure_statuses();
}

/// A ticket dropped on another column: its id, the status's id and name.
pub struct Move {
    pub ticket: String,
    pub target: String,
    pub label: String,
}

/// Spent / estimated over the tickets (one row each): "5 h / 8 h".
fn time_total(rows: &[&Row]) -> Option<String> {
    let tickets: Vec<&LinkedTicket> = rows.iter().map(|r| &r.ticket).collect();
    let spent: u32 = tickets.iter().filter_map(|t| t.time_spent).sum();
    let estimated: u32 = tickets.iter().filter_map(|t| t.time_estimate).sum();
    (spent > 0 || estimated > 0).then(|| time_text(Some(spent), Some(estimated).filter(|e| *e > 0)))
}

/// "5 h / 8 h", a dash for what is not known.
fn time_text(spent: Option<u32>, estimate: Option<u32>) -> String {
    format!(
        "{} / {}",
        spent.map_or("—".into(), duration),
        estimate.map_or("—".into(), duration)
    )
}

fn is_over(ticket: &LinkedTicket) -> bool {
    matches!(
        (ticket.time_spent, ticket.time_estimate),
        (Some(s), Some(e)) if e > 0 && s > e
    )
}

/// The share of the estimate used: the done ratio when the tracker gives one,
/// else spent / estimated.
fn fraction_done(ticket: &LinkedTicket) -> Option<f32> {
    ticket.done_ratio.map(|d| d as f32 / 100.0).or(
        match (ticket.time_spent, ticket.time_estimate) {
            (Some(s), Some(e)) if e > 0 => Some(s as f32 / e as f32),
            _ => None,
        },
    )
}

/// The bar's color for the time used: the accent, amber from 80 % of the
/// estimate, red past it.
fn consumption_color(theme: &Theme, ticket: &LinkedTicket) -> egui::Color32 {
    match (ticket.time_spent, ticket.time_estimate) {
        (Some(s), Some(e)) if e > 0 && s > e => theme.tones.red.fg,
        (Some(s), Some(e)) if e > 0 && s as f32 >= e as f32 * 0.8 => theme.tones.amber.fg,
        _ => theme.palette.accent,
    }
}

/// A "+ Log time" button at the top right of a board card while the pointer
/// is on it (a card is too small for one more control), its right edge at
/// `right`. Returns whether it was clicked.
fn quick_log(ui: &mut Ui, theme: &Theme, card: &egui::Response, right: f32) -> bool {
    if !ui.rect_contains_pointer(card.rect) {
        return false;
    }
    let size = Vec2::new(28.0, 28.0);
    let rect = egui::Rect::from_min_size(egui::pos2(right - size.x, card.rect.top() + 10.0), size);
    let response = ui
        .interact(rect, card.id.with("log_time"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .tip(tl("Log time… (L)"));
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tl("Log time…")));
    let fill = if response.hovered() {
        theme.palette.accent_fill
    } else {
        theme.palette.raised
    };
    ui.painter().crisp_frame(
        rect,
        CornerRadius::same(theme.radii.medium),
        fill,
        theme.palette.border,
    );
    let tint = if response.hovered() {
        egui::Color32::WHITE
    } else {
        theme.palette.text_secondary
    };
    icons::paint(ui.painter(), rect.shrink(7.0), Icon::Plus, tint);
    response.clicked()
}

/// Whether the card under `key` is out of view, at the height it had when last
/// drawn: then only its room is taken, so a long list lays out the cards in
/// view alone (a card never drawn yet is drawn, to know its height).
fn out_of_view(ui: &mut Ui, key: egui::Id) -> bool {
    let Some(height) = ui.data(|d| d.get_temp::<f32>(key)) else {
        return false;
    };
    let rect = Rect::from_min_size(ui.cursor().min, Vec2::new(ui.available_width(), height));
    if ui.is_rect_visible(rect) {
        return false;
    }
    ui.allocate_rect(rect, Sense::hover());
    true
}

/// Keeps the height of a card drawn, for [`out_of_view`].
fn remember_height(ui: &Ui, key: egui::Id, rect: Rect) {
    ui.data_mut(|d| d.insert_temp(key, rect.height()));
}

#[cfg(test)]
mod tests;
