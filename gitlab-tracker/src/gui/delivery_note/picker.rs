//! The "Delivery note" button of the Environments and Tracker pages, and its
//! panel: the branch and the period, how it is written, a preview, and Copy,
//! Save as… and Mark as delivered.

use bevel_theme::{fonts, Theme};
use egui::text::LayoutJob;
use egui::{Align, Color32, CornerRadius, FontId, Layout, Margin, RichText, TextFormat, Ui, Vec2};

use super::*;
use crate::gui::icons::Icon;
use crate::gui::standup::{heading, link, separator};
use crate::gui::tip::{Tip, TipExt};
use crate::gui::widgets::{button, muted, pill_toggle, switch};
use crate::gui::{tones, GuiApp};
use bevel_widgets::kit::paint::Crisp as _;

const PANEL_WIDTH: f32 = 820.0;
const LEFT_WIDTH: f32 = 300.0;
const BODY_HEIGHT: f32 = 380.0;

/// What the panel asks for once drawn.
#[derive(Default)]
struct Asked {
    copy: bool,
    save: bool,
    delivered: bool,
}

/// The page's "Delivery note" button and the panel it opens; `default_branch`
/// is the branch it offers first (the one picked on the page).
pub fn button_and_panel(g: &mut GuiApp, ui: &mut Ui, default_branch: Option<&str>) {
    let theme = g.theme;
    let branches: Vec<String> = g
        .app
        .branch_flow()
        .in_order()
        .iter()
        .map(|b| b.name.clone())
        .collect();
    let response = button(ui, &theme, Some(Icon::Document), tl("Delivery note"), false).tip(tl(
        "What reached an environment over a period, by ticket, to send to the client",
    ));
    if branches.is_empty() {
        return;
    }
    // Development aid (debug builds): `GITLAB_TRACKER_GUI_PAGE=delivery_note` keeps it open.
    #[cfg(debug_assertions)]
    let forced = std::env::var("GITLAB_TRACKER_GUI_PAGE").as_deref() == Ok("delivery_note");
    #[cfg(not(debug_assertions))]
    let forced = false;
    // The panel keeps its own open flag instead of egui's popup memory: that
    // memory holds one popup at a time, so opening the branch list inside the
    // panel would close the panel.
    let open_id = egui::Popup::default_response_id(&response).with("open");
    let mut open = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(open_id))
        .unwrap_or(false);
    if response.clicked() {
        open = !open;
    }
    open |= forced;
    ui.ctx().data_mut(|d| d.insert_temp(open_id, open));
    if !open {
        return;
    }
    // A popup of the panel's own (the branch list) open when the frame starts:
    // a click or Escape then goes to it, not to the panel.
    let inner_open = egui::Popup::is_any_open(ui.ctx());
    // The branch: the one picked in the panel, else the page's, else the one
    // before production (where the client tries what comes).
    let branch = g
        .delivery_note
        .branch
        .clone()
        .filter(|b| branches.contains(b))
        .or_else(|| {
            default_branch
                .map(str::to_string)
                .filter(|b| branches.contains(b))
        })
        .unwrap_or_else(|| {
            branches
                .len()
                .checked_sub(2)
                .and_then(|i| branches.get(i))
                .or_else(|| branches.last())
                .cloned()
                .unwrap_or_default()
        });
    let ctx = ui.ctx().clone();
    let overview = g.details.project(&g.app, &ctx).cloned();
    let environment = environment_of(overview.as_ref(), &branch);
    let delivered = g.delivery_note.delivered_at(&g.app.project_id, &branch);
    let tag = latest_tag(overview.as_ref());
    let mut settings = g.delivery_note.settings;
    let now = Utc::now();
    let since = match settings.period {
        Period::SinceLastNote => delivered,
        Period::Week => Some(now - chrono::Duration::days(7)),
        Period::TwoWeeks => Some(now - chrono::Duration::days(14)),
        Period::Month => Some(now - chrono::Duration::days(30)),
        Period::SinceLatestTag => tag.as_ref().map(|t| t.1),
    }
    .or_else(|| Some(now - chrono::Duration::days(14)));
    let note = build(&g.app, &branch, environment.clone(), since, now, &settings);

    let frame = egui::Frame::new()
        .fill(theme.palette.raised)
        .stroke(crate::gui::widgets::hairline(
            ui.ctx(),
            theme.palette.border,
        ))
        .corner_radius(CornerRadius::same(theme.radii.large))
        .shadow(egui::Shadow {
            offset: [0, 10],
            blur: 28,
            spread: 0,
            color: Color32::from_black_alpha(90),
        });
    let mut picked_branch = None;
    let mut asked = Asked::default();
    let demo = g.demo;
    let saving = g.export.is_saving();
    let shown = egui::Popup::menu(&response)
        .open(true)
        .align(egui::RectAlign::BOTTOM_END)
        .gap(6.0)
        .frame(frame)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            let names: Vec<&str> = branches.iter().map(String::as_str).collect();
            let context = Context {
                names: &names,
                branch: &branch,
                environment: environment.as_deref(),
                delivered,
                tag: tag.as_ref(),
                demo,
                saving,
            };
            panel(
                ui,
                &theme,
                &note,
                &mut settings,
                &context,
                &mut picked_branch,
                &mut asked,
            );
            if asked.copy || asked.save {
                ui.close();
            }
        });
    let close = shown.is_some_and(|r| r.response.should_close());
    if close && (!inner_open || asked.copy || asked.save) && !forced {
        ui.ctx().data_mut(|d| d.insert_temp(open_id, false));
    }
    g.delivery_note.settings = settings;
    if let Some(b) = picked_branch {
        g.delivery_note.branch = Some(b);
    }
    if asked.delivered {
        g.delivery_note
            .delivered
            .insert((g.app.project_id.clone(), branch.clone()), now.timestamp());
        g.app.flash(
            tf(
                "{branch} marked as delivered: the next note starts now",
                &[("branch", environment.as_deref().unwrap_or(&branch))],
            ),
            false,
        );
    }
    if asked.copy {
        ui.ctx().copy_text(markdown(&note, &settings));
        g.app.flash(tl("Delivery note copied as Markdown"), false);
    } else if asked.save {
        let name = format!(
            "delivery-{}-{}.md",
            branch.replace(['/', '\\', ' '], "-"),
            chrono::Local::now().format("%Y-%m-%d")
        );
        crate::gui::export::save_file(
            g,
            ui.ctx(),
            markdown(&note, &settings),
            name,
            (tl("Markdown"), &["md", "txt"]),
            tl("Save the delivery note"),
        );
    }
}

/// What the panel shows besides the note.
struct Context<'a> {
    names: &'a [&'a str],
    branch: &'a str,
    environment: Option<&'a str>,
    delivered: Option<DateTime<Utc>>,
    tag: Option<&'a (String, DateTime<Utc>)>,
    demo: bool,
    saving: bool,
}

fn local(at: DateTime<Utc>) -> String {
    at.with_timezone(&chrono::Local)
        .format("%Y-%m-%d %H:%M")
        .to_string()
}

fn panel(
    ui: &mut Ui,
    theme: &Theme,
    note: &Note,
    settings: &mut Settings,
    cx: &Context,
    picked_branch: &mut Option<String>,
    asked: &mut Asked,
) {
    ui.set_width(PANEL_WIDTH);
    ui.spacing_mut().item_spacing.y = 0.0;
    // Header: title, the branch, reset; the periods.
    egui::Frame::new()
        .inner_margin(Margin {
            left: 16,
            right: 14,
            top: 14,
            bottom: 12,
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(
                    RichText::new(tl("Delivery note")).font(fonts::semibold(theme.text_size + 2.0)),
                );
                let mut index = cx
                    .names
                    .iter()
                    .position(|b| *b == cx.branch)
                    .unwrap_or(usize::MAX);
                let width = crate::gui::widgets::select_width(ui, cx.names, 120.0);
                if bevel_widgets::kit::Select::new(&mut index, cx.names)
                    .name(tl("Branch"))
                    .placeholder(cx.branch)
                    .width(width)
                    .id_salt("delivery_note_branch")
                    .show(ui)
                    .changed()
                {
                    *picked_branch = cx.names.get(index).map(|b| (*b).to_string());
                }
                if let Some(env) = cx.environment {
                    ui.add(bevel_widgets::kit::Badge::new(env, theme.tones.blue).pill())
                        .tip(tl("The environment GitLab last deployed from this branch"));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let defaults = Settings::default();
                    if *settings != defaults && link(ui, theme, tl("Reset")).clicked() {
                        *settings = defaults;
                    }
                });
            });
            ui.add_space(12.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                for period in Period::ALL {
                    let unavailable = match period {
                        Period::SinceLastNote => cx.delivered.is_none(),
                        Period::SinceLatestTag => cx.tag.is_none(),
                        _ => false,
                    };
                    let r = ui
                        .add_enabled_ui(!unavailable, |ui| {
                            pill_toggle(
                                ui,
                                theme,
                                period.label(),
                                theme.tones.blue,
                                settings.period == period && !unavailable,
                            )
                        })
                        .inner;
                    let tip = match period {
                        Period::SinceLastNote => Some(match cx.delivered {
                            Some(at) => tf("Marked as delivered {when}", &[("when", &local(at))]),
                            None => tl("Once this branch has been marked as delivered").to_string(),
                        }),
                        Period::SinceLatestTag => Some(match cx.tag {
                            Some((tag, at)) => {
                                tf("{tag}, made {when}", &[("tag", tag), ("when", &local(*at))])
                            }
                            None => tl("Once the project has a release tag").to_string(),
                        }),
                        _ => None,
                    };
                    let r = match tip {
                        Some(tip) => Tip::new().text(tip).show(r),
                        None => r,
                    };
                    if r.clicked() {
                        settings.period = period;
                    }
                }
            });
        });
    separator(ui, theme);

    // Body: the choices on the left, the preview on the right.
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let left = ui
            .allocate_ui_with_layout(
                Vec2::new(LEFT_WIDTH, BODY_HEIGHT),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(LEFT_WIDTH);
                    ui.set_min_height(BODY_HEIGHT);
                    ui.add_space(6.0);
                    heading(ui, theme, tl("Group by"));
                    egui::Frame::new()
                        .inner_margin(Margin::symmetric(16, 4))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                for (grouping, label) in [
                                    (Grouping::Milestone, tl("Milestone")),
                                    (Grouping::TicketType, tl("Ticket type")),
                                ] {
                                    if pill_toggle(
                                        ui,
                                        theme,
                                        label,
                                        theme.tones.purple,
                                        settings.grouping == grouping,
                                    )
                                    .clicked()
                                    {
                                        settings.grouping = grouping;
                                    }
                                }
                            });
                        });
                    heading(ui, theme, tl("Show"));
                    egui::Frame::new()
                        .inner_margin(Margin::symmetric(16, 4))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 10.0;
                            let rows: [(&mut bool, &str, &str); 4] = [
                                (
                                    &mut settings.mrs,
                                    tl("Each ticket's MRs"),
                                    tl("Under the ticket, with their titles"),
                                ),
                                (
                                    &mut settings.time,
                                    tl("Time spent"),
                                    tl("From the ticket tracker; better left out of a note for the client"),
                                ),
                                (
                                    &mut settings.partial,
                                    tl("Tickets delivered in part"),
                                    tl("Set apart, with the MRs not there yet"),
                                ),
                                (
                                    &mut settings.links,
                                    tl("Links"),
                                    tl("The ids link to GitLab and the tracker"),
                                ),
                            ];
                            for (value, label, tip) in rows {
                                if switch(ui, theme, *value, label).tip(tip).clicked() {
                                    *value = !*value;
                                }
                            }
                        });
                },
            )
            .response
            .rect;
        ui.painter().hairline_v(
            left.right(),
            egui::Rangef::new(left.top(), left.bottom()),
            theme.palette.border,
        );
        ui.allocate_ui_with_layout(
            Vec2::new(PANEL_WIDTH - LEFT_WIDTH, left.height()),
            Layout::top_down(Align::Min),
            |ui| {
                egui::Frame::new()
                    .inner_margin(Margin::symmetric(14, 12))
                    .show(ui, |ui| preview(ui, theme, note, settings, left.height() - 24.0));
            },
        );
    });
    separator(ui, theme);

    // Footer: mark as delivered; save and copy.
    egui::Frame::new()
        .inner_margin(Margin::symmetric(16, 10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let r = button(ui, theme, Some(Icon::Flag), tl("Mark as delivered"), false);
                let r = Tip::new()
                    .text(tl(
                        "Keeps this moment: “Since the last note” starts there next time",
                    ))
                    .hint(match cx.delivered {
                        Some(at) => tf("Last marked {when}", &[("when", &local(at))]),
                        None => tl("Never marked yet").to_string(),
                    })
                    .show(r);
                if r.clicked() {
                    asked.delivered = true;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if button(ui, theme, Some(Icon::Copy), tl("Copy"), true)
                        .tip(tl("As Markdown: a release ticket, an email, a chat"))
                        .clicked()
                    {
                        asked.copy = true;
                    }
                    let r = ui
                        .add_enabled_ui(!cx.demo && !cx.saving, |ui| {
                            button(ui, theme, None, tl("Save as…"), false)
                        })
                        .inner;
                    let r = if cx.demo {
                        r.tip_disabled(tl("The demo never writes to disk"))
                    } else {
                        r
                    };
                    if r.clicked() {
                        asked.save = true;
                    }
                });
            });
        });
}

/// The note as it will read: the title, the groups in small caps, each ticket
/// with its status as a pill.
fn preview(ui: &mut Ui, theme: &Theme, note: &Note, settings: &Settings, height: f32) {
    let p = &theme.palette;
    ui.horizontal(|ui| {
        ui.label(muted(theme, tl("Preview").to_uppercase()).size(theme.text_size - 2.5));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(muted(theme, note.count_text()).size(theme.text_size - 2.5));
        });
    });
    ui.add_space(8.0);
    bevel_widgets::kit::Well::new()
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let room = (height - 52.0).max(120.0);
            egui::ScrollArea::vertical()
                .max_height(room)
                .min_scrolled_height(room)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    let size = theme.text_size - 1.0;
                    // A ticket's row as high as its text and pill, not a control's.
                    ui.spacing_mut().interact_size.y = size + 6.0;
                    let wrap = ui.available_width();
                    for line in lines(note, settings) {
                        match line {
                            Line::Title(t) => {
                                ui.label(RichText::new(t).font(fonts::semibold(size + 2.0)));
                            }
                            Line::Sub(t) => {
                                ui.label(RichText::new(t).size(size - 0.5).color(p.text_muted));
                            }
                            Line::Heading(t) => {
                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new(t).font(fonts::semibold(size)).color(p.text),
                                );
                            }
                            Line::Item {
                                id,
                                text,
                                status,
                                time,
                                ..
                            } => {
                                ui.horizontal_wrapped(|ui| {
                                    ui.set_max_width(wrap);
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    let color = if settings.links {
                                        p.accent
                                    } else {
                                        p.text_muted
                                    };
                                    ui.label(
                                        RichText::new(id)
                                            .font(FontId::monospace(size - 0.5))
                                            .color(color),
                                    );
                                    ui.label(
                                        RichText::new(text).size(size).color(p.text_secondary),
                                    );
                                    if let Some(status) = status {
                                        let tone = tones::ticket_status(&status, &theme.tones);
                                        ui.add(
                                            bevel_widgets::kit::Badge::new(&status, tone).pill(),
                                        );
                                    }
                                    if let Some(time) = time {
                                        ui.label(
                                            RichText::new(time)
                                                .size(size - 1.0)
                                                .color(p.text_muted),
                                        );
                                    }
                                });
                            }
                            Line::Mr { id, text, .. } => {
                                let mut job = LayoutJob::default();
                                let format = |color| TextFormat {
                                    font_id: FontId::proportional(size - 1.0),
                                    color,
                                    ..TextFormat::default()
                                };
                                job.append(
                                    &id,
                                    0.0,
                                    TextFormat {
                                        font_id: FontId::monospace(size - 1.5),
                                        color: if settings.links {
                                            p.accent
                                        } else {
                                            p.text_muted
                                        },
                                        ..TextFormat::default()
                                    },
                                );
                                job.append("  ", 0.0, format(p.text_muted));
                                job.append(&text, 0.0, format(p.text_muted));
                                job.wrap.max_width = wrap - 22.0;
                                ui.horizontal_top(|ui| {
                                    ui.add_space(22.0);
                                    ui.add(egui::Label::new(job).wrap());
                                });
                            }
                            Line::Missing(t) => {
                                ui.horizontal_top(|ui| {
                                    ui.add_space(22.0);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(t)
                                                .size(size - 1.0)
                                                .color(theme.tones.amber.fg),
                                        )
                                        .wrap(),
                                    );
                                });
                            }
                            Line::Footer(t) => {
                                ui.add_space(8.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(t)
                                            .size(size - 1.5)
                                            .italics()
                                            .color(p.text_muted),
                                    )
                                    .wrap(),
                                );
                            }
                        }
                    }
                });
        });
}
