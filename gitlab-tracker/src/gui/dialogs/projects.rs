//! The project picker, the project form in the dialogs' shell, and Log time.

use super::*;
use crate::storage::ProjectEntry;

/// The projects of `projects.toml`: a click shows its tab, opening it when
/// needed; Edit and Remove show on the row under the pointer or the keyboard.
/// "New project…" opens the project form.
pub(super) fn projects(g: &mut GuiApp, ui: &mut Ui) {
    let theme = g.theme;
    let mut picked = None;
    let mut edit = None;
    let mut remove = None;
    body(ui, |ui| {
        egui::ScrollArea::vertical()
            .max_height(380.0)
            .show(ui, |ui| {
                ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
                    for (i, project) in g.app.project_picker.iter().enumerate() {
                        let current = crate::storage::is_same_project(
                            project,
                            &g.app.base_url,
                            &g.app.project_id,
                        );
                        let open = g.tab_of(&project.gitlab_url, &project.project_id).is_some();
                        let blocked = g.removal_blocked(project);
                        let action = project_row(ui, &theme, project, i, current, open, blocked);
                        match action {
                            Some(RowAction::Open) if !current => picked = Some(i),
                            Some(RowAction::Edit) => edit = Some(i),
                            Some(RowAction::Remove) => remove = Some(i),
                            _ => {}
                        }
                        ui.add_space(4.0);
                    }
                });
            });
        if g.app.project_picker.is_empty() {
            ui.label(muted(&theme, tl("No project in projects.toml.")));
        }
    });
    if let Some(entry) = picked.and_then(|i| g.app.project_picker.get(i).cloned()) {
        g.pending.push(Action::SwitchProject(Box::new(entry)));
        g.app.input_mode = InputMode::Normal;
    }
    if let Some(entry) = edit.and_then(|i| g.app.project_picker.get(i).cloned()) {
        g.app.input_mode = InputMode::Normal;
        open_edit(g, entry);
    }
    if let Some(entry) = remove.and_then(|i| g.app.project_picker.get(i).cloned()) {
        g.removing = Some(crate::gui::project_admin::Removal::new(
            entry,
            &g.app.project_picker,
        ));
    }
    footer(ui, &theme, |ui| {
        ui.label(muted(&theme, tl("Esc to cancel")));
        buttons(ui, |ui| {
            if button(ui, &theme, Some(Icon::Plus), tl("New project…"), true).clicked() {
                g.app.input_mode = InputMode::Normal;
                g.wizard = Some(super::super::setup::ProjectForm::new(
                    &g.ctx,
                    super::super::setup::Mode::New,
                ));
            }
            if button(ui, &theme, None, tl("Close"), false).clicked() {
                close(g);
            }
        });
    });
}

/// Opens the edit form of `entry`.
pub(in crate::gui) fn open_edit(g: &mut GuiApp, entry: ProjectEntry) {
    g.wizard = Some(super::super::setup::ProjectForm::new(
        &g.ctx,
        super::super::setup::Mode::Edit {
            entry: Box::new(entry),
        },
    ));
}

/// What a project row was asked for.
enum RowAction {
    Open,
    Edit,
    Remove,
}

/// A project of the picker: its name over its instance and id, its state, and
/// Edit / Remove while the pointer or the keyboard is on the row.
fn project_row(
    ui: &mut Ui,
    theme: &Theme,
    project: &ProjectEntry,
    index: usize,
    current: bool,
    open: bool,
    blocked: Option<&'static str>,
) -> Option<RowAction> {
    let name = project.name.as_deref().unwrap_or(&project.project_id);
    let id = ui.make_persistent_id(("project_row", index));
    // Its buttons stay while one of them has the keyboard (from the last frame).
    let focus_in = ui.data(|d| d.get_temp::<bool>(id).unwrap_or(false));
    let mut action = None;
    let mut focused = false;
    let row = ui
        .scope_builder(
            egui::UiBuilder::new()
                .id_salt(id)
                .sense(egui::Sense::click()),
            |ui| {
                let response = ui.response();
                let lit = response.contains_pointer() || response.has_focus() || focus_in;
                egui::Frame::new()
                    .fill(if current {
                        theme.palette.selection
                    } else if lit {
                        theme.palette.raised
                    } else {
                        theme.palette.panel
                    })
                    .stroke(crate::gui::widgets::hairline(
                        ui.ctx(),
                        if current {
                            theme.palette.accent.gamma_multiply(0.6)
                        } else {
                            theme.palette.border
                        },
                    ))
                    .corner_radius(CornerRadius::same(theme.radii.large))
                    .inner_margin(Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.label(semibold(name, theme.text_size));
                                ui.label(muted(
                                    theme,
                                    format!("{} · {}", project.gitlab_url, project.project_id),
                                ));
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if lit {
                                    let widgets = super::super::widgets::row_button;
                                    let remove = ui
                                        .add_enabled_ui(blocked.is_none(), |ui| {
                                            widgets(ui, Icon::Trash, tl("Remove"))
                                        })
                                        .inner;
                                    let remove = match blocked {
                                        Some(why) => remove.tip(why),
                                        None => remove,
                                    };
                                    let edit = widgets(ui, Icon::Pencil, tl("Edit"));
                                    focused = remove.has_focus() || edit.has_focus();
                                    if edit.clicked() {
                                        action = Some(RowAction::Edit);
                                    }
                                    if remove.clicked() {
                                        action = Some(RowAction::Remove);
                                    }
                                }
                                let state = if current {
                                    Some(tl("Shown"))
                                } else if open {
                                    Some(tl("In a tab"))
                                } else {
                                    None
                                };
                                if let Some(state) = state {
                                    super::super::widgets::badge(
                                        ui,
                                        theme,
                                        state,
                                        theme.tones.green,
                                    );
                                }
                            });
                        });
                    });
            },
        )
        .response;
    ui.data_mut(|d| d.insert_temp(id, focused));
    let row = row.on_hover_cursor(egui::CursorIcon::PointingHand);
    row.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    if row.clicked() && action.is_none() {
        action = Some(RowAction::Open);
    }
    action
}

/// A key of the removed project: the kit's check box to delete it too, its
/// instance under it; or, when other projects use it, a key and why it stays.
fn key_row(
    ui: &mut Ui,
    theme: &Theme,
    (name, ask): (&str, &str),
    url: &str,
    shared: bool,
    delete: &mut bool,
) {
    egui::Frame::new()
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let state = if shared {
                    tl("Kept: other projects use it")
                } else if *delete {
                    tl("Deleted too")
                } else {
                    tl("Kept")
                };
                let state = muted(theme, state).size(theme.text_size - 1.5);
                let state_width = ui
                    .painter()
                    .layout_no_wrap(
                        state.text().to_owned(),
                        egui::FontId::proportional(theme.text_size - 1.5),
                        theme.palette.text_muted,
                    )
                    .size()
                    .x;
                ui.vertical(|ui| {
                    ui.set_max_width(ui.available_width() - state_width - 10.0);
                    if shared {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.horizontal(|ui| {
                            // As wide as the kit's box and its gap: the instance
                            // lines up with the other row's.
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let (tile, _) =
                                ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
                            super::super::icons::paint(
                                ui.painter(),
                                tile.shrink(1.0),
                                Icon::Key,
                                theme.palette.text_muted,
                            );
                            ui.label(RichText::new(name).size(theme.text_size));
                        });
                        egui::Frame::new()
                            .inner_margin(Margin {
                                left: 24,
                                ..Margin::ZERO
                            })
                            .show(ui, |ui| {
                                ui.label(muted(theme, url).size(theme.text_size - 1.5));
                            });
                    } else {
                        ui.add(bevel_widgets::kit::Checkbox::new(delete, ask).detail(url));
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(state);
                });
            });
        });
}

/// The confirmation of a project's removal: what goes for good, the keys
/// that stay or may go too.
pub(super) fn removal(g: &mut GuiApp, ctx: &egui::Context) {
    let theme = g.theme;
    let Some(removal) = g.removing.as_mut() else {
        return;
    };
    let name = removal
        .entry
        .name
        .clone()
        .unwrap_or_else(|| removal.entry.project_id.clone());
    let frame = egui::Frame::new()
        .fill(theme.palette.raised)
        .stroke(crate::gui::widgets::hairline(ctx, theme.palette.border))
        .corner_radius(CornerRadius::same(theme.radii.large))
        .inner_margin(Margin::same(1));
    let mut closed = false;
    let mut confirmed = false;
    let width = (ctx.content_rect().width() - 96.0).clamp(420.0, 520.0);
    let response = egui::Modal::new(egui::Id::unique("project_removal"))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 0.0;
            let subtitle = format!(
                "{} · {}",
                removal.entry.gitlab_url, removal.entry.project_id
            );
            closed = header(
                ui,
                &theme,
                Icon::Trash,
                &tf("Remove {project}?", &[("project", &name)]),
                Some(&subtitle),
            );
            rule(ui, &theme);
            body(ui, |ui| {
                bevel_widgets::kit::Callout::new(tl(
                    "Its tab closes and it leaves projects.toml. Everything this computer kept of it is deleted: its tracked MRs, flags and notes, their history and its statistics. Adding it again starts from nothing.",
                ))
                .title(tl("Its local data is deleted and cannot be recovered"))
                .status(bevel_widgets::kit::Status::Danger)
                .tone(theme.tones.red)
                .show(ui);
                ui.add_space(18.0);
                ui.label(
                    semibold(tl("Keys in the keyring").to_uppercase(), theme.text_size - 2.5)
                        .color(theme.palette.text_muted),
                );
                ui.add_space(6.0);
                let gitlab = removal.entry.gitlab_url.trim_end_matches('/').to_string();
                let tracker = removal
                    .entry
                    .tracker
                    .as_ref()
                    .map(|t| t.url.trim_end_matches('/').to_string());
                crate::gui::widgets::card_frame(ui, &theme)
                    .inner_margin(Margin::ZERO)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 0.0;
                        key_row(
                            ui,
                            &theme,
                            (tl("GitLab token"), tl("Also delete the GitLab token")),
                            &gitlab,
                            removal.token_shared,
                            &mut removal.forget.gitlab,
                        );
                        if let Some(url) = &tracker {
                            rule(ui, &theme);
                            key_row(
                                ui,
                                &theme,
                                (
                                    tl("Ticket tracker's key"),
                                    tl("Also delete the ticket tracker's key"),
                                ),
                                url,
                                removal.tracker_shared,
                                &mut removal.forget.tracker,
                            );
                        }
                    });
            });
            footer(ui, &theme, |ui| {
                ui.label(muted(&theme, tl("Esc to cancel")));
                buttons(ui, |ui| {
                    if crate::gui::widgets::danger_button(ui, Some(Icon::Trash), tl("Remove for good"))
                        .clicked()
                    {
                        confirmed = true;
                    }
                    if button(ui, &theme, None, tl("Cancel"), false).clicked() {
                        closed = true;
                    }
                });
            });
        });
    if confirmed {
        if let Some(removal) = g.removing.take() {
            g.remove_project(removal);
        }
    } else if closed || response.should_close() {
        g.removing = None;
    }
}

/// The project form, as a dialog in the shell of the others: a new project,
/// or the tokens of one.
pub(super) fn wizard(g: &mut GuiApp, ctx: &egui::Context) {
    let theme = g.theme;
    let Some(form) = g.wizard.as_mut() else {
        return;
    };
    let frame = egui::Frame::new()
        .fill(theme.palette.raised)
        .stroke(crate::gui::widgets::hairline(ctx, theme.palette.border))
        .corner_radius(CornerRadius::same(theme.radii.large))
        .inner_margin(Margin::same(1));
    let mut outcome = form.poll();
    let mut closed = false;
    let width = (ctx.content_rect().width() - 96.0).clamp(480.0, 620.0);
    let response = egui::Modal::new(egui::Id::unique("project_form"))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 0.0;
            closed = header(
                ui,
                &theme,
                form.icon(),
                &form.title(),
                Some(form.subtitle()),
            );
            rule(ui, &theme);
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.y = theme.spacing.item.y;
                // The new project's form is long: it scrolls in a low window.
                let height = (ctx.content_rect().height() - 220.0).clamp(220.0, 640.0);
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .show(ui, |ui| body(ui, |ui| form.body(ui, &theme)));
            });
            // The check's verdict stays in view, whatever the scroll.
            if form.has_verdict() {
                egui::Frame::new()
                    .inner_margin(Margin {
                        left: 20,
                        right: 20,
                        top: 0,
                        bottom: 14,
                    })
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        form.verdict(ui, &theme);
                    });
            }
            footer(ui, &theme, |ui| {
                if let super::super::setup::Outcome::Cancelled = form.footer(ui, &theme, true) {
                    outcome = super::super::setup::Outcome::Cancelled;
                }
            });
        });
    let mode = form.mode().clone();
    if (closed || response.should_close()) && !form.is_busy() {
        outcome = super::super::setup::Outcome::Cancelled;
    }
    match outcome {
        super::super::setup::Outcome::Open => {}
        super::super::setup::Outcome::Cancelled => g.wizard = None,
        super::super::setup::Outcome::Saved(entry) => {
            let typed = g.wizard.take().map(|f| f.typed_token()).unwrap_or_default();
            use super::super::setup::{Kind, Mode};
            match mode {
                Mode::Tokens { .. } => {
                    // Asked once: a key left empty opens the project without tickets.
                    if let Some(t) = &entry.tracker {
                        g.skip_redmine
                            .insert(t.url.trim_end_matches('/').to_string());
                    }
                    g.open_project(*entry);
                }
                Mode::New => g.open_project(*entry),
                Mode::Replace {
                    kind: Kind::Gitlab, ..
                } => g.token_replaced(&entry.gitlab_url, typed),
                Mode::Replace {
                    kind: Kind::Redmine,
                    ..
                } => g.tracker_key_replaced(&entry),
                Mode::Edit { .. } => g.project_edited(*entry),
            }
        }
    }
}

// ── Log time ─────────────────────────────────────────────────────────────────

pub(super) fn log_time(g: &mut GuiApp, ui: &mut Ui) {
    let theme = g.theme;
    let activities = g.app.activities.clone();
    let error = g.app.activities_error.clone();
    body(ui, |ui| {
        let form = &mut g.app.log_time_form;
        egui::Grid::new("log_time")
            .num_columns(2)
            .spacing([14.0, 12.0])
            .show(ui, |ui| {
                ui.label(
                    RichText::new(tl("Duration")).font(bevel_theme::fonts::medium(theme.text_size)),
                );
                crate::gui::widgets::field(
                    ui,
                    &theme,
                    &mut form.duration_input,
                    "log_time_duration",
                    crate::gui::widgets::FieldLook {
                        hint: "1h30, 45m, 1.5",
                        icon: None,
                        width: 200.0,
                        active: false,
                    },
                );
                ui.end_row();

                ui.label(
                    RichText::new(tl("Activity")).font(bevel_theme::fonts::medium(theme.text_size)),
                );
                if activities.is_empty() {
                    match &error {
                        Some(e) => ui.label(RichText::new(e).color(theme.tones.red.fg)),
                        None => ui.label(muted(&theme, tl("Loading…"))),
                    };
                } else {
                    let selected = activities
                        .get(form.selected_activity_idx)
                        .map(|a| a.name.as_str())
                        .unwrap_or("—");
                    egui::ComboBox::from_id_salt("activity")
                        .selected_text(selected)
                        .show_ui(ui, |ui| {
                            for (i, activity) in activities.iter().enumerate() {
                                ui.selectable_value(
                                    &mut form.selected_activity_idx,
                                    i,
                                    &activity.name,
                                );
                            }
                        });
                }
                ui.end_row();

                ui.label(
                    RichText::new(tl("Comment")).font(bevel_theme::fonts::medium(theme.text_size)),
                );
                ui.add(egui::TextEdit::multiline(&mut form.comment_input).desired_rows(3));
                ui.end_row();
            });
        if let Some(error) = &form.error {
            ui.add_space(6.0);
            ui.label(RichText::new(error).color(theme.tones.red.fg));
        }
    });
    let submitting = g.app.log_time_form.submitting;
    footer(ui, &theme, |ui| {
        ui.label(muted(&theme, tl("Esc to cancel")));
        buttons(ui, |ui| {
            let label = tl(if submitting { "Sending…" } else { "Log time" });
            if ui
                .add_enabled_ui(!submitting, |ui| primary_button(ui, &theme, label))
                .inner
                .clicked()
            {
                g.pending.push(Action::SubmitLogTime);
            }
            if button(ui, &theme, None, tl("Cancel"), false).clicked() {
                close(g);
            }
        });
    });
}
