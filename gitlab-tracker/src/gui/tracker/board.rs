//! The tickets as a board: a column per status of the tracker, compact cards
//! in each. With a tracker that can move tickets, a card dropped on another
//! column moves the ticket there (the tracker is asked, then the list
//! refreshed).

use bevel_theme::{fonts, Theme, Tone};
use egui::{Align, CornerRadius, Layout, Margin, RichText, Sense, Ui, Vec2};
use gitlab_tracker_core::LinkedTicket;

use super::super::icons::{self, Icon};
use super::super::tip::{Tip, TipExt};
use super::super::tones;
use super::super::widgets::{avatar, bar, clickable, dot, mono, muted, semibold, split_person};
use super::{
    consumption_color, fraction_done, out_of_view, quick_log, remember_height, time_text,
    time_total, Move, Picks, Row,
};
use crate::i18n::{tf, tl};
use bevel_widgets::kit::paint::Crisp as _;

/// A board column is never narrower than this; past it the board scrolls sideways.
const BOARD_COLUMN_WIDTH: f32 = 260.0;

/// What a card carries while dragged.
struct Dragged {
    ticket: String,
    status: String,
}

/// The board's columns: the tracker's statuses in its order (with their id, to
/// move a ticket there), then the statuses of the tickets it did not list.
pub(super) fn columns(
    rows: &[Row],
    statuses: Option<&[gitlab_tracker_core::TicketTransitionTarget]>,
) -> Vec<(String, Option<String>)> {
    let mut columns: Vec<(String, Option<String>)> = statuses
        .unwrap_or_default()
        .iter()
        .map(|t| (t.label.clone(), Some(t.id.clone())))
        .collect();
    for row in rows {
        let known = columns
            .iter()
            .any(|(label, _)| label.eq_ignore_ascii_case(&row.ticket.status));
        if !known {
            columns.push((row.ticket.status.clone(), None));
        }
    }
    columns
}

/// The tickets as a board: a column per status, compact cards in each, the
/// columns side by side (scrolling sideways when they do not fit). With a
/// tracker that can move tickets, a card dropped on a column moves it there.
pub(super) fn view(
    ui: &mut Ui,
    theme: &Theme,
    rows: &[Row],
    columns: &[(String, Option<String>)],
    movable: bool,
    selected: Option<usize>,
    picks: &mut Picks,
) {
    let gap = 12.0;
    let count = columns.len().max(1) as f32;
    let width = ((ui.available_width() - gap * (count - 1.0)) / count).max(BOARD_COLUMN_WIDTH);
    egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (status, target) in columns {
                let group: Vec<&Row> = rows
                    .iter()
                    .filter(|r| r.ticket.status.eq_ignore_ascii_case(status))
                    .collect();
                let tone = tones::ticket_status(status, &theme.tones);
                ui.allocate_ui_with_layout(
                    Vec2::new(width, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(width);
                        let frame = egui::Frame::new()
                            .fill(theme.palette.panel.gamma_multiply(0.6))
                            .corner_radius(CornerRadius::same(theme.radii.large))
                            .inner_margin(Margin::same(10));
                        let (column, dropped) = ui.dnd_drop_zone::<Dragged, _>(frame, |ui| {
                            ui.set_width(ui.available_width());
                            ui.add_space(2.0);
                            group_heading(ui, theme, status, tone, group.len(), time_total(&group));
                            ui.spacing_mut().item_spacing.y = 8.0;
                            if group.is_empty() {
                                ui.add_space(4.0);
                                let hint = if movable && target.is_some() {
                                    tl("Drop a ticket here to move it")
                                } else {
                                    tl("No ticket")
                                };
                                ui.vertical_centered(|ui| ui.label(muted(theme, hint)));
                                ui.add_space(8.0);
                            }
                            for row in &group {
                                let held = row.holds(selected);
                                let id = egui::Id::unique(("board_card", &row.ticket.id));
                                let key = id.with("height");
                                if !ui.ctx().is_being_dragged(id) && out_of_view(ui, key) {
                                    continue;
                                }
                                let card = if movable {
                                    let payload = Dragged {
                                        ticket: row.ticket.id.clone(),
                                        status: row.ticket.status.clone(),
                                    };
                                    if ui.ctx().is_being_dragged(id) {
                                        // Drawn under the pointer while it moves.
                                        ui.dnd_drag_source(id, payload, |ui| {
                                            board_card(ui, theme, row, held)
                                        })
                                        .inner
                                    } else {
                                        // Not `dnd_drag_source` here: its drag-only
                                        // area over the card took the clicks, so a
                                        // card could not be picked nor opened. One
                                        // area takes both: a press that moves drags
                                        // the card, one that does not clicks it.
                                        let (card, lines) = board_card(ui, theme, row, held);
                                        let card = ui
                                            .interact(card.rect, id, Sense::click_and_drag())
                                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                                        if card.drag_started() {
                                            egui::DragAndDrop::set_payload(ui.ctx(), payload);
                                        }
                                        (card, lines)
                                    }
                                } else {
                                    board_card(ui, theme, row, held)
                                };
                                let (card, lines) = card;
                                let pick = row.pick(&lines, card.interact_pointer_pos(), selected);
                                if card.clicked() {
                                    picks.picked = Some(pick);
                                }
                                if super::super::widgets::double_clicked(
                                    ui,
                                    &card,
                                    ("ticket", &row.ticket.id),
                                ) {
                                    picks.opened = Some(pick);
                                }
                                remember_height(ui, key, card.rect);
                                if quick_log(ui, theme, &card, card.rect.right() - 10.0) {
                                    picks.log_time = Some(row.mrs[0].index);
                                }
                            }
                        });
                        if let (Some(dragged), Some(target)) = (dropped, target) {
                            if !dragged.status.eq_ignore_ascii_case(status) {
                                picks.moved = Some(Move {
                                    ticket: dragged.ticket.clone(),
                                    target: target.clone(),
                                    label: status.clone(),
                                });
                            }
                        }
                        // The status's tone along the top of the column.
                        let top = column.response.rect;
                        let radius = theme.radii.large;
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(top.min, Vec2::new(top.width(), 3.0)),
                            CornerRadius {
                                nw: radius,
                                ne: radius,
                                sw: 0,
                                se: 0,
                            },
                            tone.fg,
                        );
                    },
                );
            }
        });
    });
}

/// A ticket on the board: id and type, subject, its MRs, progress, assignee.
/// Returns the card and where each MR's line went.
fn board_card(
    ui: &mut Ui,
    theme: &Theme,
    row: &Row,
    selected: bool,
) -> (egui::Response, Vec<(egui::Rect, usize)>) {
    let ticket = &row.ticket;
    let mut lines = Vec::new();
    let (fill, stroke) = if selected {
        (theme.palette.selection, theme.palette.accent)
    } else {
        (theme.palette.raised, theme.palette.border_soft)
    };
    let response = egui::Frame::new()
        .fill(fill)
        .stroke(crate::gui::widgets::hairline(ui.ctx(), stroke))
        .corner_radius(CornerRadius::same(theme.radii.medium))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(
                    mono(format!("#{}", ticket.id), theme.text_size - 1.0)
                        .color(theme.palette.accent),
                );
                if let Some(kind) = &ticket.tracker_type {
                    ui.label(muted(theme, kind).size(theme.text_size - 2.0));
                }
                if let Some(assignee) = &ticket.assignee {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (name, _) = split_person(assignee);
                        avatar(ui, theme, name, 20.0).rich(
                            Tip::new()
                                .person(assignee)
                                .text(tf("Assigned to {name}", &[("name", name)])),
                        );
                    });
                }
            });
            ui.add(
                egui::Label::new(
                    RichText::new(&ticket.subject).font(fonts::medium(theme.text_size)),
                )
                .wrap(),
            );
            lines = mr_lines(ui, theme, row);
            ui.add_space(2.0);
            progress(ui, theme, ticket);
        })
        .response;
    let name = format!("#{} {}", ticket.id, ticket.subject);
    let response = clickable(ui, &response, &name, theme.radii.medium);
    if response.hovered() && !selected {
        ui.painter().crisp_frame(
            response.rect,
            CornerRadius::same(theme.radii.medium),
            egui::Color32::TRANSPARENT,
            theme.palette.border,
        );
    }
    (response, lines)
}

/// A status's heading: its dot, name and count, and the time of its tickets.
fn group_heading(
    ui: &mut Ui,
    theme: &Theme,
    status: &str,
    tone: Tone,
    count: usize,
    time: Option<String>,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        dot(ui, tone.fg, 8.0);
        ui.label(semibold(status, theme.text_size));
        ui.add(bevel_widgets::kit::Badge::new(&count.to_string(), theme.tones.gray).pill());
        if let Some(time) = time {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (clock, _) = ui.allocate_exact_size(Vec2::splat(11.0), Sense::hover());
                icons::paint(ui.painter(), clock, Icon::Clock, theme.palette.text_muted);
                ui.label(muted(theme, time))
                    .tip(tl("Time spent / estimated on these tickets"));
            });
        }
    });
    ui.add_space(8.0);
}

/// The MRs that link the ticket, one line each: icon, id and title. Returns
/// where each line went, with its MR's index in the list.
fn mr_lines(ui: &mut Ui, theme: &Theme, row: &Row) -> Vec<(egui::Rect, usize)> {
    row.mrs
        .iter()
        .map(|mr| {
            let line = ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                icons::paint(
                    ui.painter(),
                    rect,
                    Icon::MergeRequests,
                    theme.palette.text_muted,
                );
                ui.label(
                    mono(format!("!{}", mr.id), theme.text_size - 1.5)
                        .color(theme.palette.text_secondary),
                )
                .rich(Tip::new().mr(&mr.id, &mr.title));
                ui.add(egui::Label::new(muted(theme, &mr.title)).truncate());
            });
            (line.response.rect, mr.index)
        })
        .collect()
}

/// Spent / estimated and the done ratio over a bar, amber near the estimate and
/// red past it.
fn progress(ui: &mut Ui, theme: &Theme, ticket: &LinkedTicket) {
    let size = theme.text_size - 1.5;
    let fraction = fraction_done(ticket);
    let color = consumption_color(theme, ticket);
    let warn = color != theme.palette.accent;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let time = match (ticket.time_spent, ticket.time_estimate) {
            (None, None) => None,
            (spent, estimate) => Some(time_text(spent, estimate)),
        };
        match &time {
            Some(time) => {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(11.0), Sense::hover());
                icons::paint(ui.painter(), rect, Icon::Clock, theme.palette.text_muted);
                ui.label(
                    RichText::new(time)
                        .font(fonts::medium(size))
                        .color(if warn {
                            color
                        } else {
                            theme.palette.text_secondary
                        }),
                );
            }
            None => {
                ui.label(muted(theme, tl("No time logged")).size(size));
            }
        }
        if let Some(fraction) = fraction {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{:.0}%", fraction * 100.0))
                        .size(size)
                        .color(theme.palette.text_muted),
                );
            });
        }
    });
    ui.add_space(6.0);
    bar(ui, theme, fraction.unwrap_or(0.0), color, 4.0);
}
