//! The settings dialog: a tab per section, the search across them, each setting's control.

use super::*;
use bevel_widgets::kit::paint::Crisp as _;

/// The settings, a tab per section on the left: the window's own first, then
/// the project's. A search goes through every section at once.
/// How many settings are changed and not saved.
pub(super) fn settings(g: &mut GuiApp, ui: &mut Ui) -> usize {
    let theme = g.theme;
    ui.spacing_mut().item_spacing.y = 0.0;
    let sections = sections(g);
    if g.settings_tab != ABOUT && !sections.iter().any(|s| s.key == g.settings_tab) {
        g.settings_tab = sections[0].key.to_string();
    }
    let query = g.settings_search.trim().to_lowercase();
    // One height for every tab: the dialog stays put while they change.
    let height = (ui.ctx().content_rect().height() - 260.0).clamp(300.0, 560.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let nav_rect = Rect::from_min_size(rect.min, Vec2::new(NAV_WIDTH, height));
    ui.painter().rect_filled(nav_rect, 0.0, theme.palette.panel);
    ui.painter().hairline_v(
        nav_rect.right() - 0.5,
        nav_rect.y_range(),
        theme.palette.border_soft,
    );
    let mut nav_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(nav_rect.shrink2(Vec2::new(10.0, 12.0)))
            .layout(Layout::top_down(Align::Min)),
    );
    settings_nav(g, &mut nav_ui, &sections, &query);
    let content_rect = Rect::from_min_max(egui::pos2(nav_rect.right(), rect.top()), rect.max);
    let mut content_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(content_rect)
            .layout(Layout::top_down(Align::Min)),
    );
    egui::ScrollArea::vertical()
        .id_salt(("settings_page", g.settings_tab.clone(), query.is_empty()))
        .auto_shrink(false)
        .max_height(height)
        .show(&mut content_ui, |ui| {
            egui::Frame::new()
                .inner_margin(Margin {
                    left: 26,
                    right: 26,
                    top: 20,
                    bottom: 22,
                })
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if query.is_empty() && g.settings_tab == ABOUT {
                        about_page(g, ui);
                    } else if query.is_empty() {
                        settings_page(g, ui, &sections);
                    } else {
                        settings_found(g, ui, &sections, &query);
                    }
                });
        });

    sections
        .iter()
        .flat_map(|s| &s.rows)
        .filter(|row| row_modified(g, **row))
        .count()
}

/// What is not saved yet, then "Cancel" and "Save".
pub(super) fn settings_footer(
    g: &mut GuiApp,
    row: &mut bevel_widgets::kit::DialogFooter<'_>,
    changes: usize,
) {
    let theme = g.theme;
    row.aside(|ui| {
        if changes > 0 {
            tip_dot(ui, theme.tones.amber.fg, 7.0, tl("Changed, not saved yet"));
            ui.label(
                RichText::new(tn(
                    changes as u64,
                    "{n} unsaved change",
                    "{n} unsaved changes",
                ))
                .color(theme.palette.text_secondary),
            );
        } else {
            ui.label(muted(&theme, tl("Esc to cancel")));
        }
    });
    row.buttons(|ui| {
        if button(ui, &theme, None, tl("Save"), true).clicked() {
            g.pending.push(Action::SaveSettings);
            g.save_language();
            g.save_rail();
            g.settings_search.clear();
            g.about.forget();
            g.app.input_mode = InputMode::Normal;
        }
        if button(ui, &theme, None, tl("Cancel"), false).clicked() {
            close(g);
        }
    });
}

/// The settings' side: the search, then a tab per section. A section with
/// unsaved changes carries a dot; while searching, each tab counts its matches.
pub(super) fn settings_nav(g: &mut GuiApp, ui: &mut Ui, sections: &[Section], query: &str) {
    let theme = g.theme;
    let active = !g.settings_search.is_empty();
    let search = super::super::widgets::field(
        ui,
        &theme,
        &mut g.settings_search,
        "settings_search",
        super::super::widgets::FieldLook {
            hint: tl("Search settings"),
            icon: Some(Icon::Search),
            width: ui.available_width(),
            active,
        },
    );
    // Escape in the field empties it before it closes the dialog.
    if search.has_focus()
        && active
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
    {
        g.settings_search.clear();
    }
    ui.add_space(12.0);
    let mut picked = None;
    // The tab just opened, from here or from elsewhere, is brought into view.
    let shown_id = ui.scope_id().with("settings_tab_shown");
    let opened = ui.data(|d| d.get_temp::<String>(shown_id)).as_deref() != Some(&g.settings_tab);
    // The tabs scroll in a short window; the search and About stay put.
    let foot = 44.0 + 9.0;
    let tabs_height = (ui.available_height() - foot - 8.0).max(34.0);
    egui::ScrollArea::vertical()
        .id_salt("settings_tabs")
        .auto_shrink(false)
        .max_height(tabs_height)
        .show(ui, |ui| {
            for (index, section) in sections.iter().enumerate() {
                // "This window" over the window's own sections, "This project" over the rest.
                let window = WINDOW_SECTIONS.contains(&section.key);
                let first_of_group =
                    index == 0 || WINDOW_SECTIONS.contains(&sections[index - 1].key) != window;
                if first_of_group {
                    if index > 0 {
                        ui.add_space(12.0);
                    }
                    ui.horizontal(|ui| {
                        ui.add_space(10.0);
                        ui.add(bevel_widgets::kit::SectionHeader::new(
                            &tl(if window {
                                "This window"
                            } else {
                                "This project"
                            })
                            .to_uppercase(),
                        ));
                    });
                    ui.add_space(4.0);
                }
                let found = if query.is_empty() {
                    section.rows.len()
                } else {
                    section
                        .rows
                        .iter()
                        .filter(|row| row_matches(g, **row, query))
                        .count()
                };
                let modified = section.rows.iter().any(|row| row_modified(g, *row));
                let selected = query.is_empty() && section.key == g.settings_tab;
                let title = section_title(section.key);
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::hover());
                let response = bevel_widgets::tabs::Tab::new(
                    ui.scope_id().with(("settings_tab", section.key)),
                    title,
                    selected,
                )
                .focus_stroke(Stroke::new(2.0, theme.palette.accent))
                .show_at(ui, rect, |ui, response| {
                    let p = &theme.palette;
                    let painter = ui.painter();
                    let radius = CornerRadius::same(theme.radii.medium);
                    if selected {
                        painter.rect_filled(rect, radius, p.selection);
                        painter.rect_filled(
                            Rect::from_min_size(
                                rect.left_top() + Vec2::new(0.0, 9.0),
                                Vec2::new(3.0, rect.height() - 18.0),
                            ),
                            CornerRadius::same(2),
                            p.accent,
                        );
                    } else if response.hovered() {
                        painter.rect_filled(rect, radius, p.raised);
                    }
                    let dim = !query.is_empty() && found == 0;
                    let color = if selected || (response.hovered() && !dim) {
                        p.text
                    } else if dim {
                        p.text_muted.gamma_multiply(0.6)
                    } else {
                        p.text_secondary
                    };
                    let icon_color = if selected { p.accent } else { color };
                    let icon_rect = Rect::from_center_size(
                        egui::pos2(rect.left() + 21.0, rect.center().y),
                        Vec2::splat(16.0),
                    );
                    icons::paint(painter, icon_rect, section_icon(section.key), icon_color);
                    // On the right: the matches while searching, a dot for unsaved changes.
                    let mut right = rect.right() - 10.0;
                    if !query.is_empty() && found > 0 {
                        let galley = painter.layout_no_wrap(
                            found.to_string(),
                            bevel_theme::fonts::medium(theme.text_size - 2.0),
                            p.text_muted,
                        );
                        right -= galley.size().x;
                        painter.galley(
                            egui::pos2(right, rect.center().y - galley.size().y / 2.0),
                            galley,
                            p.text_muted,
                        );
                        right -= 8.0;
                    }
                    if modified {
                        painter.circle_filled(
                            egui::pos2(right - 3.5, rect.center().y),
                            3.5,
                            theme.tones.amber.fg,
                        );
                        right -= 15.0;
                    }
                    let font = if selected {
                        bevel_theme::fonts::semibold(theme.text_size - 0.5)
                    } else {
                        bevel_theme::fonts::medium(theme.text_size - 0.5)
                    };
                    let left = rect.left() + 38.0;
                    let galley = one_line(ui, title, font, color, right - left);
                    painter.galley(
                        egui::pos2(left, rect.center().y - galley.size().y / 2.0),
                        galley,
                        color,
                    );
                });
                let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                if modified {
                    response.clone().tip(tl("Changed, not saved yet"));
                }
                if selected && opened {
                    // Until it is: the dialog's first frames are not at its size yet.
                    let view = ui.clip_rect().y_range().expand(0.5);
                    if view.contains(rect.top()) && view.contains(rect.bottom()) {
                        ui.data_mut(|d| d.insert_temp(shown_id, g.settings_tab.clone()));
                    } else {
                        response.scroll_to_me_animation(None, egui::style::ScrollAnimation::none());
                    }
                }
                if response.clicked() {
                    picked = Some(section.key);
                }
                ui.add_space(2.0);
            }
        });
    // At the foot, under a rule: About, the version below it.
    let build = crate::build_info::Build::current();
    ui.add_space((ui.available_height() - foot).max(8.0));
    let (rule, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hairline_h(
        rule.x_range().expand(10.0),
        rule.center().y,
        theme.palette.border_soft,
    );
    ui.add_space(8.0);
    if about_entry(g, ui, &build) {
        picked = Some(ABOUT);
        g.about.forget();
    }
    if let Some(key) = picked {
        g.settings_tab = key.to_string();
        g.settings_search.clear();
    }
}

/// The tab picked: its title, what it is about, then its rows.
pub(super) fn settings_page(g: &mut GuiApp, ui: &mut Ui, sections: &[Section]) {
    let theme = g.theme;
    let Some(section) = sections.iter().find(|s| s.key == g.settings_tab) else {
        return;
    };
    ui.label(semibold(section_title(section.key), theme.text_size + 5.0));
    if let Some(about) = section_about(section.key) {
        ui.add_space(4.0);
        ui.label(muted(&theme, about));
    }
    ui.add_space(16.0);
    match section.key {
        "Pages" => pages_page(g, ui),
        "Startup" => startup_page(g, ui),
        super::super::availability::SETTINGS_TAB => {
            let id_at = |g: &GuiApp, row: &Row| match row {
                Row::Item(i) => g.app.settings_editor.items.get(*i).map(|item| item.def.id),
                _ => None,
            };
            let others = |g: &GuiApp, row: &Row| {
                id_at(g, row) == Some(crate::settings_core::USE_ABSENCES_SETTING)
            };
            let first: Vec<Row> = section
                .rows
                .iter()
                .copied()
                .filter(|r| others(g, r))
                .collect();
            if !first.is_empty() {
                card(ui, &theme, |ui| setting_rows(g, ui, &first));
                ui.add_space(18.0);
            }
            super::settings_availability::page(g, ui);
            super::settings_holidays::block(g, ui);
            let holidays = super::settings_holidays::setting_index(g);
            let rows: Vec<Row> = section
                .rows
                .iter()
                .copied()
                .filter(|r| matches!(r, Row::Item(i) if Some(*i) != holidays) && !others(g, r))
                .collect();
            if !rows.is_empty() {
                ui.add_space(18.0);
                ui.label(semibold(tl("Read from GitLab"), theme.text_size - 0.5));
                ui.add_space(6.0);
                card(ui, &theme, |ui| setting_rows(g, ui, &rows));
                super::settings_availability::status_line(g, ui);
            }
            super::settings_availability::calendar_block(g, ui);
        }
        _ => {
            let rows = section.rows.clone();
            card(ui, &theme, |ui| setting_rows(g, ui, &rows));
        }
    }
}

/// The rows answering the search, by section.
pub(super) fn settings_found(g: &mut GuiApp, ui: &mut Ui, sections: &[Section], query: &str) {
    let theme = g.theme;
    let mut any = false;
    for section in sections {
        let rows: Vec<Row> = section
            .rows
            .iter()
            .copied()
            .filter(|row| row_matches(g, *row, query))
            .collect();
        if rows.is_empty() {
            continue;
        }
        if any {
            ui.add_space(18.0);
        }
        any = true;
        caption(ui, &theme, section_title(section.key));
        ui.add_space(2.0);
        match section.key {
            "Pages" => pages_page(g, ui),
            "Startup" => startup_page(g, ui),
            _ => card(ui, &theme, |ui| setting_rows(g, ui, &rows)),
        }
    }
    if !any {
        ui.add_space(40.0);
        ui.vertical_centered(|ui| {
            ui.label(semibold(tl("No setting found"), theme.text_size + 1.0));
            ui.add_space(4.0);
            ui.label(muted(
                &theme,
                tf(
                    "Nothing matches “{query}” in the settings' names and help.",
                    &[("query", g.settings_search.trim())],
                ),
            ));
        });
    }
}

/// `rows`, a rule between two.
pub(super) fn setting_rows(g: &mut GuiApp, ui: &mut Ui, rows: &[Row]) {
    let theme = g.theme;
    for (j, row) in rows.iter().enumerate() {
        if j > 0 {
            rule(ui, &theme);
        }
        setting(g, ui, *row);
    }
}

/// One setting: its name and help, then its control on the right, or below
/// for a text (a list of branches, of crons…).
pub(super) fn setting(g: &mut GuiApp, ui: &mut Ui, row: Row) {
    let theme = g.theme;
    let (label, help) = row_text(g, row);
    let modified = row_modified(g, row);
    let (enabled, nested) = row_state(g, row);
    // A text runs under its help, except the team's place: two lists beside it.
    // The theme's cards too: the row's whole width.
    let stacked = row == Row::Theme
        || matches!(row, Row::Item(i)
        if g.app.settings_editor.items[i].def.kind == ProjectSettingKind::Text
            && g.app.settings_editor.items[i].def.id != crate::settings_core::PUBLIC_HOLIDAYS_SETTING);
    let indent: i8 = if nested { 20 } else { 0 };
    egui::Frame::new()
        .inner_margin(Margin {
            left: 18 + indent,
            right: 16,
            top: 14,
            bottom: 14,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add_enabled_ui(enabled, |ui| {
                let text = |ui: &mut Ui, width: f32| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(width, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(width);
                            ui.spacing_mut().item_spacing.y = 4.0;
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                ui.label(
                                    RichText::new(label)
                                        .font(bevel_theme::fonts::medium(theme.text_size)),
                                );
                                if modified {
                                    tip_dot(
                                        ui,
                                        theme.tones.amber.fg,
                                        6.0,
                                        tl("Changed, not saved yet"),
                                    );
                                }
                            });
                            ui.label(muted(&theme, help).size(theme.text_size - 1.5));
                        },
                    );
                };
                if stacked {
                    text(ui, ui.available_width());
                    ui.add_space(10.0);
                    control(g, ui, row);
                    return;
                }
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = CONTROL_GAP;
                    let room = control_width(g, ui, row);
                    text(ui, ui.available_width() - room - CONTROL_GAP);
                    // Last, once the text set the row's height: centered on it.
                    let height = ui.min_rect().height();
                    ui.allocate_ui_with_layout(
                        Vec2::new(ui.available_width(), height),
                        Layout::right_to_left(Align::Center),
                        |ui| control(g, ui, row),
                    );
                });
            });
        });
}

/// The room between a row's help and its control.
const CONTROL_GAP: f32 = 28.0;

/// The labels of the choice between the two ways new MRs come in.
fn discover_labels() -> [&'static str; 2] {
    [tl("Automatic"), tl("By hand")]
}

/// The room a row's control takes on its right: the help runs up to it.
/// Measured where the text depends on the language (a French label is longer).
pub(super) fn control_width(g: &GuiApp, ui: &Ui, row: Row) -> f32 {
    let theme = g.theme;
    match row {
        Row::Item(i) if g.app.settings_editor.items[i].def.id == DISCOVER_SETTING => {
            super::super::board::segmented_width(ui, &discover_labels())
        }
        Row::Item(i)
            if g.app.settings_editor.items[i].def.id
                == crate::settings_core::PUBLIC_HOLIDAYS_SETTING =>
        {
            super::settings_holidays::control_width()
        }
        Row::Item(i) => match g.app.settings_editor.items[i].def.kind {
            ProjectSettingKind::Bool => 40.0,
            ProjectSettingKind::U64 { .. } => {
                number_control_width(ui, &theme, unit(g.app.settings_editor.items[i].def.id))
            }
            ProjectSettingKind::Text => CONTROL_WIDTH,
        },
        Row::Language => CONTROL_WIDTH,
        Row::Theme => 0.0,
        Row::UpdateCheck | Row::ReduceMotion => 40.0,
        Row::OpenMrs => super::super::widgets::button_width_for(
            ui,
            &theme,
            true,
            tl("Track every open MR"),
            false,
        ),
        // Drawn by their own pages (see `settings_pages`).
        Row::Persona | Row::RailPages | Row::Start | Row::Absences => 0.0,
    }
}

pub(super) fn control(g: &mut GuiApp, ui: &mut Ui, row: Row) {
    let theme = g.theme;
    match row {
        Row::Item(i)
            if g.app.settings_editor.items[i].def.id
                == crate::settings_core::PUBLIC_HOLIDAYS_SETTING =>
        {
            super::settings_holidays::team_control(g, ui, i);
        }
        Row::UpdateCheck => {
            if switch(ui, &theme, g.update_check, "").clicked() {
                g.set_update_check(!g.update_check);
            }
        }
        Row::ReduceMotion => {
            if switch(ui, &theme, g.reduce_motion, "").clicked() {
                g.reduce_motion = !g.reduce_motion;
            }
        }
        Row::Language => language_control(ui, &mut g.language_draft),
        Row::Persona | Row::RailPages | Row::Start | Row::Absences => {}
        Row::Theme => super::settings_theme::cards(g, ui),
        Row::OpenMrs => open_mrs_control(g, ui),
        Row::Item(i) if g.app.settings_editor.items[i].def.id == DISCOVER_SETTING => {
            if let ProjectSettingValue::Bool(on) = &mut g.app.settings_editor.items[i].value {
                let labels = discover_labels();
                let width = super::super::board::segmented_width(ui, &labels);
                ui.allocate_ui_with_layout(
                    Vec2::new(width, 28.0),
                    Layout::right_to_left(Align::Center),
                    |ui| {
                        let selected = usize::from(!*on);
                        if let Some(i) = super::super::board::segmented(
                            ui,
                            &theme,
                            "settings_discover",
                            &labels,
                            selected,
                        ) {
                            *on = i == 0;
                        }
                    },
                );
            }
        }
        Row::Item(i) => {
            let item = &mut g.app.settings_editor.items[i];
            match (&item.def.kind, &mut item.value) {
                (ProjectSettingKind::Bool, ProjectSettingValue::Bool(on)) => {
                    if switch(ui, &theme, *on, "").clicked() {
                        *on = !*on;
                    }
                }
                (ProjectSettingKind::U64 { min, step }, ProjectSettingValue::U64(n)) => {
                    // The kit's number field works in f64: exact for every count a
                    // setting holds (under 2^53).
                    let mut value = *n as f64;
                    let mut field = bevel_widgets::kit::NumberField::new(&mut value)
                        .range(*min as f64..=u64::MAX as f64)
                        .step(*step as f64)
                        .width(NUMBER_WIDTH)
                        .name(tl(item.def.label))
                        .button_names(tl("Decrease"), tl("Increase"))
                        .id_salt(item.def.id);
                    if let Some(unit) = unit(item.def.id) {
                        field = field.unit(tl(unit));
                    }
                    if field.show(ui).changed() {
                        *n = value as u64;
                    }
                }
                (ProjectSettingKind::Text, ProjectSettingValue::Text(text)) => {
                    let id = item.def.id;
                    if id == "core.name" {
                        let changed = bevel_widgets::kit::Field::new(text)
                            .hint(tl("Project id"))
                            .width(320.0)
                            .clear_button(None)
                            .id_salt(id)
                            .show(ui)
                            .changed();
                        if changed {
                            cut_to(text, crate::settings_core::MAX_PROJECT_NAME_CHARS);
                        }
                    } else {
                        // Branch patterns, crons, accounts: code, in full width.
                        bevel_widgets::kit::Field::new(text)
                            .mono()
                            .clear_button(None)
                            .id_salt(id)
                            .show(ui);
                    }
                }
                _ => {
                    ui.label(muted(&theme, "—"));
                }
            }
        }
    }
}

/// "Track every open MR": how many are tracked, and the button reading the
/// others from GitLab (at once, not on Save; a spinner while it reads).
pub(super) fn open_mrs_control(g: &mut GuiApp, ui: &mut Ui) {
    let theme = g.theme;
    if g.app.open_mrs_reading {
        spinner(ui, 12.0, theme.palette.accent);
        ui.label(muted(&theme, tl("Reading GitLab…")));
        return;
    }
    let response = button(
        ui,
        &theme,
        Some(Icon::Refresh),
        tl("Track every open MR"),
        false,
    );
    if response.clicked() {
        g.pending.push(Action::TrackOpenMrs);
    }
}

/// The language dropdown: the system's language first, then each catalog's.
pub(super) fn language_control(ui: &mut Ui, language: &mut Option<String>) {
    let system = tf(
        "System ({language})",
        &[("language", super::super::i18n::system_language_name())],
    );
    let languages = super::super::i18n::languages();
    // The system's language first, then each catalog's; a code no catalog has
    // shows as nothing chosen.
    let mut names: Vec<&str> = vec![system.as_str()];
    names.extend(languages.iter().map(|(_, name)| *name));
    let mut index = match language.as_deref() {
        None => 0,
        Some(code) => languages
            .iter()
            .position(|(c, _)| *c == code)
            .map_or(usize::MAX, |i| i + 1),
    };
    let response = bevel_widgets::kit::Select::new(&mut index, &names)
        .name(tl("Language"))
        // Room for "System (Português (Brasil))", "Системна (Українська)".
        .width(CONTROL_WIDTH.max(230.0))
        .id_salt("language")
        .show(ui);
    if response.changed() {
        *language = index
            .checked_sub(1)
            .and_then(|i| languages.get(i))
            .map(|(code, _)| code.to_string());
    }
}

/// Cuts `text` to `limit` characters: the kit's field has no length limit.
fn cut_to(text: &mut String, limit: usize) {
    if let Some((end, _)) = text.char_indices().nth(limit) {
        text.truncate(end);
    }
}

/// The width of the value in a number setting's field, between its buttons.
const NUMBER_WIDTH: f32 = 64.0;

/// A number setting's field: its two 28-point buttons, the value, and its unit.
fn number_control_width(ui: &Ui, theme: &Theme, unit: Option<&str>) -> f32 {
    let unit = unit.map_or(0.0, |u| {
        ui.painter()
            .layout_no_wrap(
                tl(u).to_owned(),
                egui::FontId::proportional(theme.text_size),
                Color32::PLACEHOLDER,
            )
            .size()
            .x
            + 8.0
    });
    28.0 * 2.0 + NUMBER_WIDTH + unit
}

/// The unit of a number setting, from its id's suffix (`…_secs`, `…_days`…).
pub(super) fn unit(id: &str) -> Option<&'static str> {
    [
        ("_secs", "s"),
        ("_days", "days"),
        ("_hours", "h"),
        ("_weeks", "weeks"),
    ]
    .into_iter()
    .find(|(suffix, _)| id.ends_with(suffix))
    .map(|(_, unit)| unit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_cut_to_its_limit_on_a_character_boundary() {
        let mut name = "Équipe Paiements".to_string();
        cut_to(&mut name, 6);
        assert_eq!(name, "Équipe");
        let mut short = "API".to_string();
        cut_to(&mut short, 6);
        assert_eq!(short, "API");
    }
}
