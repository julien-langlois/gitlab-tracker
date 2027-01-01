//! The optional columns' order and widths, as the user left them, and the
//! header's side of it: an edge to drag, a name to drag, a menu.

use std::collections::BTreeMap;

use bevel_widgets::kit::{paint::Crisp as _, MenuSeparator};
use serde::{Deserialize, Serialize};

use super::super::menus;
use super::*;

/// What the user changed of the columns; the rest keeps its default. Columns
/// are named by [`Col::id`]: one this version does not know is left alone.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColumnLayout {
    order: Vec<String>,
    widths: BTreeMap<String, f32>,
}

/// The widest a column gets.
const MAX_WIDTH: f32 = 480.0;
/// What a step of the menu changes a width by.
const STEP: f32 = 24.0;

/// A change asked from the header.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Ask {
    Sort(SortColumn),
    Width(Col, f32),
    DefaultWidth(Col),
    /// Before that column; `None`: last.
    Move(Col, Option<Col>),
    Hide(Col),
    Reset,
}

impl ColumnLayout {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Every column in the user's order. One they never moved (or that is newer
    /// than their order) follows the one it follows by default.
    fn all(&self) -> Vec<Col> {
        let mut all: Vec<Col> = Vec::with_capacity(Col::ALL.len());
        for id in &self.order {
            let known = Col::ALL.into_iter().find(|c| c.id() == id);
            all.extend(known.filter(|c| !all.contains(c)));
        }
        for (i, col) in Col::ALL.into_iter().enumerate() {
            if !all.contains(&col) {
                let before = i.checked_sub(1).map(|i| Col::ALL[i]);
                let at = before.and_then(|b| all.iter().position(|c| *c == b));
                all.insert(at.map_or(0, |at| at + 1), col);
            }
        }
        all
    }

    /// `columns` in the user's order.
    pub(super) fn arrange(&self, columns: Vec<Col>) -> Vec<Col> {
        let mut all = self.all();
        all.retain(|c| columns.contains(c));
        all
    }

    pub(super) fn width(&self, col: Col) -> f32 {
        self.widths
            .get(col.id())
            .filter(|w| w.is_finite())
            .map_or(col.width(), |w| w.clamp(col.min_width(), MAX_WIDTH))
    }

    pub(super) fn is_resized(&self, col: Col) -> bool {
        self.widths.contains_key(col.id())
    }

    fn resize(&mut self, col: Col, width: f32) {
        let width = width.round().clamp(col.min_width(), MAX_WIDTH);
        self.widths.insert(col.id().to_string(), width);
    }

    fn place(&mut self, col: Col, before: Option<Col>) {
        if before == Some(col) {
            return;
        }
        let mut all = self.all();
        all.retain(|c| *c != col);
        let at = before.and_then(|b| all.iter().position(|c| *c == b));
        all.insert(at.unwrap_or(all.len()), col);
        self.order = if all == Col::ALL {
            Vec::new()
        } else {
            all.iter().map(|c| c.id().to_string()).collect()
        };
    }
}

/// Applies what the header asked for.
pub(super) fn apply(g: &mut GuiApp, ask: Ask) {
    match ask {
        Ask::Sort(column) => g.pending.push(Action::SortBy(column)),
        Ask::Width(col, width) => g.column_layout.resize(col, width),
        Ask::DefaultWidth(col) => {
            g.column_layout.widths.remove(col.id());
        }
        Ask::Move(col, before) => g.column_layout.place(col, before),
        Ask::Hide(col) => super::super::dialogs::hide_column(g, col),
        Ask::Reset => g.column_layout = ColumnLayout::default(),
    }
}

/// The header's columns that can change, as drawn.
pub(super) struct Heads<'a> {
    pub layout: &'a ColumnLayout,
    /// Each with its rect, from left to right.
    pub cells: Vec<(Col, Rect)>,
    /// What the title can give to a wider column.
    pub spare: f32,
}

impl<'a> Heads<'a> {
    pub fn of(grid: &Grid, row: Rect, layout: &'a ColumnLayout) -> Self {
        let mut title = 0.0;
        let mut cells = Vec::new();
        for &(cell, x, w) in &grid.cells {
            match cell {
                Cell::Title => title = w,
                Cell::Optional(col) => cells.push((col, grid.rect(row, x, w))),
                _ => {}
            }
        }
        Self {
            layout,
            cells,
            spare: (title - TITLE_COMFORT_WIDTH).max(0.0),
        }
    }

    /// The column a name dropped at `x` goes before; `None`: after the last.
    fn slot(&self, x: f32) -> Option<Col> {
        let after = self.cells.iter().find(|(_, r)| x < r.center().x);
        after.map(|(col, _)| *col)
    }

    /// The name of column `i`, to drag, with its menu; under the caption, which
    /// is drawn after it.
    pub fn name(
        &self,
        ui: &mut Ui,
        theme: &Theme,
        i: usize,
        sort: Option<SortColumn>,
    ) -> Option<Ask> {
        let (col, rect) = self.cells[i];
        let id = ui.scope_id().with(("column", col.id()));
        let response = ui.interact(rect, id, Sense::click_and_drag());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, col.title()));
        let mut ask = sort.filter(|_| response.clicked()).map(Ask::Sort);
        let moving = response.dragged() || response.drag_stopped();
        let lit = response.hovered() || response.has_focus() || menus::is_open(&response);
        if moving || lit {
            let radius = CornerRadius::same(theme.radii.small);
            let area = rect.expand2(Vec2::new(4.0, -5.0));
            ui.painter().rect_filled(area, radius, theme.palette.input);
        }
        if let Some(at) = response.interact_pointer_pos().filter(|_| moving) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            let slot = self.slot(at.x);
            let next = self.cells.get(i + 1).map(|(c, _)| *c);
            let stays = slot == Some(col) || slot == next;
            if !stays {
                let x = match self.cells.iter().find(|(c, _)| Some(*c) == slot) {
                    Some((_, r)) => r.left() - COLUMN_GAP / 2.0,
                    None => self
                        .cells
                        .last()
                        .map_or(at.x, |(_, r)| r.right() + COLUMN_GAP / 2.0),
                };
                let stroke = Stroke::new(2.0, theme.palette.accent);
                ui.painter().vline(x, rect.y_range().shrink(4.0), stroke);
                if response.drag_stopped() {
                    ask = Some(Ask::Move(col, slot));
                }
            }
        }
        ask = ask.or(self.menu(ui, &response, i, sort.is_some()).flatten());
        let mut tip = Tip::new().title(if col == Col::Notes {
            tl("Unresolved threads")
        } else {
            col.title()
        });
        if sort.is_some() {
            tip = tip.note(tl("Sort by this column"));
        }
        if !moving {
            response.rich(tip.hint(tl("Drag to move · right click for more")));
        }
        ask
    }

    fn menu(
        &self,
        ui: &Ui,
        response: &egui::Response,
        i: usize,
        sorts: bool,
    ) -> Option<Option<Ask>> {
        let (col, rect) = self.cells[i];
        let name = format!("column:{}", col.id());
        let entries = |ui: &mut Ui| {
            let mut ask = None;
            let mut entry = |ui: &mut Ui, icon, text: &str, on: bool, what: Ask| {
                let clicked = ui
                    .add_enabled_ui(on, |ui| menus::item(ui, icon, text).clicked())
                    .inner;
                if clicked {
                    ask = Some(what);
                }
            };
            let left = i.checked_sub(1).map(|l| self.cells[l].0);
            let last = i + 1 == self.cells.len();
            let beyond = self.cells.get(i + 2).map(|(c, _)| *c);
            entry(
                ui,
                Icon::ChevronsLeft,
                tl("Move left"),
                left.is_some(),
                Ask::Move(col, left),
            );
            entry(
                ui,
                Icon::ChevronsRight,
                tl("Move right"),
                !last,
                Ask::Move(col, beyond),
            );
            ui.add(MenuSeparator);
            let width = rect.width();
            let wider = (width + STEP).min(width + self.spare);
            entry(
                ui,
                Icon::Plus,
                tl("Wider"),
                self.spare >= 1.0,
                Ask::Width(col, wider),
            );
            let narrower = (width - STEP).max(col.min_width());
            let can = width > col.min_width();
            entry(
                ui,
                Icon::Minimize,
                tl("Narrower"),
                can,
                Ask::Width(col, narrower),
            );
            let resized = self.layout.is_resized(col);
            entry(
                ui,
                Icon::Refresh,
                tl("Default width"),
                resized,
                Ask::DefaultWidth(col),
            );
            ui.add(MenuSeparator);
            if !matches!(col, Col::Ci | Col::Queue) {
                entry(
                    ui,
                    Icon::Close,
                    tl("Hide this column"),
                    true,
                    Ask::Hide(col),
                );
            }
            let changed = !self.layout.is_default();
            entry(
                ui,
                Icon::Columns,
                tl("Reset every column"),
                changed,
                Ask::Reset,
            );
            ask
        };
        const WIDTH: f32 = 230.0;
        if sorts {
            // A click sorts: the menu is the right click's.
            return menus::context(response, WIDTH, &name, (col.title(), tl("Column")), entries);
        }
        let key = |i: &egui::InputState| {
            i.key_pressed(egui::Key::Menu) || (i.modifiers.shift && i.key_pressed(egui::Key::F10))
        };
        if response.secondary_clicked() || (response.has_focus() && ui.input(key)) {
            egui::Popup::open_id(&response.ctx, egui::Popup::default_response_id(response));
        }
        menus::dropdown(response, WIDTH, &name, entries)
    }

    /// The left edge of column `i`, to drag: the columns hang from the right,
    /// so it is the edge that follows the pointer, and the title gives the room.
    pub fn edge(&self, ui: &mut Ui, theme: &Theme, i: usize) -> Option<Ask> {
        let (col, rect) = self.cells[i];
        let x = rect.left() - COLUMN_GAP / 2.0;
        let area = Rect::from_x_y_ranges(x - 4.0..=x + 4.0, rect.y_range());
        let id = ui.scope_id().with(("column_edge", col.id()));
        // Not a stop of the Tab key: the menu resizes too.
        let response = ui
            .interact(area, id, Sense::CLICK | Sense::DRAG)
            .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
        // Where it was caught: the width then, and the pointer.
        let caught = id.with("caught");
        if response.drag_started() {
            if let Some(at) = ui.input(|i| i.pointer.press_origin()) {
                ui.data_mut(|d| d.insert_temp(caught, (rect.width(), at.x)));
            }
        }
        let lit = response.hovered() || response.dragged();
        let along = rect.y_range().shrink(9.0);
        if lit {
            let stroke = Stroke::new(2.0, theme.palette.accent);
            ui.painter().vline(x, along, stroke);
        } else {
            ui.painter().hairline_v(x, along, theme.palette.border_soft);
        }
        if response.double_clicked() {
            return Some(Ask::DefaultWidth(col));
        }
        if response.dragged() {
            let (start, from): (f32, f32) = ui.data(|d| d.get_temp(caught))?;
            let at = response.interact_pointer_pos()?;
            let width = (start + from - at.x).min(rect.width() + self.spare);
            // At the title's limit, a column already wider stays as it is.
            return (width.round() != rect.width().round()).then_some(Ask::Width(col, width));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moved_column_keeps_its_place_and_an_unknown_one_is_left_alone() {
        let mut layout = ColumnLayout::default();
        assert_eq!(layout.all(), Col::ALL);
        layout.place(Col::Ticket, Some(Col::Next));
        assert_eq!(
            layout.arrange(vec![Col::Next, Col::Effort, Col::Ticket]),
            [Col::Ticket, Col::Next, Col::Effort]
        );
        // Written by a newer version, or by hand; and a column it lacks.
        layout.order = vec!["later".into(), "labels".into(), "labels".into()];
        let all = layout.all();
        assert_eq!(all.len(), Col::ALL.len());
        let at = |col| all.iter().position(|c| *c == col);
        assert_eq!(at(Col::Milestone), at(Col::Labels).map(|i| i + 1));
        // Back where it was: nothing left to keep.
        let mut back = ColumnLayout::default();
        back.place(Col::Next, None);
        back.place(Col::Next, Some(Col::Ci));
        assert!(back.is_default());
    }

    #[test]
    fn a_width_stays_within_bounds_and_survives_the_file() {
        let mut layout = ColumnLayout::default();
        layout.resize(Col::Effort, 4.0);
        layout.resize(Col::Labels, 9_000.0);
        layout.resize(Col::Ticket, 181.4);
        let text = serde_json::to_string(&layout).unwrap();
        let back: ColumnLayout = serde_json::from_str(&text).unwrap();
        assert_eq!(back, layout);
        assert_eq!(back.width(Col::Effort), Col::Effort.min_width());
        assert_eq!(back.width(Col::Labels), MAX_WIDTH);
        assert_eq!(back.width(Col::Ticket), 181.0);
        assert_eq!(back.width(Col::Target), Col::Target.width());
    }
}
