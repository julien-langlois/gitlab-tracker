//! Settings › This project › Availability › Public holidays: where the team
//! works from (a project setting, saved with the others), its next holidays,
//! and the people working from elsewhere (offshore, nearshore), saved as they
//! are added or removed, for this project only.

use super::*;
use crate::gui::availability;
use crate::holidays::{self, Place, TeamPlace};
use crate::settings_core::PUBLIC_HOLIDAYS_SETTING;

/// The width of a country's or a region's list.
const PLACE_WIDTH: f32 = 220.0;
/// The width of the people's list.
const WHO_WIDTH: f32 = 200.0;
/// The gap between the fields of the form.
const FORM_GAP: f32 = 12.0;

/// The widths of the form's people and place lists, beside a button of
/// `button` points: narrower than their usual width where the line is short.
/// The region always has its room, so picking a country moves nothing.
fn form_widths(available: f32, button: f32) -> (f32, f32) {
    let room = available - button - FORM_GAP * 3.0;
    let scale = (room / (WHO_WIDTH + PLACE_WIDTH * 2.0)).clamp(0.4, 1.0);
    ((WHO_WIDTH * scale).floor(), (PLACE_WIDTH * scale).floor())
}

/// The index of the team's place in the settings editor.
pub(super) fn setting_index(g: &GuiApp) -> Option<usize> {
    g.app
        .settings_editor
        .items
        .iter()
        .position(|item| item.def.id == PUBLIC_HOLIDAYS_SETTING)
}

/// The control's width, beside the setting's help.
pub(super) fn control_width() -> f32 {
    PLACE_WIDTH
}

/// The team's place: the country (the system's region, none, or one), then
/// its region when it has some. Saved with the other settings.
pub(super) fn team_control(g: &mut GuiApp, ui: &mut Ui, i: usize) {
    let ProjectSettingValue::Text(text) = &mut g.app.settings_editor.items[i].value else {
        return;
    };
    let current = TeamPlace::parse(text);
    let system = match holidays::system_place() {
        Some(place) => tf("The system's region ({place})", &[("place", &place.name())]),
        None => tl("The system's region (none: weekends only)").to_string(),
    };
    let countries = holidays::countries_by_name();
    let mut labels: Vec<&str> = vec![system.as_str(), tl("None: weekends only")];
    labels.extend(countries.iter().map(|(_, name)| name.as_str()));
    let mut selected = match &current {
        TeamPlace::System => 0,
        TeamPlace::Off => 1,
        TeamPlace::Place(place) => countries
            .iter()
            .position(|(code, _)| *code == place.country)
            .map_or(0, |n| n + 2),
    };
    let mut changed = None;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        let picked = searchable(&mut selected, &labels)
            .name(tl("Country"))
            .width(PLACE_WIDTH)
            .id_salt("holidays_team_country")
            .show(ui);
        if picked.changed() {
            changed = Some(match selected {
                0 => String::new(),
                1 => "none".to_string(),
                n => countries
                    .get(n - 2)
                    .map_or_else(String::new, |(code, _)| (*code).to_string()),
            });
        }
        if let TeamPlace::Place(place) = &current {
            if let Some(region) = region_select(ui, place, "holidays_team_region", PLACE_WIDTH) {
                changed = Some(region.key());
            }
        }
    });
    if let Some(value) = changed {
        *text = value;
    }
}

/// A country's regions to pick from, when it has some: the place with the
/// region picked, once picked.
fn region_select(ui: &mut Ui, place: &Place, salt: &str, width: f32) -> Option<Place> {
    let regions: Vec<(&str, String)> = holidays::regions(&place.country)
        .map(|(code, _)| {
            (
                code,
                holidays::region_name(&place.country, code).unwrap_or_default(),
            )
        })
        .collect();
    if regions.is_empty() {
        return None;
    }
    let mut labels: Vec<&str> = vec![tl("The whole country")];
    labels.extend(regions.iter().map(|(_, name)| name.as_str()));
    let mut selected = place
        .region
        .as_deref()
        .and_then(|r| regions.iter().position(|(code, _)| *code == r))
        .map_or(0, |n| n + 1);
    // A long list (Swiss cantons, German Länder) is searched; a short one picked.
    let picked = if labels.len() > LONG_LIST {
        searchable(&mut selected, &labels)
            .name(tl("Region"))
            .width(width)
            .id_salt(salt)
            .show(ui)
    } else {
        bevel_widgets::kit::Select::new(&mut selected, &labels)
            .name(tl("Region"))
            .width(width)
            .id_salt(salt)
            .show(ui)
    };
    picked.changed().then(|| Place {
        country: place.country.clone(),
        region: selected
            .checked_sub(1)
            .and_then(|n| regions.get(n))
            .map(|(code, _)| (*code).to_string()),
    })
}

/// The section's block: the team's place, its next holidays, the people
/// working from elsewhere and the form adding one.
pub(super) fn block(g: &mut GuiApp, ui: &mut Ui) {
    let theme = g.theme;
    ui.add_space(18.0);
    ui.horizontal(|ui| {
        ui.label(semibold(tl("Public holidays"), theme.text_size - 0.5));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                muted(&theme, tl("computed on this machine, nothing is sent"))
                    .size(theme.text_size - 1.5),
            );
        });
    });
    ui.add_space(6.0);
    if let Some(i) = setting_index(g) {
        card(ui, &theme, |ui| setting_rows(g, ui, &[Row::Item(i)]));
        next_holidays(g, ui, i);
    }
    elsewhere(g, ui);
}

/// The team's next public holidays, from the place being chosen.
fn next_holidays(g: &GuiApp, ui: &mut Ui, i: usize) {
    let theme = g.theme;
    let ProjectSettingValue::Text(text) = &g.app.settings_editor.items[i].value else {
        return;
    };
    let Some(place) = TeamPlace::parse(text).resolve() else {
        ui.add_space(6.0);
        ui.label(
            muted(
                &theme,
                tl("No public holiday: only the weekends are left out."),
            )
            .size(theme.text_size - 1.5),
        );
        return;
    };
    let today = chrono::Local::now().date_naive();
    let locale = holidays::locale_for(crate::gui::i18n::current_code());
    let next: Vec<String> =
        holidays::holidays_of(&place, today, today + chrono::Duration::days(366), locale)
            .into_iter()
            .take(4)
            .map(|h| {
                let name = availability::drawable_name(ui.ctx(), &h.name);
                format!("{} {name}", crate::utils::day_text(h.day))
            })
            .collect();
    ui.add_space(6.0);
    ui.label(
        RichText::new(tf(
            "Next in {place}: {days}",
            &[("place", &place.name()), ("days", &next.join(" · "))],
        ))
        .color(theme.palette.text_secondary)
        .size(theme.text_size - 1.5),
    );
}

/// The project's people, by name: (login, name).
fn people(g: &GuiApp) -> Vec<(String, String)> {
    let now = chrono::Utc::now();
    let analysis = g.memo.team.get(&g.app.project_id, (90, false), || {
        super::super::team::analyze(&g.app, now, 90, false)
    });
    let mut names: Vec<(String, String)> = analysis
        .people
        .iter()
        .filter(|p| !gitlab_tracker_gitlab::is_bot(&p.login))
        .map(|p| {
            let name = if p.name.is_empty() { &p.login } else { &p.name };
            (p.login.clone(), name.clone())
        })
        .collect();
    names.sort_by_key(|(_, n)| n.to_lowercase());
    names
}

/// The people working from elsewhere, a line each with its remove button,
/// then the form adding one.
fn elsewhere(g: &mut GuiApp, ui: &mut Ui) {
    let theme = g.theme;
    ui.add_space(14.0);
    ui.label(semibold(
        tl("Working from elsewhere"),
        theme.text_size - 0.5,
    ));
    ui.add_space(2.0);
    ui.label(
        muted(
            &theme,
            tl("Offshore, nearshore: their country's public holidays are theirs, not the team's. Kept on this machine, saved as you add them."),
        )
        .size(theme.text_size - 1.5),
    );
    ui.add_space(6.0);
    let Some(places) = availability::holiday_places(g, ui.ctx()) else {
        ui.horizontal(|ui| {
            spinner(ui, 14.0, theme.palette.text_muted);
            ui.label(muted(&theme, tl("Reading the places…")));
        });
        return;
    };
    let names = people(g);
    let name_of = |login: &str| {
        names
            .iter()
            .find(|(l, _)| l == login)
            .map_or_else(|| login.to_string(), |(_, n)| n.clone())
    };
    let mut removed = None;
    if !places.is_empty() {
        card(ui, &theme, |ui| {
            for (n, (login, place)) in places.iter().enumerate() {
                if n > 0 {
                    rule(ui, &theme);
                }
                egui::Frame::new()
                    .inner_margin(Margin::symmetric(14, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let name = name_of(login);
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
                                RichText::new(place.name()).color(theme.palette.text_secondary),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let remove = super::super::widgets::ghost_button(ui, tl("Remove"))
                                    .tip(tf(
                                        "{name} works from where the team does again",
                                        &[("name", &name)],
                                    ));
                                if remove.clicked() {
                                    removed = Some(login.clone());
                                }
                            });
                        });
                    });
            }
        });
        ui.add_space(8.0);
    }
    if let Some(login) = removed {
        availability::set_place(g, &login, None);
    }
    if names.is_empty() {
        ui.label(muted(
            &theme,
            tl("The people appear once the project's MRs are read."),
        ));
        return;
    }
    let countries = holidays::countries_by_name();
    let country_labels: Vec<&str> = countries.iter().map(|(_, n)| n.as_str()).collect();
    let labels: Vec<&str> = names.iter().map(|(_, n)| n.as_str()).collect();
    let form = &mut g.availability.place_form;
    form.who = form.who.min(names.len() - 1);
    let mut country = form
        .country
        .as_deref()
        .and_then(|c| countries.iter().position(|(code, _)| *code == c))
        .unwrap_or(usize::MAX);
    let mut add = false;
    let button_width = super::super::widgets::button_width_for(ui, &theme, true, tl("Add"), false);
    let (who_width, place_width) = form_widths(ui.available_width(), button_width);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = FORM_GAP;
        bevel_widgets::kit::FormField::new(tl("Who")).show(ui, |ui| {
            bevel_widgets::kit::Select::new(&mut form.who, &labels)
                .name(tl("Who"))
                .width(who_width)
                .id_salt("holidays_who")
                .show(ui)
        });
        bevel_widgets::kit::FormField::new(tl("Country")).show(ui, |ui| {
            let picked = searchable(&mut country, &country_labels)
                .name(tl("Country"))
                .placeholder(tl("Pick a country"))
                .width(place_width)
                .id_salt("holidays_country")
                .show(ui);
            if picked.changed() {
                form.country = countries.get(country).map(|(code, _)| (*code).to_string());
                form.region = None;
            }
            picked
        });
        if let Some(code) = form.country.clone() {
            let place = Place {
                country: code,
                region: form.region.clone(),
            };
            if holidays::regions(&place.country).next().is_some() {
                bevel_widgets::kit::FormField::new(tl("Region")).show(ui, |ui| {
                    if let Some(picked) = region_select(ui, &place, "holidays_region", place_width)
                    {
                        form.region = picked.region;
                    }
                    ui.response()
                });
            }
        }
        ui.vertical(|ui| {
            level_with_fields(ui);
            ui.add_enabled_ui(form.country.is_some(), |ui| {
                add = button(ui, &theme, Some(Icon::Plus), tl("Add"), false).clicked();
            });
        });
    });
    if add {
        let form = g.availability.place_form.clone();
        if let (Some((login, _)), Some(country)) = (names.get(form.who), form.country) {
            let place = Place {
                country,
                region: form.region,
            };
            let text = tf(
                "{name} works from {place}",
                &[("name", &name_of(login)), ("place", &place.name())],
            );
            availability::set_place(g, login, Some(place));
            g.availability.place_form.country = None;
            g.availability.place_form.region = None;
            g.app.flash(format!("✔ {text}"), false);
        }
    }
}

/// Past this many options, a list is searched as it is typed.
const LONG_LIST: usize = 12;

/// A drop-down list searched as it is typed, in the window's language.
fn searchable<'a>(
    selected: &'a mut usize,
    options: &'a [&'a str],
) -> bevel_widgets::kit::Combobox<'a> {
    bevel_widgets::kit::Combobox::new(selected, options)
        .search_hint(tl("Type to search"))
        .no_match(tl("No match for “{query}”"))
        .count(tl("{n} of {total}"))
        .locale(crate::gui::i18n::current_code())
}
