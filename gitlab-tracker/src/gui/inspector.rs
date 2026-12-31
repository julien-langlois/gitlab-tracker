//! The inspector: everything about the selected MR in one scrolling column —
//! review, effort, branches, labels, linked ticket, threads, pipelines, people,
//! planning and history.

use bevel_theme::{fonts, Theme, Tone};
use egui::{Align, Margin, RichText, Sense, Stroke, Ui, Vec2};

use super::icons::{self, Icon};
use super::mr_page::display_of;
use super::tip::{Tip, TipExt};
use super::widgets::{
    activity, avatar, badge, bar, button, dot, icon_button, key_values, key_values_with,
    label_chip, mono, muted, section, semibold, spinner, split_person,
};
use super::{tones, GuiApp, InspectorSection, Page};
use crate::actions::Action;
use crate::app::{TimeLogState, TrackerView};
use crate::i18n::{tf, tl, tn};
use crate::models::{BranchPresence, Effort, MrStatus, PipelineState, TrackedMr};
use crate::utils::{
    awaiting_review_by, format_relative_date, matches_gitlab_username, review_waiting_since,
};

mod branch_chips;
mod review_card;
mod sections;
mod steps;
mod ticket_card;
mod top;

use bevel_widgets::kit::paint::Crisp as _;
pub(in crate::gui) use branch_chips::*;
use review_card::*;
pub(in crate::gui) use sections::*;
pub(in crate::gui) use steps::*;
pub use ticket_card::*;
use top::*;

pub fn panel(g: &mut GuiApp, ui: &mut Ui, width: f32) {
    let theme = g.theme;
    egui::Panel::right("inspector")
        .show_separator_line(false)
        .exact_size(width)
        .resizable(false)
        .frame(theme.panel_frame())
        .show(ui, |ui| {
            let edge = ui.max_rect();
            ui.painter()
                .hairline_v(edge.left(), edge.y_range(), theme.palette.border);
            // Content wider than the panel would push the panel off the window:
            // keep it to the panel's width (long text wraps).
            ui.set_max_width(ui.available_width());
            let Some(mr) = g.app.selected_mr().cloned() else {
                ui.add_space(48.0);
                ui.vertical_centered(|ui| ui.label(muted(&theme, tl("Select a merge request"))));
                return;
            };
            header(g, ui, &mr);
            next_card(g, ui, &mr);
            anchors(g, ui, &mr);
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    body(g, ui, &mr);
                });
        });
}

/// Who the MR waits on, under the header (which stays in place).
fn next_card(g: &mut GuiApp, ui: &mut Ui, mr: &TrackedMr) {
    let theme = g.theme;
    let step = crate::next_step::of(&g.app, mr, g.app.config.gitlab_username.as_deref());
    let mut action = None;
    egui::Frame::new()
        .inner_margin(Margin {
            left: 16,
            right: 16,
            top: 0,
            bottom: 12,
        })
        .show(ui, |ui| {
            action = super::next::card(ui, &theme, mr, &step, false, None);
        });
    if let Some(action) = action {
        super::next::apply(g, action, false);
    }
}

/// The sections as tabs under the header (which stays in place): a click
/// scrolls the body to that section.
fn anchors(g: &mut GuiApp, ui: &mut Ui, mr: &TrackedMr) {
    let theme = g.theme;
    let mut links = vec![
        (InspectorSection::Review, tl("Review").to_string()),
        (InspectorSection::Changes, tl("Changes").to_string()),
        (InspectorSection::Branches, tl("Branches").to_string()),
    ];
    let open_threads = mr.threads.iter().filter(|t| !t.resolved).count();
    if open_threads > 0 {
        links.push((InspectorSection::Threads, tl("Threads").to_string()));
    }
    if g.app.tracker.is_some() || mr.linked_ticket.is_some() {
        links.push((InspectorSection::Ticket, tl("Ticket").to_string()));
    }
    links.push((InspectorSection::Pipelines, tl("Pipelines").to_string()));
    if !mr.description.trim().is_empty() {
        links.push((InspectorSection::Description, tl("Description").to_string()));
    }
    let names: Vec<&str> = links.iter().map(|(_, name)| name.as_str()).collect();
    let counts: Vec<Option<u64>> = links
        .iter()
        .map(|(section, _)| (*section == InspectorSection::Threads).then_some(open_threads as u64))
        .collect();
    // Out of the list (a section this MR lacks): no tab is selected.
    let mut index = links
        .iter()
        .position(|(section, _)| *section == g.inspector_tab)
        .unwrap_or(links.len());
    egui::Frame::new()
        .inner_margin(Margin {
            left: 16,
            right: 16,
            top: 0,
            bottom: 12,
        })
        .show(ui, |ui| {
            let columns = anchor_columns(ui, &names, ui.available_width());
            let response = ui.add(
                bevel_widgets::kit::Tabs::new(&mut index, &names)
                    .counts(&counts)
                    .pills(columns)
                    .name(tl("Sections"))
                    .id_salt("inspector-sections"),
            );
            if response.changed() {
                if let Some((section, _)) = links.get(index) {
                    g.scroll_to = Some(*section);
                    g.inspector_tab = *section;
                }
            }
        });
    super::widgets::rule(ui, &theme);
}

/// The columns of the sections' grid: as many as the widest name allows, then
/// the same number on each line (3 and 3 rather than 4 and 2).
fn anchor_columns(ui: &Ui, names: &[&str], width: f32) -> usize {
    let kit = bevel_widgets::kit::Kit::for_ui(ui);
    let widest = names
        .iter()
        .map(|name| {
            ui.painter()
                .layout_no_wrap(
                    (*name).to_owned(),
                    kit.medium_font(-0.5),
                    egui::Color32::PLACEHOLDER,
                )
                .size()
                .x
        })
        .fold(0.0, f32::max)
        + 48.0;
    let n = names.len().max(1);
    let fit = ((width / widest).floor() as usize).clamp(1, n);
    n.div_ceil(n.div_ceil(fit))
}

/// Scrolls the body to here when `section` was asked for.
fn anchor(g: &mut GuiApp, ui: &mut Ui, section: InspectorSection) {
    if g.scroll_to == Some(section) {
        ui.scroll_to_cursor(Some(Align::TOP));
        g.scroll_to = None;
    }
}
