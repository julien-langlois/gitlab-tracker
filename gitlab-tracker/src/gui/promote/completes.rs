//! What a promotion completes: the milestones it moves forward on the target
//! branch, and the tickets whose every MR it brings there. Read from the MRs
//! the page already has, drawn as a card under the commands.

use super::*;
use crate::gui::icons::{self, Icon};
use gitlab_tracker_core::LinkedTicket;

/// A milestone the picked MRs move forward on the target branch: `before` of
/// its `all` MRs were there, `after` are with the promotion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct MilestoneStep {
    pub name: String,
    pub before: usize,
    pub after: usize,
    pub all: usize,
}

/// What shipping the picked MRs moves forward on the target branch.
#[derive(Debug, Clone, Default)]
pub(super) struct Completes {
    pub milestones: Vec<MilestoneStep>,
    /// Tickets every MR of which is on the target branch with the promotion.
    pub tickets: Vec<LinkedTicket>,
}

impl Completes {
    pub fn is_empty(&self) -> bool {
        self.milestones.is_empty() && self.tickets.is_empty()
    }
}

/// The milestones the picked MRs move forward on `to`, in the order they
/// name them, then the tickets they bring entirely there.
pub(super) fn completes(app: &App, picked: &[&Row], to: &str) -> Completes {
    let on_to = |mr: &crate::models::TrackedMr| {
        app.branch_presence(mr, to).is_some_and(|p| !p.is_missing())
    };
    let counted: Vec<&crate::models::TrackedMr> = app
        .mrs
        .iter()
        .filter(|m| !m.title.is_empty() && m.state != GitlabMrState::Closed)
        .collect();
    let is_picked = |id: &str| picked.iter().any(|r| r.id == id);
    let picked_mrs = || {
        picked
            .iter()
            .filter_map(|r| counted.iter().find(|m| m.id == r.id))
    };
    let mut out = Completes::default();
    // Milestones, in the order the picked MRs name them.
    let mut names: Vec<&str> = Vec::new();
    for name in picked_mrs().filter_map(|m| m.milestone.as_deref()) {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    for name in names {
        let of: Vec<&&crate::models::TrackedMr> = counted
            .iter()
            .filter(|m| m.milestone.as_deref() == Some(name))
            .collect();
        out.milestones.push(MilestoneStep {
            name: name.to_string(),
            before: of.iter().filter(|m| on_to(m)).count(),
            after: of.iter().filter(|m| on_to(m) || is_picked(&m.id)).count(),
            all: of.len(),
        });
    }
    // Tickets every MR of which reaches `to` with the promotion.
    for t in picked_mrs().filter_map(|m| m.linked_ticket.as_ref()) {
        if out.tickets.iter().any(|x| x.id == t.id) {
            continue;
        }
        let all_there = counted
            .iter()
            .filter(|m| m.linked_ticket.as_ref().is_some_and(|x| x.id == t.id))
            .all(|m| on_to(m) || is_picked(&m.id));
        if all_there {
            out.tickets.push(t.clone());
        }
    }
    out
}

/// The card: a progress bar per milestone, then a row per ticket with its
/// tracker status, a click opening it in the tracker.
pub(super) fn completes_card(ui: &mut Ui, theme: &Theme, done: &Completes, to: &str) {
    crate::gui::widgets::card_frame(ui, theme).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.label(semibold(
            tl("What this promotion completes"),
            theme.text_size,
        ));
        ui.label(muted(
            theme,
            tf(
                "Shipping the selected MRs to {to} moves these forward.",
                &[("to", to)],
            ),
        ));
        if !done.milestones.is_empty() {
            ui.add_space(10.0);
            group_title(
                ui,
                theme,
                Icon::Flag,
                tl("Milestones"),
                done.milestones.len(),
            );
            ui.add_space(2.0);
            for step in &done.milestones {
                milestone_row(ui, theme, step, to);
            }
        }
        if !done.tickets.is_empty() {
            ui.add_space(10.0);
            group_title(
                ui,
                theme,
                Icon::Ticket,
                &tf("Tickets now all on {to}", &[("to", to)]),
                done.tickets.len(),
            );
            ui.add_space(2.0);
            for ticket in &done.tickets {
                ticket_row(ui, theme, ticket, to);
            }
        }
    });
}

/// A group's icon, name and count, in the secondary text.
fn group_title(ui: &mut Ui, theme: &Theme, icon: Icon, text: &str, n: usize) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
        icons::paint(ui.painter(), rect, icon, theme.palette.text_muted);
        ui.label(
            semibold(format!("{text} · {n}"), theme.text_size - 1.0)
                .color(theme.palette.text_secondary),
        );
    });
}

/// "Sleek Signal 3.6.0   0 → 12 of 13", over a bar: grey for the MRs already
/// on `to`, green for those this promotion brings.
fn milestone_row(ui: &mut Ui, theme: &Theme, step: &MilestoneStep, to: &str) {
    ui.add_space(4.0);
    let top = ui.cursor().top();
    ui.horizontal(|ui| {
        ui.label(RichText::new(&step.name).size(theme.text_size - 0.5));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let size = theme.text_size - 1.0;
            ui.label(muted(theme, tf("of {all}", &[("all", &step.all.to_string())])).size(size));
            ui.label(
                RichText::new(step.after.to_string())
                    .size(size)
                    .strong()
                    .color(theme.tones.green.fg),
            );
            ui.label(muted(theme, format!("{} →", step.before)).size(size));
        });
    });
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), Sense::hover());
    let painter = ui.painter();
    let radius = CornerRadius::same(3);
    painter.rect_filled(rect, radius, theme.palette.border_soft);
    let all = step.all.max(1) as f32;
    let width = |n: usize| rect.width() * n.min(step.all) as f32 / all;
    let after = egui::Rect::from_min_size(rect.min, Vec2::new(width(step.after), rect.height()));
    painter.rect_filled(after, radius, theme.tones.green.fg);
    if step.before > 0 {
        let before =
            egui::Rect::from_min_size(rect.min, Vec2::new(width(step.before), rect.height()));
        painter.rect_filled(before, radius, theme.palette.text_muted);
    }
    // The whole row says it: the bar alone is a thin target.
    let row = egui::Rect::from_min_max(egui::pos2(rect.left(), top), rect.max);
    let _ = response;
    let added = step.after - step.before;
    let left = step.all - step.after;
    ui.interact(
        row,
        ui.scope_id().with(("milestone_step", &step.name)),
        Sense::hover(),
    )
    .rich(
        Tip::new()
            .title(&step.name)
            .bar([
                (step.before as f64, theme.palette.text_muted),
                (added as f64, theme.tones.green.fg),
                (left as f64, theme.palette.text_muted.gamma_multiply(0.4)),
            ])
            .stat(
                Stat::new(
                    tf("Already on {to}", &[("to", to)]),
                    step.before.to_string(),
                )
                .square(theme.palette.text_muted),
            )
            .stat(
                Stat::new(tl("With this promotion"), added.to_string())
                    .square(theme.tones.green.fg)
                    .strong(),
            )
            .stat(
                Stat::new(tl("Still to come"), left.to_string())
                    .square(theme.palette.text_muted.gamma_multiply(0.4)),
            )
            .note(tn(
                step.all as u64,
                "{n} MR in the milestone",
                "{n} MRs in the milestone",
            )),
    );
    ui.add_space(6.0);
}

/// "#1403807  DragonPass SSO connection   [Livré en recette client]": the
/// ticket's id, subject and tracker status; a click opens it in the tracker.
fn ticket_row(ui: &mut Ui, theme: &Theme, ticket: &LinkedTicket, to: &str) {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::click());
    if response.hovered() && !ticket.url.is_empty() {
        ui.painter().rect_filled(
            rect.expand2(Vec2::new(6.0, 0.0)),
            CornerRadius::same(theme.radii.medium),
            theme.palette.raised,
        );
    }
    let mut line = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    line.style_mut().interaction.selectable_labels = false;
    line.spacing_mut().item_spacing.x = 10.0;
    // The ids flush left, in a column of their own.
    line.allocate_ui_with_layout(
        Vec2::new(72.0, rect.height()),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_min_width(72.0);
            ui.label(
                mono(format!("#{}", ticket.id), theme.text_size - 1.5)
                    .color(theme.palette.text_muted),
            );
        },
    );
    line.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let tone = tones::ticket_status(&ticket.status, &theme.tones);
        if !ticket.status.is_empty() {
            ui.add(bevel_widgets::kit::Badge::new(&ticket.status, tone).pill())
                .tip(tl("Its status in the ticket tracker"));
        }
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.add(
                egui::Label::new(RichText::new(ticket.subject.trim()).size(theme.text_size - 0.5))
                    .truncate()
                    .show_tooltip_when_elided(false),
            );
        });
    });
    let mut tip = Tip::new()
        .ticket(&ticket.id, ticket.subject.trim())
        .text(tf(
            "Every MR of it is on {to} with this promotion.",
            &[("to", to)],
        ));
    if !ticket.url.is_empty() {
        tip = tip.hint(tl("Open it in the ticket tracker"));
    }
    let response = response.on_hover_cursor(if ticket.url.is_empty() {
        egui::CursorIcon::Default
    } else {
        egui::CursorIcon::PointingHand
    });
    if response.rich(tip).clicked() {
        crate::gui::board::open_url(ui, &ticket.url);
    }
}
