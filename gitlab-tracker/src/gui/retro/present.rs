//! The Retro presented full screen, for the team's retrospective (`F5`):
//! four slides — the milestone and its figures, how it went day by day, what
//! is worth discussing, the team notes written during the meeting. The same
//! frame as the Milestones presentation; `←` / `→` move, `N` goes to the
//! notes, `Esc` leaves.

use super::*;
use egui::{Event, Key, Margin};

/// The slides: opening, how it went, worth discussing, team notes.
pub const SLIDES: usize = 4;
/// The team notes' slide.
const NOTES: usize = 3;
/// Most width the slide takes, centred in the window.
const MOST_WIDTH: f32 = 1120.0;

/// Starts presenting the milestone shown, from its first slide.
pub fn open(g: &mut GuiApp, ctx: &egui::Context) {
    g.retro.show = Some(0);
    // Development aid (debug builds): a screenshot keeps the window's size.
    #[cfg(debug_assertions)]
    if std::env::var_os("GITLAB_TRACKER_GUI_SCREENSHOT").is_some() {
        return;
    }
    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
}

/// Development aid (debug builds): `GITLAB_TRACKER_GUI_PAGE=retro_present`
/// presents the Retro at the slide `GITLAB_TRACKER_GUI_SLIDE` gives.
#[cfg(debug_assertions)]
pub fn for_development(g: &mut GuiApp, ctx: &egui::Context) {
    g.open_page(crate::gui::Page::Retro);
    open(g, ctx);
    let slide = std::env::var("GITLAB_TRACKER_GUI_SLIDE").ok();
    if let Some(n) = slide.and_then(|n| n.parse::<usize>().ok()) {
        g.retro.show = Some(n.min(SLIDES - 1));
    }
}

/// Leaves the presentation, back to the Retro page; the note being written is kept.
pub fn close(g: &mut GuiApp, ctx: &egui::Context) {
    notes::commit(g);
    g.retro.show = None;
    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
}

/// The presentation's keys: `←` / `→` (or Page Up / Down, Space) move, Home
/// and End go to the first and last slide, `N` to the team notes, `Esc`
/// leaves. Nothing while a note is written (its field takes Enter and Esc).
pub fn keys(g: &mut GuiApp, ctx: &egui::Context) {
    let Some(mut slide) = g.retro.show else {
        return;
    };
    if ctx.memory(|m| m.focused().is_some()) || g.retro.notes.editing.is_some() {
        return;
    }
    let mut leave = false;
    for event in ctx.input(|i| i.events.clone()) {
        match event {
            Event::Key {
                key, pressed: true, ..
            } => match key {
                Key::ArrowRight | Key::PageDown | Key::Space => slide = (slide + 1).min(SLIDES - 1),
                Key::ArrowLeft | Key::PageUp | Key::Backspace => slide = slide.saturating_sub(1),
                Key::Home => slide = 0,
                Key::End => slide = SLIDES - 1,
                Key::Escape => leave = true,
                _ => {}
            },
            Event::Text(text) if text.chars().any(|c| c == 'n' || c == 'N') => slide = NOTES,
            _ => {}
        }
    }
    if leave {
        close(g, ctx);
    } else {
        g.retro.show = Some(slide);
    }
}

/// A slide's name, in the crumb.
fn name(slide: usize) -> &'static str {
    match slide {
        0 => tl("Opening"),
        1 => tl("How it went"),
        2 => tl("Worth discussing"),
        _ => tl("Team notes"),
    }
}

/// The slide shown, over the whole window.
pub fn screen(g: &mut GuiApp, ui: &mut Ui) {
    let Some(slide) = g.retro.show else {
        return;
    };
    let slide = slide.min(SLIDES - 1);
    let theme = g.theme;
    let ctx = ui.ctx().clone();
    let (_, pick, compare) = chosen(g);
    let Some(pick) = pick else {
        close(g, &ctx);
        return;
    };
    let analysed = analysed(g, &pick, compare.as_ref());
    let (model, lines) = (&analysed.0, &analysed.1);
    let project = crate::gui::shell::project_name(g);
    let mut go: Option<usize> = None;
    let mut leave = false;
    egui::Frame::new()
        .fill(theme.palette.content)
        .inner_margin(Margin::symmetric(36, 22))
        .show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            // Top: where we are, the slide's number, and the way out.
            ui.horizontal(|ui| {
                let crumb = if slide == 0 {
                    tf("{project} · Retro", &[("project", &project)])
                } else {
                    format!("{} · {}", model.title, name(slide))
                };
                ui.label(muted(&theme, crumb).size(theme.text_size));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, &theme, None, tl("Leave"), false).clicked() {
                        leave = true;
                    }
                    if ui
                        .add_enabled_ui(slide + 1 < SLIDES, |ui| {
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
                        muted(&theme, format!("{} / {SLIDES}", slide + 1)).size(theme.text_size),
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
                        .id_salt("retro_present")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.horizontal_top(|ui| {
                                ui.add_space(side);
                                ui.vertical(|ui| {
                                    ui.set_width(width);
                                    ui.add_space(28.0);
                                    match slide {
                                        0 => opening(ui, &theme, model, lines, compare.as_ref()),
                                        1 => {
                                            title(ui, &theme, tl("How it went · day by day"));
                                            let height = (body - 160.0).clamp(220.0, 520.0);
                                            view::chart(ui, &theme, model, height);
                                        }
                                        2 => discussing(ui, &theme, model),
                                        _ => {
                                            title(ui, &theme, tl("Team notes"));
                                            ui.label(
                                                muted(
                                                    &theme,
                                                    tl("What to keep, change and try · kept on this machine, in the Markdown copy"),
                                                )
                                                .size(theme.text_size),
                                            );
                                            ui.add_space(14.0);
                                            notes::columns(g, ui, &model.title, true);
                                        }
                                    }
                                });
                            });
                        });
                },
            );
            hints(ui, &theme, slide == NOTES);
        });
    if let Some(slide) = go {
        g.retro.show = Some(slide);
    }
    if leave {
        close(g, &ctx);
    }
}

/// A slide's title.
fn title(ui: &mut Ui, theme: &Theme, text: &str) {
    ui.label(semibold(text, 30.0).color(theme.palette.text));
    ui.add_space(12.0);
}

/// The opening slide: the milestone, its dates, its figures, the agenda.
fn opening(
    ui: &mut Ui,
    theme: &Theme,
    model: &Model,
    lines: &[Option<(bool, String)>; 2],
    compare: Option<&Choice>,
) {
    ui.label(muted(theme, tl("Retrospective").to_uppercase()).size(theme.text_size - 1.0));
    ui.add_space(4.0);
    ui.label(semibold(&model.title, 46.0).color(theme.palette.text));
    let mut when = match (model.start, model.end) {
        (Some(start), Some(end)) => format!(
            "{} → {}",
            crate::utils::day_text(start),
            crate::utils::day_text(end)
        ),
        (None, Some(end)) => tf("until {day}", &[("day", &crate::utils::day_text(end))]),
        _ => String::new(),
    };
    if let Some(compare) = compare {
        let with = tf("compared with {title}", &[("title", &compare.title)]);
        when = if when.is_empty() {
            with
        } else {
            format!("{when} · {with}")
        };
    }
    if !when.is_empty() {
        ui.label(muted(theme, when).size(theme.text_size + 3.0));
    }
    ui.add_space(26.0);
    view::figures(ui, theme, model, lines);
    ui.add_space(30.0);
    for (i, part) in [tl("How it went"), tl("Worth discussing"), tl("Team notes")]
        .into_iter()
        .enumerate()
    {
        ui.horizontal(|ui| {
            ui.label(
                semibold(format!("{}", i + 1), theme.text_size + 4.0).color(theme.tones.blue.fg),
            );
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(part)
                    .size(theme.text_size + 4.0)
                    .color(theme.palette.text),
            );
        });
        ui.add_space(4.0);
    }
}

/// The facts in large type, what came back and the longest waits beside them.
fn discussing(ui: &mut Ui, theme: &Theme, model: &Model) {
    title(ui, theme, tl("Worth discussing"));
    let gap = 28.0;
    let total = ui.available_width();
    let left = (total - gap) * 0.58;
    let right = total - gap - left;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        ui.allocate_ui_with_layout(Vec2::new(left, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 14.0;
            view::facts(ui, theme, model, theme.text_size + 6.0);
        });
        ui.allocate_ui_with_layout(Vec2::new(right, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            // Read only here: an MR opens from the page, not from the meeting's screen.
            let (mut back, mut wait) = (None, None);
            view::pair_cards(ui, theme, model, right, &mut back, &mut wait);
        });
    });
}

/// The keys, at the bottom; on the notes' slide, how a note is written.
fn hints(ui: &mut Ui, theme: &Theme, on_notes: bool) {
    let keys: &[(&str, &str)] = if on_notes {
        &[
            ("Enter", tl("keeps the note")),
            ("Esc", tl("leaves the field, then the presentation")),
            ("← →", tl("slides")),
        ]
    } else {
        &[
            ("← →", tl("slides")),
            ("Home", tl("first slide")),
            ("N", tl("team notes")),
            ("Esc", tl("leave")),
        ]
    };
    ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for (keys, what) in keys {
                for key in keys.split(' ') {
                    ui.add(bevel_widgets::kit::Keycap::new(key));
                }
                ui.label(muted(theme, *what));
                ui.add_space(14.0);
            }
        });
    });
}
