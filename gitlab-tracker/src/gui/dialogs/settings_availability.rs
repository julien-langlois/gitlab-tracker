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

/// The team calendar: what its last read found, and its link (kept in the
/// keyring, never shown back) to set, replace or remove.
pub(super) fn calendar_block(g: &mut GuiApp, ui: &mut Ui) {
    let theme = g.theme;
    let saving = availability::link_saving(g);
    let unmatched = availability::unmatched(g);
    ui.add_space(18.0);
    ui.horizontal(|ui| {
        ui.label(semibold(tl("Team calendar"), theme.text_size - 0.5));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                muted(&theme, tl("optional · link kept in the keyring"))
                    .size(theme.text_size - 1.5),
            );
        });
    });
    ui.add_space(6.0);
    let read = availability::calendar_read(g).map(|(at, read)| (at, read.clone()));
    let linked = matches!(
        read,
        Some((
            _,
            availability::CalendarRead::Read { .. } | availability::CalendarRead::Failed(_)
        ))
    );
    let no_keyring = matches!(read, Some((_, availability::CalendarRead::NoKeyring(_))));
    // Said of the link being typed, else of the one the calendar was read with.
    let in_clear = match (g.availability.link.trim(), &read) {
        ("", Some((_, availability::CalendarRead::Read { in_clear, .. }))) => *in_clear,
        (link, _) => crate::team_calendar::in_clear(link),
    };
    let mut save = None;
    let mut retry = false;
    card(ui, &theme, |ui| {
        egui::Frame::new()
            .inner_margin(Margin::symmetric(14, 12))
            .show(ui, |ui| {
                ui.label(
                    muted(
                        &theme,
                        tl("An ICS link (Google Calendar, Outlook, Nextcloud…). Its all-day events that name someone of the project — full name, login or e-mail — count as away; only the days are kept, never the title. Read every hour, from the calendar's server."),
                    )
                    .size(theme.text_size - 1.5),
                );
                ui.add_space(8.0);
                let (text, color) = match &read {
                    None => (tl("Reading the team calendar…").to_string(), theme.palette.text_muted),
                    Some((_, availability::CalendarRead::NoLink)) => {
                        (tl("No calendar linked.").to_string(), theme.palette.text_muted)
                    }
                    Some((
                        _,
                        availability::CalendarRead::Failed(error)
                        | availability::CalendarRead::NoKeyring(error),
                    )) => (
                        tf("Not read: {error}", &[("error", error)]),
                        theme.tones.amber.fg,
                    ),
                    Some((at, availability::CalendarRead::Read { .. })) => {
                        let found = availability::absences(g, ui.ctx())
                            .unwrap_or_default()
                            .iter()
                            .filter(|a| a.source == Source::Calendar)
                            .count();
                        let minutes = (at.elapsed().as_secs() / 60).to_string();
                        (
                            format!(
                                "{} · {}",
                                tf("Read {n} min ago", &[("n", &minutes)]),
                                tn(found as u64, "{n} absence found", "{n} absences found"),
                            ),
                            theme.tones.green.fg,
                        )
                    }
                };
                ui.label(RichText::new(text).color(color).size(theme.text_size - 1.5));
                if !unmatched.is_empty() {
                    let days: Vec<String> = unmatched
                        .iter()
                        .take(5)
                        .map(|d| availability::days_text(*d, *d))
                        .collect();
                    ui.label(
                        muted(
                            &theme,
                            format!(
                                "{} {}",
                                tn(
                                    unmatched.len() as u64,
                                    "{n} all-day event names nobody of the project:",
                                    "{n} all-day events name nobody of the project:",
                                ),
                                days.join(", "),
                            ),
                        )
                        .size(theme.text_size - 1.5),
                    );
                }
                ui.add_space(10.0);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    let label = if linked {
                        tl("Replace the link")
                    } else {
                        tl("Calendar link (ICS)")
                    };
                    bevel_widgets::kit::FormField::new(label).show(ui, |ui| {
                        bevel_widgets::kit::Field::new(&mut g.availability.link)
                            .hint("https://…/calendar.ics")
                            .password(true)
                            .width(340.0)
                            .id_salt("team_calendar_link")
                            .show(ui)
                    });
                    ui.vertical(|ui| {
                        ui.add_space(theme.text_size + 14.0);
                        ui.horizontal(|ui| {
                            if saving {
                                spinner(ui, 14.0, theme.palette.text_muted);
                                return;
                            }
                            let ok = crate::team_calendar::is_link(&g.availability.link);
                            ui.add_enabled_ui(ok, |ui| {
                                if button(ui, &theme, None, tl("Save the link"), false).clicked() {
                                    save = Some(Some(g.availability.link.trim().to_string()));
                                }
                            });
                            if no_keyring {
                                retry = super::super::widgets::ghost_button(ui, tl("Retry"))
                                    .clicked();
                            }
                            if linked
                                && super::super::widgets::ghost_button(ui, tl("Remove the link"))
                                    .tip(tl("Forget the calendar: its absences go away"))
                                    .clicked()
                            {
                                save = Some(None);
                            }
                        });
                    });
                });
                if in_clear {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(tl("This link uses http://: it crosses the network unencrypted, and whoever has it reads the calendar. Prefer https://."))
                            .color(theme.tones.amber.fg)
                            .size(theme.text_size - 1.5),
                    );
                }
            });
    });
    if retry {
        availability::read_again(g);
    }
    if let Some(link) = save {
        availability::set_link(g, ui.ctx(), link);
    }
}
