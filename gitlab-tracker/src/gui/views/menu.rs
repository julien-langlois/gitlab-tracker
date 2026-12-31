//! The right-click menu of a saved view, on the surface of the window's other
//! panels (snooze, export): the view and what it keeps, then what to do with it.

use bevel_widgets::kit::{MenuItem, MenuSeparator};

use super::super::icons;
use super::*;

/// Width of the menu: what a view keeps reads on a line or two.
const WIDTH: f32 = 280.0;

/// What was picked in the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Pick {
    Apply,
    Leave,
    Update,
    Restore,
    Delete,
}

/// Where the view stands, which says what its menu offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Standing {
    pub index: usize,
    /// The view applied.
    pub selected: bool,
    /// The table is not as the view keeps it.
    pub differs: bool,
}

impl Standing {
    /// The entries, in order; Delete comes after them, apart.
    pub fn picks(self) -> Vec<Pick> {
        let mut picks = vec![if self.selected {
            Pick::Leave
        } else {
            Pick::Apply
        }];
        if self.selected && self.differs {
            picks.push(Pick::Restore);
        }
        // Nothing to update while the table is the view.
        if self.differs {
            picks.push(Pick::Update);
        }
        picks
    }
}

/// Whether the menu of the row `response` is open: the row stays lit under it.
pub(super) fn is_open(response: &egui::Response) -> bool {
    egui::Popup::is_id_open(&response.ctx, egui::Popup::default_response_id(response))
}

/// Draws the menu of `view` while open, from a right click on its row.
pub(super) fn show(
    g: &GuiApp,
    response: &egui::Response,
    view: &SavedView,
    standing: Standing,
) -> Option<Pick> {
    let theme = g.theme;
    let frame = egui::Frame::new()
        .fill(theme.palette.raised)
        .stroke(crate::gui::widgets::hairline(
            &response.ctx,
            theme.palette.border,
        ))
        .corner_radius(CornerRadius::same(theme.radii.large))
        .shadow(egui::Shadow {
            offset: [0, 10],
            blur: 28,
            spread: 0,
            color: Color32::from_black_alpha(90),
        });
    let mut popup = egui::Popup::context_menu(response).frame(frame);
    // Development aid (debug builds): `GITLAB_TRACKER_GUI_VIEW_MENU=4` keeps the
    // menu of the fourth view open, for a screenshot.
    #[cfg(debug_assertions)]
    if std::env::var("GITLAB_TRACKER_GUI_VIEW_MENU")
        .is_ok_and(|n| n == (standing.index + 1).to_string())
    {
        popup = popup
            .open_memory(Some(egui::SetOpenCommand::Bool(true)))
            .at_position(response.rect.center());
    }
    let mut picked = None;
    popup.show(|ui| {
        ui.set_width(WIDTH);
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::Frame::new()
            .inner_margin(Margin {
                left: 14,
                right: 14,
                top: 12,
                bottom: 10,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.add(
                    egui::Label::new(
                        RichText::new(&view.name).font(fonts::semibold(theme.text_size)),
                    )
                    .truncate(),
                );
                // The popup justifies its content: not a paragraph.
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.label(muted(&theme, describe(g, view)).size(theme.text_size - 1.5));
                });
            });
        super::super::widgets::rule(ui, &theme);
        egui::Frame::new()
            .inner_margin(Margin::same(5))
            .show(ui, |ui| {
                let key = (standing.index + 1).to_string();
                for pick in standing.picks() {
                    let keyed = matches!(pick, Pick::Apply | Pick::Leave) && standing.index < KEYS;
                    if entry(ui, pick, keyed.then_some(key.as_str())) {
                        picked = Some(pick);
                    }
                }
                ui.add(MenuSeparator);
                if entry(ui, Pick::Delete, None) {
                    picked = Some(Pick::Delete);
                }
            });
    });
    picked
}

/// One entry, with its icon; whether it was picked (which closes the menu).
fn entry(ui: &mut Ui, pick: Pick, key: Option<&str>) -> bool {
    let (icon, text) = match pick {
        Pick::Apply => (Icon::List, tl("Apply the view")),
        Pick::Leave => (Icon::Close, tl("Leave the view")),
        Pick::Update => (Icon::Download, tl("Update with the table")),
        Pick::Restore => (Icon::History, tc("saved view", "Restore")),
        Pick::Delete => (Icon::Trash, tl("Delete")),
    };
    let mut item = MenuItem::new(text)
        .icon(move |painter, rect, color| icons::paint(painter, rect, icon, color));
    if let Some(key) = key {
        item = item.keycap(key);
    }
    if pick == Pick::Delete {
        item = item.danger();
    }
    ui.add(item).clicked()
}
