//! The toolbar above the table: sort, search width, buttons that fold into a menu.

use super::*;
use crate::gui::widgets::button_named;
use bevel_widgets::kit::paint::Crisp as _;

pub(super) const TOOLBAR_HEIGHT: f32 = 52.0;

pub(super) fn toolbar(g: &mut GuiApp, ui: &mut Ui, shown: usize, sizes: &Sizes) {
    let theme = g.theme;
    let (bar, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), TOOLBAR_HEIGHT),
        Sense::hover(),
    );
    ui.painter()
        .hairline_h(bar.x_range(), bar.bottom() - 0.5, theme.palette.border_soft);
    let inner = bar.shrink2(Vec2::new(16.0, 0.0));
    let mut ui = ui.new_child(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Center)),
    );
    let ui = &mut ui;
    ui.spacing_mut().item_spacing.x = 8.0;

    let style = theme.icon_button();
    let views_shown = sizes.views.is_some();
    let label = tl(if views_shown {
        "Hide the views panel (F)"
    } else {
        "Show the views panel (F)"
    });
    if icon_toggle(ui, label, Icon::PanelLeft, &style, 28.0, views_shown).clicked() {
        g.show_views = Some(!views_shown);
    }
    ui.label(semibold(tl("Merge requests"), theme.text_size + 2.0));
    let count = muted(
        &theme,
        tf(
            "{n} of {total}",
            &[
                ("n", &shown.to_string()),
                ("total", &g.app.mrs.len().to_string()),
            ],
        ),
    );
    // What the right side needs, its buttons with their text or their icon
    // alone, and the search at its narrowest: the buttons lose their text
    // before anything overlaps, then the count goes.
    let fit = ToolbarFit::plan(g, ui, &count);
    if fit.count {
        ui.label(count);
    }
    ui.add_space(6.0);
    let icon_only = fit.icon_only;

    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if button_named(
            ui,
            &theme,
            Some(Icon::Clipboard),
            if icon_only { "" } else { tl("Copy checklist") },
            true,
            tl("Copy checklist"),
        )
        .tip(tl(
            "Copy the visible MRs as a Markdown release checklist (E)",
        ))
        .clicked()
        {
            g.pending.push(Action::CopyChecklist);
        }
        super::super::export::button_and_panel(g, ui, icon_only);
        let select = if icon_only { "" } else { tl("Select") };
        if button_named(
            ui,
            &theme,
            Some(Icon::List),
            select,
            g.bulk_mode,
            tl("Select"),
        )
        .tip(tl(
            "Bulk mode: tick several MRs to flag them, copy them or stop tracking them",
        ))
        .clicked()
        {
            g.bulk_mode = !g.bulk_mode;
            if !g.bulk_mode {
                g.marked.clear();
            }
        }
        let outlined = theme.outlined_icon_button();
        let height = theme.spacing.control_height + 2.0;
        if icon_button(ui, tl("Refresh now (R)"), Icon::Refresh, &outlined, height).clicked() {
            g.pending.push(Action::Refresh);
        }
        display_button(g, ui, icon_only);
        search(g, ui);
    });
    milestone_suggestions(g, ui, bar);
}

/// The narrowest the search gets before the toolbar's buttons give up their text.
pub(super) const SEARCH_MIN_WIDTH: f32 = 200.0;

/// How the toolbar fits the width it has.
pub(super) struct ToolbarFit {
    /// The buttons show their icon alone (their tooltip still says what they do).
    pub(super) icon_only: bool,
    /// The "n of total" count is shown.
    pub(super) count: bool,
}

impl ToolbarFit {
    /// Plans the toolbar from the room left after the title (`ui` is placed
    /// right after it) for the count, the buttons and the search.
    pub(super) fn plan(g: &GuiApp, ui: &Ui, count: &RichText) -> Self {
        let theme = &g.theme;
        let spacing = ui.spacing().item_spacing.x;
        let buttons = |icon_only: bool| {
            let text = |s: &str| {
                if icon_only {
                    String::new()
                } else {
                    s.to_string()
                }
            };
            let refresh = theme.spacing.control_height + 2.0;
            [
                (text(tl("Copy checklist")), true),
                (text(tl("Export")), false),
                (text(tl("Select")), false),
                (text(&display_text(g)), false),
            ]
            .iter()
            .map(|(t, primary)| button_width_for(ui, theme, true, t, *primary) + spacing)
            .sum::<f32>()
                + refresh
                + spacing
                + SEARCH_MIN_WIDTH
        };
        let count_width = egui::WidgetText::from(count.clone())
            .into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                egui::TextStyle::Body,
            )
            .size()
            .x
            + spacing;
        // The 6 px set aside before the right side.
        let room = ui.available_width() - 6.0;
        if room >= count_width + buttons(false) {
            Self {
                icon_only: false,
                count: true,
            }
        } else {
            Self {
                icon_only: true,
                count: room >= count_width + buttons(true),
            }
        }
    }
}

/// The display button's text: the sort, and the grouping when there is one.
pub(super) fn display_text(g: &GuiApp) -> String {
    match g.group_by {
        GroupBy::None => sort_label(g.app.sort_column).to_string(),
        group => format!("{} · {}", sort_label(g.app.sort_column), group.label()),
    }
}

/// "↓ Updated": the sort; a click opens the display menu: sort, grouping,
/// density and columns, in one place to leave the search its room. `icon_only`:
/// the arrow alone, for a narrow toolbar.
pub(super) fn display_button(g: &mut GuiApp, ui: &mut Ui, icon_only: bool) {
    let theme = g.theme;
    let icon = match g.app.sort_order {
        SortOrder::Ascending => Icon::ArrowUp,
        SortOrder::Descending => Icon::ArrowDown,
    };
    let text = if icon_only {
        String::new()
    } else {
        display_text(g)
    };
    let response = button_named(ui, &theme, Some(icon), &text, false, &display_text(g)).tip(tl(
        "Sort, grouping, density and columns (S: next sort column, Shift+S: reverse, C: columns)",
    ));
    super::super::menus::dropdown(&response, &theme, "display").show(|ui| {
        // A low window has not the height for them all: they scroll, the bar
        // showing it without a hover.
        let height = ui.ctx().content_rect().height() - 110.0;
        ui.spacing_mut().scroll.dormant_handle_opacity = 0.6;
        egui::ScrollArea::vertical()
            .max_height(height)
            .show(ui, |ui| {
                super::super::menus::entries(ui, 230.0, |ui| display_entries(g, ui));
            });
    });
}

/// The entries of the display menu: sort, order, group, density, columns.
fn display_entries(g: &mut GuiApp, ui: &mut Ui) {
    use super::super::menus::{choice, heading, item, item_with_key};
    use bevel_widgets::kit::MenuSeparator;
    let theme = g.theme;
    heading(ui, &theme, tl("Sort by"));
    for column in [
        SortColumn::UpdatedAt,
        SortColumn::Id,
        SortColumn::Milestone,
        SortColumn::Title,
        SortColumn::MergedAt,
    ] {
        let on = g.app.sort_column == column;
        if choice(ui, &theme, on, sort_label(column)).clicked() && !on {
            g.pending.push(Action::SortBy(column));
        }
    }
    let (icon, reverse) = match g.app.sort_order {
        SortOrder::Ascending => (Icon::ArrowDown, tl("Descending order")),
        SortOrder::Descending => (Icon::ArrowUp, tl("Ascending order")),
    };
    if item_with_key(ui, icon, reverse, Some("Shift+S")).clicked() {
        g.pending.push(Action::ToggleSortOrder);
    }
    ui.add(MenuSeparator);
    heading(ui, &theme, tl("Group"));
    for group in GroupBy::ALL {
        if choice(ui, &theme, g.group_by == group, group.label()).clicked() {
            g.group_by = group;
            g.folded.clear();
        }
    }
    ui.add(MenuSeparator);
    heading(ui, &theme, tl("Density"));
    if choice(ui, &theme, !g.compact, tl("Comfortable")).clicked() {
        g.compact = false;
    }
    if choice(ui, &theme, g.compact, tl("Compact"))
        .tip(tl("One line per MR: twice as many in view"))
        .clicked()
    {
        g.compact = true;
    }
    ui.add(MenuSeparator);
    if item(ui, Icon::Columns, tl("Columns… (C)")).clicked() {
        g.app.input_mode = InputMode::ColumnPicker;
    }
}
