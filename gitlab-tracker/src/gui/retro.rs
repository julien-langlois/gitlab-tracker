//! The Retro page: how a milestone went, in facts for the team's
//! retrospective — its scope and how it moved, what was delivered, how long
//! reviews and merges took (from up for review, compared with another
//! milestone), what came back, the longest waits. Read from the tracked MRs
//! (their milestone history included) and Delivery's reverts: no GitLab call.
//! Team figures only, never a person's.

use std::rc::Rc;

use bevel_theme::Theme;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use egui::{Align, Color32, Layout, Sense, Ui, Vec2};
use gitlab_tracker_gitlab::models::{GitlabMrState, TrackedMr};

use super::board;
use super::delivery::{self, Stage};
use super::details::Fetch;
use super::icons::Icon;
use super::tip::{Tip, TipExt};
use super::widgets::{button, card_frame, muted, page_title, semibold};
use super::GuiApp;
use crate::app::App;
use crate::i18n::{tf, tl, tn};

mod markdown;
mod model;
mod notes;
pub mod present;
mod view;

pub use model::*;
#[cfg(test)]
pub use notes::written;
pub use notes::{Kind, Note};

/// The milestones picked: shown, and compared with (`Some(None)`: with none).
#[derive(Default)]
pub struct State {
    pub pick: Option<String>,
    pub compare: Option<Option<String>>,
    /// The team notes read, and the one being written.
    pub notes: notes::Notes,
    /// Asked by `F5` or the Present button: present the milestone shown.
    pub present: bool,
    /// The slide shown while presenting.
    pub show: Option<usize>,
}

/// The milestones of the project, the one shown and the one it is compared with.
fn chosen(g: &GuiApp) -> (Rc<Vec<Choice>>, Option<Choice>, Option<Choice>) {
    let today = chrono::Local::now().date_naive();
    let choices = g
        .memo
        .retro_choices
        .get(&g.app.project_id, (), || choices(&g.app, today));
    let pick = g
        .retro
        .pick
        .as_ref()
        .and_then(|t| choices.iter().find(|c| &c.title == t))
        .or_else(|| default_pick(&choices))
        .cloned();
    let compare = match (&g.retro.compare, &pick) {
        (Some(chosen), _) => chosen
            .as_ref()
            .and_then(|t| choices.iter().find(|c| &c.title == t))
            .cloned(),
        (None, Some(pick)) => default_compare(&choices, pick).cloned(),
        (None, None) => None,
    };
    (choices, pick, compare)
}

/// The retro of `pick` compared with `compare`, and its comparison lines, memoized.
fn analysed(g: &GuiApp, pick: &Choice, compare: Option<&Choice>) -> Rc<Analysed> {
    let key = (pick.title.clone(), compare.map(|c| c.title.clone()));
    g.memo.retro.get(&g.app.project_id, key, || {
        let against = compare.map(|c| (c.title.as_str(), figures(&g.app, &c.title)));
        let model = model(&g.app, pick, against);
        let lines = compared(&model, against);
        (model, lines)
    })
}

/// A retro and its two comparison lines.
pub type Analysed = (Model, [Option<(bool, String)>; 2]);

/// The page.
pub fn page(g: &mut GuiApp, ui: &mut Ui) {
    let theme = g.theme;
    let (choices, pick, compare) = chosen(g);
    let mut copy = false;
    page_title(
        ui,
        &theme,
        tl("Retro"),
        tl("How a milestone went, in facts for the team’s retrospective · team figures only, never a person’s"),
    );
    if pick.is_some() {
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            pickers(g, ui, &choices, pick.as_ref(), compare.as_ref());
            ui.with_layout(Layout::right_to_left(Align::Max), |ui| {
                copy =
                    button(ui, &theme, Some(Icon::Copy), tl("Copy as Markdown"), false).clicked();
                if button(ui, &theme, None, crate::i18n::tc("action", "Present"), false)
                    .tip(tl("Full screen, for the team’s retrospective: the figures, how it went, what to discuss, the team notes (F5)"))
                    .clicked()
                {
                    g.retro.present = true;
                }
            });
        });
    }
    ui.add_space(14.0);
    let Some(pick) = pick else {
        ui.label(muted(
            &theme,
            tl("No milestone yet: the page fills in once a milestone of this project has a merged MR."),
        ));
        return;
    };
    if std::mem::take(&mut g.retro.present) {
        present::open(g, ui.ctx());
    }
    let model = analysed(g, &pick, compare.as_ref());
    let (model, lines) = (&model.0, &model.1);
    if copy {
        let team = notes::notes(g, ui.ctx(), &model.title).unwrap_or_default();
        let text = markdown::markdown(model, lines, &team);
        ui.ctx().copy_text(text);
        g.app.flash(
            format!("✔ {}", tl("The retro is copied as Markdown")),
            false,
        );
    }
    let mut open = None;
    egui::ScrollArea::vertical()
        .id_salt("retro")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            view::figures(ui, &theme, model, lines);
            ui.add_space(12.0);
            open = view::middle(ui, &theme, model);
            ui.add_space(12.0);
            if let Some(id) = view::bottom(g, ui, &theme, model) {
                open = Some(id);
            }
            ui.add_space(10.0);
            ui.label(
                muted(
                    &theme,
                    tl("Read from the MRs already loaded, their milestone history included, and Delivery’s reverts · no GitLab call"),
                )
                .size(theme.text_size - 1.5),
            );
            if let Some(note) = super::availability::kept_note(&g.app) {
                let note = muted(&theme, note).size(theme.text_size - 1.5);
                ui.add(egui::Label::new(note).wrap());
            }
        });
    if let Some(id) = open {
        g.open_mr(&id);
    }
}

/// The milestone shown and the one it is compared with.
fn pickers(
    g: &mut GuiApp,
    ui: &mut Ui,
    choices: &[Choice],
    pick: Option<&Choice>,
    compare: Option<&Choice>,
) {
    let label = |c: &Choice| {
        if c.ended {
            tf(
                "{title} · ended {day}",
                &[("title", &c.title), ("day", &crate::utils::day_text(c.end))],
            )
        } else {
            c.title.clone()
        }
    };
    let labels: Vec<String> = choices.iter().map(label).collect();
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    let mut shown = pick
        .and_then(|p| choices.iter().position(|c| c.title == p.title))
        .unwrap_or(0);
    let before = shown;
    bevel_widgets::kit::FormField::new(tl("Milestone")).show(ui, |ui| {
        bevel_widgets::kit::Select::new(&mut shown, &labels)
            .name(tl("Milestone"))
            .width(crate::gui::widgets::select_width(ui, &labels, 220.0))
            .id_salt("retro_pick")
            .show(ui)
    });
    if shown != before {
        g.retro.pick = choices.get(shown).map(|c| c.title.clone());
        // A new milestone is compared with the one before it again.
        g.retro.compare = None;
    }
    let names: Vec<String> = std::iter::once(tl("None").to_string())
        .chain(choices.iter().map(|c| c.title.clone()))
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut against = compare
        .and_then(|c| choices.iter().position(|o| o.title == c.title))
        .map_or(0, |i| i + 1);
    let before = against;
    bevel_widgets::kit::FormField::new(tl("Compared with")).show(ui, |ui| {
        bevel_widgets::kit::Select::new(&mut against, &names)
            .name(tl("Compared with"))
            .width(crate::gui::widgets::select_width(ui, &names, 150.0))
            .id_salt("retro_compare")
            .show(ui)
    });
    if against != before {
        g.retro.compare = Some(against.checked_sub(1).map(|i| choices[i].title.clone()));
    }
}

/// A step's name, from up for review on.
pub fn stage_name(stage: Stage) -> &'static str {
    match stage {
        Stage::Development => tl("Opened → up for review"),
        Stage::WaitingReview => tl("Up for review → first review"),
        Stage::InReview => tl("First review → approved"),
        Stage::ToMerge => tl("Approved → merged"),
        Stage::ToProduction => tl("Merged → on production"),
    }
}

#[cfg(test)]
mod tests;
