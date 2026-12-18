//! "Tickets to check": the MRs none of whose numbers is a ticket the tracker
//! gives (none by that number, or out of the key's reach), fixed here with the
//! MR page's picker; under them, folded, the MRs a later number set right. Absent
//! while nothing is to check. The app keeps the list (`app/ticket_misses.rs`).

use super::*;
use crate::app::{TicketPick, TicketTrouble, TICKETS_TO_CHECK};
use crate::gui::mr_page::{picker, unreadable_badge, why_unreadable};
use crate::gui::tip::Tip;
use crate::gui::widgets::{button, card_frame, ghost_button, mono, section_title};
use crate::i18n::tn;

/// MRs shown in full; the others are a line each, opening their page.
const FULL: usize = 5;

/// The card, when an MR is to check.
pub(super) fn card(g: &mut GuiApp, ui: &mut Ui) {
    let to_check: Vec<(TrackedMr, TicketTrouble)> = owned(g.app.ticket_troubles_of(false));
    if to_check.is_empty() {
        return;
    }
    let set_right = owned(g.app.ticket_troubles_of(true));
    let theme = g.theme;
    let tracker = g.app.tracker.as_ref().map_or("", |t| t.name());
    let mut actions = Vec::new();
    let mut open = None;
    let mut list = false;
    card_frame(ui, &theme).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            section_title(
                ui,
                &theme,
                &tf(
                    "Tickets to check · {n}",
                    &[("n", &to_check.len().to_string())],
                ),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                list = ghost_button(ui, tl("Show in the list"))
                    .tip(tl("List these MRs on the merge requests page"))
                    .clicked();
                let denied = to_check.iter().filter(|(_, t)| t.no_access).count();
                ui.label(muted(&theme, counts(to_check.len() - denied, denied)));
            });
        });
        ui.label(muted(
            &theme,
            tf(
                "{tracker} cannot give any ticket these MRs name. Pick the right one, or say they have none: the choice stays on this computer.",
                &[("tracker", tracker)],
            ),
        ));
        for (i, (mr, trouble)) in to_check.iter().enumerate() {
            ui.add_space(10.0);
            if i < FULL {
                actions.extend(item(g, ui, tracker, mr, trouble));
            } else if line(g, ui, mr, trouble) {
                open = Some(mr.id.clone());
            }
        }
        if !set_right.is_empty() {
            ui.add_space(12.0);
            bevel_widgets::kit::Collapsible::new(&tf(
                "Set right by themselves · {n}",
                &[("n", &set_right.len().to_string())],
            ))
            .id_salt("tickets_set_right")
            .default_open(false)
            .show(ui, |ui| {
                ui.label(muted(
                    &theme,
                    tl("A later number of the MR is a ticket, linked instead: worth a look only if it is the wrong one."),
                ));
                for (mr, trouble) in &set_right {
                    if stand_in(g, ui, mr, trouble) {
                        open = Some(mr.id.clone());
                    }
                }
            });
        }
    });
    ui.add_space(18.0);
    g.pending.extend(actions);
    if let Some(id) = open {
        g.open_mr(&id);
    }
    if list {
        g.filter_by(TICKETS_TO_CHECK, "");
    }
}

/// The MRs and troubles, owned: the card draws with the app borrowed mutably.
fn owned(troubles: Vec<(&TrackedMr, &TicketTrouble)>) -> Vec<(TrackedMr, TicketTrouble)> {
    troubles
        .into_iter()
        .map(|(mr, t)| (mr.clone(), t.clone()))
        .collect()
}

/// "2 not found · 1 no access", leaving out a zero.
fn counts(missing: usize, denied: usize) -> String {
    let mut parts = Vec::new();
    if missing > 0 {
        parts.push(tn(missing as u64, "{n} not found", "{n} not found"));
    }
    if denied > 0 {
        parts.push(tn(denied as u64, "{n} no access", "{n} no access"));
    }
    parts.join(" · ")
}

/// The MR, its ticket and why the tracker cannot give it, with the way out; the
/// picker in its place while open on it.
fn item(
    g: &mut GuiApp,
    ui: &mut Ui,
    tracker: &str,
    mr: &TrackedMr,
    trouble: &TicketTrouble,
) -> Option<Action> {
    let theme = g.theme;
    let mut pick = None;
    egui::Frame::new()
        .fill(theme.palette.raised)
        .stroke(super::super::widgets::hairline(
            ui.ctx(),
            theme.palette.border,
        ))
        .corner_radius(CornerRadius::same(theme.radii.medium))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            title_row(g, ui, mr);
            if g.ticket_editor.as_ref().is_some_and(|e| e.mr_id == mr.id) {
                ui.add_space(6.0);
                pick = picker(g, ui, mr);
                return;
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                badge(ui, &theme, trouble);
                ui.label(muted(
                    &theme,
                    if trouble.reference.in_title {
                        tl("Found in the title")
                    } else {
                        tl("Found in the description")
                    },
                ));
            });
            if !trouble.reference.excerpt.is_empty() {
                ui.add(
                    egui::Label::new(mono(&trouble.reference.excerpt, theme.text_size - 2.0))
                        .truncate()
                        .show_tooltip_when_elided(false),
                )
                .rich(
                    Tip::new()
                        .title(tl("In the MR"))
                        .mono(&trouble.reference.excerpt),
                );
            }
            ui.label(muted(
                &theme,
                why_unreadable(tracker, &trouble.ticket, trouble.no_access),
            ));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if button(ui, &theme, None, tl("Change ticket…"), true)
                    .tip(tl("Pick the ticket of this MR"))
                    .clicked()
                {
                    pick = Some(super::super::mr_page::open_picker(g, mr));
                }
                if button(ui, &theme, None, tl("Not a ticket"), false)
                    .tip(tl("This MR has no ticket"))
                    .clicked()
                {
                    pick = Some(Action::SetTicket {
                        mr_id: mr.id.clone(),
                        pick: TicketPick::NoTicket,
                    });
                }
            });
        });
    pick
}

/// `!195 Title`, the title cut to the width.
fn title_row(g: &GuiApp, ui: &mut Ui, mr: &TrackedMr) {
    let theme = g.theme;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(
            mono(format!("!{}", mr.id), theme.text_size - 1.0).color(theme.palette.text_muted),
        );
        ui.add(egui::Label::new(&mr.title).truncate());
    });
}

/// `#1 [Not found]`, the badge saying why on hover.
fn badge(ui: &mut Ui, theme: &Theme, trouble: &TicketTrouble) {
    ui.label(
        mono(format!("#{}", trouble.ticket), theme.text_size - 1.0).color(theme.palette.accent),
    );
    let (label, tone) = unreadable_badge(trouble.no_access, theme);
    ui.add(bevel_widgets::kit::Badge::new(label, tone));
}

/// An MR past the first ones, on one line; `true` when clicked (its page).
fn line(g: &GuiApp, ui: &mut Ui, mr: &TrackedMr, trouble: &TicketTrouble) -> bool {
    let theme = g.theme;
    let response = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(
                mono(format!("!{}", mr.id), theme.text_size - 1.0).color(theme.palette.text_muted),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (label, tone) = unreadable_badge(trouble.no_access, &theme);
                ui.add(bevel_widgets::kit::Badge::new(label, tone));
                ui.label(
                    mono(format!("#{}", trouble.ticket), theme.text_size - 1.0)
                        .color(theme.palette.accent),
                );
                ui.add(egui::Label::new(&mr.title).truncate());
            });
        })
        .response
        .interact(Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &mr.title));
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .tip(tl("Open the MR's page"))
        .clicked()
}

/// `!206 #7 not found → #4290`; `true` when clicked (its page).
fn stand_in(g: &GuiApp, ui: &mut Ui, mr: &TrackedMr, trouble: &TicketTrouble) -> bool {
    let theme = g.theme;
    let Some(to) = &trouble.stand_in else {
        return false;
    };
    let id = [("id", trouble.ticket.as_str())];
    let gone = if trouble.no_access {
        tf("#{id} · no access", &id)
    } else {
        tf("#{id} · not found", &id)
    };
    let response = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(
                mono(format!("!{}", mr.id), theme.text_size - 1.0).color(theme.palette.text_muted),
            );
            ui.label(muted(&theme, gone));
            ui.label(muted(&theme, "→"));
            ui.label(mono(format!("#{to}"), theme.text_size - 1.0).color(theme.palette.accent));
            ui.add(egui::Label::new(muted(&theme, &mr.title)).truncate());
        })
        .response
        .interact(Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &mr.title));
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .tip(tl("Open the MR's page"))
        .clicked()
}
