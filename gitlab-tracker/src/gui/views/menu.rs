//! The right-click menu of a saved view, on the surface of the window's other
//! panels (snooze, export): the view and what it keeps, then what to do with it.

use bevel_widgets::kit::MenuSeparator;

use super::super::menus;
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

/// Draws the menu of `view` while open, from a right click on its row.
pub(super) fn show(
    g: &GuiApp,
    response: &egui::Response,
    view: &SavedView,
    standing: Standing,
) -> Option<Pick> {
    let theme = g.theme;
    let key = (standing.index + 1).to_string();
    let mut picked = None;
    menus::context(response, &theme, &format!("view:{key}")).show(|ui| {
        ui.set_width(WIDTH);
        ui.spacing_mut().item_spacing.y = 0.0;
        menus::header(ui, &theme, &view.name, &describe(g, view));
        menus::entries(ui, WIDTH, |ui| {
            for pick in standing.picks() {
                let keyed = matches!(pick, Pick::Apply | Pick::Leave) && standing.index < KEYS;
                let (icon, text) = match pick {
                    Pick::Apply => (Icon::List, tl("Apply the view")),
                    Pick::Leave => (Icon::Close, tl("Leave the view")),
                    Pick::Update => (Icon::Download, tl("Update with the table")),
                    Pick::Restore => (Icon::History, tc("saved view", "Restore")),
                    Pick::Delete => continue,
                };
                if menus::item_with_key(ui, icon, text, keyed.then_some(key.as_str())).clicked() {
                    picked = Some(pick);
                }
            }
            ui.add(MenuSeparator);
            if menus::danger(ui, Icon::Trash, tl("Delete")).clicked() {
                picked = Some(Pick::Delete);
            }
        });
    });
    picked
}
