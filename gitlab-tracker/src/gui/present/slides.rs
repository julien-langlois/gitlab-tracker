//! The slides on screen, the window's whole content, and their keys.

use std::rc::Rc;

use bevel_theme::Theme;
use bevel_widgets::kit::paint::Crisp as _;
use egui::{Align, Event, Key, Layout, Margin, RichText, Ui, Vec2};

use super::{build, Deck, Show, Slide};
use crate::gui::board;
use crate::gui::milestones::{arrived, flow_of, milestones};
use crate::gui::widgets::{avatar, badge, button, muted, pill_toggle, semibold, split_person};
use crate::gui::GuiApp;
use crate::i18n::{tf, tl, tn};

/// Most width the slide's text takes, centred in the window.
const MOST_WIDTH: f32 = 980.0;

/// Starts presenting `milestone` (its title; "" for the MRs without one).
pub fn open(g: &mut GuiApp, ctx: &egui::Context, milestone: &str) {
    let (_, ordered) = flow_of(&g.app);
    g.present.show = Some(Show {
        milestone: milestone.to_string(),
        slide: 0,
        branch: super::furthest(&g.app, milestone, &ordered),
    });
    // Development aid (debug builds): a screenshot keeps the window's size.
    #[cfg(debug_assertions)]
    if std::env::var_os("GITLAB_TRACKER_GUI_SCREENSHOT").is_some() {
        return;
    }
    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
}

/// Development aid (debug builds): `GITLAB_TRACKER_GUI_PAGE=present` presents
/// the milestone with the most tickets delivered (or
/// `GITLAB_TRACKER_GUI_MILESTONE`), at the slide
/// `GITLAB_TRACKER_GUI_SLIDE` gives.
#[cfg(debug_assertions)]
pub fn for_development(g: &mut GuiApp, ctx: &egui::Context) {
    use crate::gui::milestones::Stand;
    g.open_page(crate::gui::Page::Milestones);
    let best = milestones(&g.app)
        .into_iter()
        .filter(|m| !m.title.is_empty())
        .max_by_key(|m| {
            m.items
                .iter()
                .filter(|i| i.stand == Stand::Delivered && i.ticket.is_some())
                .count()
        });
    // `GITLAB_TRACKER_GUI_MILESTONE` picks another one.
    let title = std::env::var("GITLAB_TRACKER_GUI_MILESTONE")
        .ok()
        .or(best.map(|m| m.title));
    let Some(title) = title else { return };
    open(g, ctx, &title);
    let slide = std::env::var("GITLAB_TRACKER_GUI_SLIDE").ok();
    if let (Some(show), Some(n)) = (&mut g.present.show, slide.and_then(|n| n.parse().ok())) {
        show.slide = n;
    }
}

/// Leaves the presentation, back to the Milestones page.
pub fn close(g: &mut GuiApp, ctx: &egui::Context) {
    g.present.show = None;
    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
    save(g);
}

/// Keeps the notes now, as the window does when it closes.
fn save(g: &GuiApp) {
    if !g.demo {
        crate::gui::prefs::save(&crate::gui::prefs::current(g));
    }
}

/// The deck of the milestone presented, memoized.
fn deck(g: &GuiApp, show: &Show) -> Rc<Deck> {
    let milestone = show.milestone.as_str();
    let key = (show.milestone.clone(), show.branch.clone());
    g.memo.present.get(&g.app.project_id, key, || {
        let last = show.branch.clone();
        let due = milestones(&g.app)
            .into_iter()
            .find(|m| m.title == milestone)
            .and_then(|m| m.due);
        let app = &g.app;
        build(
            app,
            milestone,
            due,
            &last,
            &|mr| {
                last.is_empty()
                    || app
                        .branch_presence(mr, &last)
                        .is_some_and(|p| !p.is_missing())
            },
            &|mr| arrived(app, mr, &last).or_else(|| board::time_of(mr.merged_at.as_deref())),
        )
    })
}

/// The presentation's keys: `←` / `→` (or Page Up / Down, Space) move, Home
/// and End go to the first and last slide, `N` shows or hides the notes, `O`
/// opens the ticket, `Esc` leaves. Nothing while the notes have the keyboard.
pub fn keys(g: &mut GuiApp, ctx: &egui::Context) {
    let Some(show) = g.present.show.clone() else {
        return;
    };
    if ctx.memory(|m| m.focused().is_some()) {
        return;
    }
    let count = deck(g, &show).len();
    let mut slide = show.slide;
    let mut leave = false;
    let mut open_url = None;
    for event in ctx.input(|i| i.events.clone()) {
        match event {
            Event::Key {
                key, pressed: true, ..
            } => match key {
                Key::ArrowRight | Key::PageDown | Key::Space => slide = (slide + 1).min(count - 1),
                Key::ArrowLeft | Key::PageUp | Key::Backspace => slide = slide.saturating_sub(1),
                Key::Home => slide = 0,
                Key::End => slide = count - 1,
                Key::Escape => leave = true,
                _ => {}
            },
            Event::Text(text) => {
                for c in text.chars() {
                    match c {
                        'n' | 'N' => g.present.notes_shown = !g.present.notes_shown,
                        'o' | 'O' => {
                            open_url = slide
                                .checked_sub(1)
                                .and_then(|i| deck(g, &show).slides.get(i).cloned())
                                .map(|s| s.url)
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    if let Some(url) = open_url.filter(|u| !u.is_empty()) {
        ctx.open_url(egui::OpenUrl::new_tab(url));
    }
    if leave {
        close(g, ctx);
    } else if let Some(show) = &mut g.present.show {
        show.slide = slide;
    }
}

/// The slide shown, over the whole window.
pub fn screen(g: &mut GuiApp, ui: &mut Ui) {
    let Some(show) = g.present.show.clone() else {
        return;
    };
    let theme = g.theme;
    let deck = deck(g, &show);
    let slide = show.slide.min(deck.len() - 1);
    let ctx = ui.ctx().clone();
    let overview = g.details.project(&g.app, &ctx).cloned();
    let env = crate::gui::delivery_note::environment_of(overview.as_ref(), &deck.last)
        .unwrap_or_else(|| deck.last.clone());
    let project = crate::gui::shell::project_name(g);
    let milestone = if deck.milestone.is_empty() {
        tl("No milestone").to_string()
    } else {
        deck.milestone.clone()
    };
    let current = slide.checked_sub(1).and_then(|i| deck.slides.get(i));
    // The flow's branches, by their environment's name when they have one.
    let (_, ordered) = flow_of(&g.app);
    let branches: Vec<(String, String)> = ordered
        .iter()
        .map(|b| {
            let name = crate::gui::delivery_note::environment_of(overview.as_ref(), b)
                .unwrap_or_else(|| b.clone());
            (b.clone(), name)
        })
        .collect();
    let mut picked: Option<String> = None;

    let mut go: Option<usize> = None;
    let mut leave = false;
    egui::Frame::new()
        .fill(theme.palette.content)
        .inner_margin(Margin::symmetric(36, 22))
        .show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            // Top: where we are, the slide's number, and the way out.
            ui.horizontal(|ui| {
                let crumb = match current.and_then(|s| s.kind.as_deref()) {
                    Some(kind) if !kind.is_empty() => format!("{milestone} · {kind}"),
                    Some(_) => format!("{milestone} · {}", tl("Other tickets")),
                    None if current.is_some() => {
                        format!("{milestone} · {}", tl("Without a ticket"))
                    }
                    None => tf("{project} · Sprint demo", &[("project", &project)]),
                };
                ui.label(muted(&theme, crumb).size(theme.text_size));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, &theme, None, tl("Leave"), false).clicked() {
                        leave = true;
                    }
                    if ui
                        .add_enabled_ui(slide + 1 < deck.len(), |ui| {
                            button(ui, &theme, None, tl("Next"), false)
                        })
                        .inner
                        .clicked()
                    {
                        go = Some(slide + 1);
                    }
                    if ui
                        .add_enabled_ui(slide > 0, |ui| {
                            button(ui, &theme, None, tl("Previous"), false)
                        })
                        .inner
                        .clicked()
                    {
                        go = Some(slide - 1);
                    }
                    ui.add_space(8.0);
                    ui.label(
                        muted(&theme, format!("{} / {}", slide + 1, deck.len()))
                            .size(theme.text_size),
                    );
                });
            });
            let footer = 40.0;
            let body = (ui.available_height() - footer).max(200.0);
            let width = ui.available_width().min(MOST_WIDTH);
            let side = ((ui.available_width() - width) / 2.0).max(0.0);
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), body),
                Layout::top_down(Align::Min),
                |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.horizontal_top(|ui| {
                                ui.add_space(side);
                                ui.vertical(|ui| {
                                    ui.set_width(width);
                                    ui.add_space(28.0);
                                    match current {
                                        None => {
                                            picked = opening(
                                                ui, &theme, &deck, &milestone, &env, &branches,
                                            )
                                        }
                                        Some(s) => {
                                            let next = deck.slides.get(slide);
                                            ticket(g, ui, &theme, s, next, &env)
                                        }
                                    }
                                });
                            });
                        });
                },
            );
            hints(ui, &theme);
        });
    if let Some(slide) = go {
        if let Some(show) = &mut g.present.show {
            show.slide = slide;
        }
    }
    if let (Some(branch), Some(show)) = (picked, &mut g.present.show) {
        show.branch = branch;
        show.slide = 0;
    }
    if leave {
        close(g, &ctx);
    }
}

/// The opening slide: the milestone, its figures, what is on the agenda.
/// A branch picked among `branches` (branch, name) when there are several.
fn opening(
    ui: &mut Ui,
    theme: &Theme,
    deck: &Deck,
    milestone: &str,
    env: &str,
    branches: &[(String, String)],
) -> Option<String> {
    let mut picked = None;
    ui.label(muted(theme, tl("Milestone").to_uppercase()).size(theme.text_size - 1.0));
    ui.add_space(4.0);
    ui.label(semibold(milestone, 46.0).color(theme.palette.text));
    if let Some(due) = deck.due {
        ui.label(
            muted(
                theme,
                tf("due {day}", &[("day", &crate::utils::day_text(due))]),
            )
            .size(theme.text_size + 2.0),
        );
    }
    if branches.len() > 1 {
        ui.add_space(14.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            ui.label(muted(theme, tl("Delivered to")).size(theme.text_size));
            for (branch, name) in branches {
                let on = *branch == deck.last;
                let chip = pill_toggle(ui, theme, name, theme.tones.green, on);
                if chip.clicked() && !on {
                    picked = Some(branch.clone());
                }
            }
        });
    }
    ui.add_space(30.0);
    let median = deck
        .median_days
        .map_or_else(|| board::dash().to_string(), board::duration_text);
    let figures = [
        (
            deck.tickets.to_string(),
            tn(
                deck.tickets as u64,
                "ticket delivered to {env}",
                "tickets delivered to {env}",
            )
            .replace("{env}", env),
            theme.tones.green.fg,
        ),
        (
            deck.merged.to_string(),
            tn(deck.merged as u64, "MR merged", "MRs merged"),
            theme.palette.text,
        ),
        (
            deck.under_way.to_string(),
            tn(
                deck.under_way as u64,
                "MR still under way",
                "MRs still under way",
            ),
            if deck.under_way > 0 {
                theme.tones.amber.fg
            } else {
                theme.palette.text
            },
        ),
        (
            median,
            tf("median from ready to {env}", &[("env", env)]),
            theme.palette.text,
        ),
    ];
    board::columns(ui, figures.len(), |ui, i| {
        let (value, label, color) = &figures[i];
        ui.label(semibold(value, 40.0).color(*color));
        ui.add(egui::Label::new(muted(theme, label).size(theme.text_size + 1.0)).wrap());
    });
    ui.add_space(40.0);
    if deck.by_type.is_empty() {
        ui.label(
            muted(
                theme,
                tf(
                    "Nothing of {milestone} has reached {env} yet.",
                    &[("milestone", milestone), ("env", env)],
                ),
            )
            .size(theme.text_size + 2.0),
        );
        return picked;
    }
    ui.label(semibold(tl("On the agenda"), theme.text_size + 3.0).color(theme.palette.text));
    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
        for (kind, n) in &deck.by_type {
            let name = if kind.is_empty() {
                tl("Without a ticket").to_string()
            } else {
                kind.clone()
            };
            egui::Frame::new()
                .fill(theme.palette.raised)
                .stroke(crate::gui::widgets::hairline(
                    ui.ctx(),
                    theme.palette.border_soft,
                ))
                .corner_radius(theme.radii.medium)
                .inner_margin(Margin::symmetric(14, 8))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(format!("{name} · {n}"))
                            .size(theme.text_size + 2.0)
                            .color(theme.palette.text),
                    );
                });
        }
    });
    picked
}

/// A delivered ticket's slide.
fn ticket(g: &mut GuiApp, ui: &mut Ui, theme: &Theme, s: &Slide, next: Option<&Slide>, env: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        if let Some(t) = &s.ticket {
            ui.label(
                crate::gui::widgets::mono(format!("#{}", t.id), theme.text_size + 2.0)
                    .color(theme.palette.accent),
            );
            badge(ui, theme, &t.status, theme.tones.blue);
            if let Some(kind) = t.tracker_type.as_deref().filter(|k| !k.is_empty()) {
                badge(ui, theme, kind, theme.tones.gray);
            }
        } else {
            badge(ui, theme, tl("Without a ticket"), theme.tones.gray);
        }
    });
    ui.add_space(10.0);
    ui.add(egui::Label::new(semibold(&s.title, 34.0).color(theme.palette.text)).wrap());
    if let Some((text, from)) = &s.summary {
        ui.add_space(12.0);
        ui.add(
            egui::Label::new(
                RichText::new(text)
                    .size(theme.text_size + 5.0)
                    .color(theme.palette.text_secondary),
            )
            .wrap(),
        );
        ui.add_space(2.0);
        ui.label(
            muted(
                theme,
                tf(
                    "First paragraph of {mr}'s description",
                    &[("mr", &format!("!{from}"))],
                ),
            )
            .size(theme.text_size - 1.0),
        );
    }
    ui.add_space(24.0);
    ui.label(
        semibold(
            tf("Its way to {env}", &[("env", env)]),
            theme.text_size + 2.0,
        )
        .color(theme.palette.text),
    );
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
        let steps = [
            (tl("In review"), s.review_days, theme.tones.blue),
            (
                tl("Merged, then on its way"),
                s.landing_days,
                theme.tones.purple,
            ),
        ];
        for (i, (name, days, tone)) in steps.iter().enumerate() {
            if i > 0 {
                ui.label(muted(theme, "→").size(theme.text_size + 2.0));
            }
            let value = days.map_or_else(|| board::dash().to_string(), board::duration_text);
            egui::Frame::new()
                .fill(tone.bg)
                .corner_radius(theme.radii.medium)
                .inner_margin(Margin::symmetric(12, 6))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(format!("{name} · {value}"))
                            .size(theme.text_size + 1.0)
                            .color(tone.fg),
                    );
                });
        }
        ui.label(muted(theme, "→").size(theme.text_size + 2.0));
        badge(ui, theme, env, theme.tones.green);
    });
    ui.add_space(24.0);
    let notes_shown = g.present.notes_shown;
    let width = ui.available_width();
    let mrs_width = if notes_shown { width * 0.55 } else { width };
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 24.0;
        ui.vertical(|ui| {
            ui.set_width(mrs_width - if notes_shown { 24.0 } else { 0.0 });
            ui.label(
                semibold(
                    tn(s.mrs.len() as u64, "{n} MR", "{n} MRs"),
                    theme.text_size + 2.0,
                )
                .color(theme.palette.text),
            );
            ui.add_space(6.0);
            for mr in &s.mrs {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let (name, _) = split_person(&mr.author);
                    avatar(ui, theme, name, 22.0);
                    let link = ui
                        .add(
                            egui::Label::new(
                                crate::gui::widgets::mono(format!("!{}", mr.id), theme.text_size)
                                    .color(theme.palette.accent),
                            )
                            .sense(egui::Sense::click()),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    link.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::Link, true, format!("!{}", mr.id))
                    });
                    if link.clicked() {
                        board::open_url(ui, &mr.url);
                    }
                    ui.add(
                        egui::Label::new(RichText::new(&mr.title).color(theme.palette.text))
                            .truncate(),
                    );
                });
                let mut who = name_of(&mr.author).to_string();
                if !mr.reviewers.is_empty() {
                    let names: Vec<&str> = mr.reviewers.iter().map(|r| name_of(r)).collect();
                    who = tf(
                        "{author} · reviewed by {names}",
                        &[("author", &who), ("names", &names.join(", "))],
                    );
                }
                ui.horizontal(|ui| {
                    ui.add_space(30.0);
                    ui.label(muted(theme, who));
                });
                ui.add_space(6.0);
            }
        });
        if notes_shown {
            ui.vertical(|ui| {
                ui.set_width(width - mrs_width);
                notes(g, ui, theme, &s.key);
            });
        }
    });
    if let Some(next) = next {
        ui.add_space(24.0);
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), egui::Sense::hover());
        ui.painter()
            .hairline_h(rect.x_range(), rect.center().y, theme.palette.border_soft);
        ui.add_space(10.0);
        let name = next.ticket.as_ref().map_or_else(
            || next.title.clone(),
            |t| format!("#{} {}", t.id, t.subject),
        );
        ui.label(muted(theme, tf("Next: {name}", &[("name", &name)])).size(theme.text_size));
    }
}

/// The presenter's notes for `key`, typed in place.
fn notes(g: &mut GuiApp, ui: &mut Ui, theme: &Theme, key: &str) {
    ui.horizontal(|ui| {
        ui.label(semibold(tl("Notes"), theme.text_size + 2.0).color(theme.palette.text));
        ui.add(bevel_widgets::kit::Keycap::new("N"));
    });
    ui.add_space(6.0);
    let entry = g
        .present
        .notes
        .entry((g.app.project_id.clone(), key.to_string()))
        .or_default();
    let response = bevel_widgets::kit::TextArea::new(entry)
        .hint(tl("What to show, what to say"))
        .rows(5)
        .width(ui.available_width())
        .id_salt(("present_notes", key))
        .show(ui);
    if response.lost_focus() {
        save(g);
    }
    ui.add_space(4.0);
    ui.label(muted(theme, tl("Local notes, never sent to GitLab.")).size(theme.text_size - 1.5));
}

fn name_of(display: &str) -> &str {
    split_person(display).0
}

/// The keys, at the bottom.
fn hints(ui: &mut Ui, theme: &Theme) {
    ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for (keys, what) in [
                ("← →", tl("slides")),
                ("N", tl("notes")),
                ("O", tl("open the ticket")),
                ("Esc", tl("leave")),
            ] {
                for key in keys.split(' ') {
                    ui.add(bevel_widgets::kit::Keycap::new(key));
                }
                ui.label(muted(theme, what));
                ui.add_space(14.0);
            }
        });
    });
}
