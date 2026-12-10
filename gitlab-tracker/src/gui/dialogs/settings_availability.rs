//! Settings › This project › Availability: the absences added by hand, a
//! line each with its remove button, and the form that adds one (who, from,
//! to). Saved as they are added or removed, for this project only.

use super::*;
use crate::gui::availability::{self, Away, Source};

/// The width of the people's list.
const WHO_WIDTH: f32 = 200.0;

/// The section's page.
pub(super) fn page(g: &mut GuiApp, ui: &mut Ui) {
    let theme = g.theme;
    let Some(list) = availability::absences(g, ui.ctx()) else {
        ui.horizontal(|ui| {
            spinner(ui, 14.0, theme.palette.text_muted);
            ui.label(muted(&theme, tl("Reading the absences…")));
        });
        return;
    };
    let now = chrono::Utc::now();
    let people = g.memo.team.get(&g.app.project_id, (90, false), || {
        super::super::team::analyze(&g.app, now, 90, false)
    });
    let mut names: Vec<(String, String)> = people
        .people
        .iter()
        .filter(|p| !gitlab_tracker_gitlab::is_bot(&p.login))
        .map(|p| {
            let name = if p.name.is_empty() { &p.login } else { &p.name };
            (p.login.clone(), name.clone())
        })
        .collect();
    names.sort_by_key(|(_, n)| n.to_lowercase());
    let name_of = |login: &str| {
        names
            .iter()
            .find(|(l, _)| l == login)
            .map_or_else(|| login.to_string(), |(_, n)| n.clone())
    };

    ui.horizontal(|ui| {
        ui.label(semibold(tl("Absences added here"), theme.text_size));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                muted(&theme, tl("this project · kept on this machine"))
                    .size(theme.text_size - 1.5),
            );
        });
    });
    ui.add_space(8.0);
    let mut removed = None;
    let here: Vec<&Away> = list.iter().filter(|a| a.source == Source::Here).collect();
    card(ui, &theme, |ui| {
        if here.is_empty() {
            egui::Frame::new()
                .inner_margin(Margin::symmetric(14, 12))
                .show(ui, |ui| {
                    ui.label(muted(&theme, tl("No absence added yet.")));
                });
        }
        for (i, away) in here.iter().enumerate() {
            if i > 0 {
                rule(ui, &theme);
            }
            egui::Frame::new()
                .inner_margin(Margin::symmetric(14, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let name = name_of(&away.login);
                        ui.allocate_ui_with_layout(
                            Vec2::new(WHO_WIDTH, 22.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.set_width(WHO_WIDTH);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&name).color(theme.palette.text),
                                    )
                                    .truncate()
                                    .show_tooltip_when_elided(false),
                                );
                            },
                        );
                        ui.label(
                            RichText::new(availability::days_text(away.first, away.last))
                                .color(theme.palette.text_secondary),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let remove = super::super::widgets::ghost_button(ui, tl("Remove"));
                            let remove = remove.tip(tf(
                                "Remove the absence of {name}, {days}",
                                &[
                                    ("name", &name),
                                    ("days", &availability::days_text(away.first, away.last)),
                                ],
                            ));
                            if remove.clicked() {
                                removed = Some((*away).clone());
                            }
                        });
                    });
                });
        }
    });
    if let Some(away) = removed {
        availability::remove(g, &away);
    }

    ui.add_space(14.0);
    ui.label(semibold(tl("Add an absence"), theme.text_size - 0.5));
    ui.add_space(6.0);
    if names.is_empty() {
        ui.label(muted(
            &theme,
            tl("The people appear once the project's MRs are read."),
        ));
        return;
    }
    let today = chrono::Local::now().date_naive();
    let form = &mut g.availability.form;
    form.who = form.who.min(names.len() - 1);
    let labels: Vec<&str> = names.iter().map(|(_, n)| n.as_str()).collect();
    let mut add = false;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        bevel_widgets::kit::FormField::new(tl("Who")).show(ui, |ui| {
            bevel_widgets::kit::Select::new(&mut form.who, &labels)
                .name(tl("Who"))
                .width(WHO_WIDTH)
                .id_salt("absence_who")
                .show(ui)
        });
        let range = (form.from, form.to);
        bevel_widgets::kit::FormField::new(tl("From")).show(ui, |ui| {
            let picked = super::super::calendar::date_button(
                ui,
                &theme,
                "absence_from",
                form.from,
                tl("Pick a day"),
                range,
            );
            if let Some(day) = picked {
                form.from = Some(day.max(today));
                if form.to.is_none_or(|to| to < day) {
                    form.to = Some(day.max(today));
                }
            }
            ui.response()
        });
        bevel_widgets::kit::FormField::new(tl("To")).show(ui, |ui| {
            let picked = super::super::calendar::date_button(
                ui,
                &theme,
                "absence_to",
                form.to,
                tl("Pick a day"),
                range,
            );
            if let Some(day) = picked {
                form.to = Some(day.max(today));
                if form.from.is_none_or(|from| from > day) {
                    form.from = Some(day.max(today));
                }
            }
            ui.response()
        });
        ui.vertical(|ui| {
            // Level with the fields, under their labels.
            ui.add_space(theme.text_size + 14.0);
            let ready = form.from.is_some() && form.to.is_some();
            ui.add_enabled_ui(ready, |ui| {
                add = button(ui, &theme, Some(Icon::Plus), tl("Add"), false).clicked();
            });
        });
    });
    if add {
        let form = g.availability.form.clone();
        if let (Some((login, _)), Some(first), Some(last)) =
            (names.get(form.who), form.from, form.to)
        {
            availability::add(
                g,
                Away {
                    login: login.clone(),
                    first,
                    last,
                    source: Source::Here,
                },
            );
            g.availability.form.from = None;
            g.availability.form.to = None;
            g.app.flash(
                format!(
                    "✔ {}",
                    tf(
                        "Absence added: {name}, {days}",
                        &[
                            ("name", &name_of(login)),
                            ("days", &availability::days_text(first, last))
                        ]
                    )
                ),
                false,
            );
        }
    }
}

/// Under the GitLab status settings: when the statuses were read and how many
/// say away, or that the token may not read them.
pub(super) fn status_line(g: &GuiApp, ui: &mut Ui) {
    let theme = g.theme;
    if !g.app.config.gitlab_status_absences {
        return;
    }
    let (text, color) = match availability::statuses_read(g) {
        None => (tl("Reading the GitLab statuses…").to_string(), theme.palette.text_muted),
        Some((_, availability::StatusRead::Refused)) => (
            tl("The token may not read statuses (Status, in the token's User tab): this source is skipped, the rest works.")
                .to_string(),
            theme.tones.amber.fg,
        ),
        Some((at, availability::StatusRead::Read(read))) => {
            let today = chrono::Local::now().date_naive();
            let away = read
                .iter()
                .filter(|(login, status)| {
                    availability::away_of_status(login, status, &g.app.config.away_words, today)
                        .is_some()
                })
                .count();
            let minutes = (at.elapsed().as_secs() / 60).to_string();
            (
                format!(
                    "{} · {}",
                    tf("Read {n} min ago", &[("n", &minutes)]),
                    tn(away as u64, "{n} status says away", "{n} statuses say away"),
                ),
                theme.tones.green.fg,
            )
        }
    };
    ui.add_space(6.0);
    ui.label(RichText::new(text).color(color).size(theme.text_size - 1.5));
}
