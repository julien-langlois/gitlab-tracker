//! What a row offers under the pointer, over the end of its title: its page,
//! GitLab, its link, a snooze. All of it is in the row's menu too (a right
//! click, or Shift+F10), which the keyboard reaches.

use super::super::today;
use super::*;
use bevel_widgets::kit::paint::Crisp as _;

/// As tall as the title's line: the line under it (the author, the labels)
/// stays free.
const BUTTON: f32 = 22.0;
const PADDING: f32 = 2.0;

/// Opens the snooze panel of the row `r`, from its menu. egui keeps which popup
/// is open, and forgets it once the row is no longer drawn.
pub(super) fn ask_snooze(ctx: &egui::Context, r: &RowView) {
    egui::Popup::open_id(ctx, r.snooze_panel);
    ctx.data_mut(|d| d.insert_temp(r.snooze_panel, Asked::Now));
}

/// The snooze panel was asked from the row's menu: the keyboard's focus goes to
/// its button, then back to the row once it closes.
#[derive(Clone, Copy, PartialEq)]
enum Asked {
    Now,
    Shown,
}

/// What the bar of buttons says.
#[derive(Default)]
pub(super) struct Picked {
    pub(super) action: Option<RowAction>,
    /// A right click on one of them: the row's menu opens.
    pub(super) menu: Option<egui::Response>,
}

/// The buttons over the end of the `title` cell, while the row `response` is
/// under the pointer (`lit`: how far its highlight is) or its snooze panel open.
pub(super) fn show(
    ui: &mut Ui,
    theme: &Theme,
    title: Rect,
    response: &egui::Response,
    lit: f32,
    r: &RowView,
) -> Picked {
    let mut picked = Picked::default();
    let panel = r.snooze_panel;
    let open = egui::Popup::is_id_open(ui.ctx(), panel);
    let asked: Option<Asked> = ui.data(|d| d.get_temp(panel));
    if asked == Some(Asked::Shown) && !open {
        ui.data_mut(|d| d.remove::<Asked>(panel));
        // Not after a click elsewhere, which chose its own focus.
        if !ui.input(|i| i.pointer.any_click() || i.pointer.any_pressed()) {
            response.request_focus();
        }
    }
    if !(response.contains_pointer() || open) || r.bulk_mode || r.loading {
        return picked;
    }
    let snoozes = r.opened && !r.snoozed;
    let count = 3.0 + f32::from(u8::from(r.opened || r.snoozed));
    let size = Vec2::new(
        BUTTON * count + PADDING * 2.0,
        (BUTTON + PADDING * 2.0).min(title.height() - 2.0),
    );
    // On the title's line: the first of two, or the only one (compact rows).
    let y = if title.height() < ROW_HEIGHT {
        title.center().y
    } else {
        title.top() + 2.0 + size.y / 2.0
    };
    let bar = Rect::from_center_size(egui::pos2(title.right() - size.x / 2.0, y), size);
    let mut ui = ui.new_child(
        UiBuilder::new()
            .max_rect(bar.shrink2(Vec2::new(PADDING, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    if !open {
        ui.multiply_opacity(lit);
    }
    ui.painter().crisp_frame(
        bar,
        CornerRadius::same(theme.radii.medium),
        theme.palette.panel,
        theme.palette.border,
    );
    ui.spacing_mut().item_spacing.x = 0.0;
    let style = theme.icon_button();
    let menu = &mut picked.menu;
    let mut button = |ui: &mut Ui, icon: Icon, text: &str| {
        // "Open in GitLab (O)": its key is a cap in the tooltip, not its name.
        let name = super::super::tip::split_key(text).map_or(text, |(name, _)| name);
        let tip = Tip::plain(text);
        let size = BUTTON.min(bar.height());
        let button = super::super::widgets::icon_button_tip(ui, name, icon, &style, size, tip);
        if button.secondary_clicked() {
            *menu = Some(button.clone());
        }
        button
    };
    let action = &mut picked.action;
    if button(&mut ui, Icon::Expand, tl("Open the MR's page")).clicked() {
        *action = Some(RowAction::Open(r.index));
    }
    if button(&mut ui, Icon::ExternalLink, tl("Open in GitLab (O)")).clicked() {
        *action = Some(RowAction::Then(r.index, Action::OpenSelectedMr));
    }
    if button(&mut ui, Icon::Copy, tl("Copy the link")).clicked() {
        *action = Some(RowAction::CopyLink(r.url.clone()));
    }
    if r.snoozed {
        if button(&mut ui, Icon::Sun, tl("Wake now")).clicked() {
            *action = Some(RowAction::Snooze(r.id.clone(), None));
        }
    } else if snoozes {
        let snooze = button(&mut ui, Icon::Moon, tl("Snooze"));
        if asked == Some(Asked::Now) {
            // The panel's choices come next in the Tab order.
            snooze.request_focus();
            ui.data_mut(|d| d.insert_temp(panel, Asked::Shown));
        }
        if let Some(until) = today::snooze_popup(&ui, theme, &snooze, panel, &r.id, &r.title) {
            *action = Some(RowAction::Snooze(r.id.clone(), Some(until)));
        }
    }
    picked
}
