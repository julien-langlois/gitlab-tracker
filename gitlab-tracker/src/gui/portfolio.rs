//! The Portfolio page: every project open in a tab, side by side, the one
//! that needs attention most first — its first branch's pipeline, open MRs, what
//! waits for me, the next release, what runs on production, the last
//! delivery note, the merges of the last weeks — then the dates of the next
//! two weeks of every project on one lane. Read from what each tab already
//! holds; a click on a project opens its tab on the Cockpit.

use bevel_theme::{fonts, Theme, Tone};
use bevel_widgets::kit::paint::Crisp as _;
use chrono::{DateTime, Duration, Utc};
use egui::{Align, Color32, CornerRadius, Layout, Rect, Sense, Ui, Vec2};

use super::tip::{Tip, TipExt};
use super::widgets::{button, card_frame, kpi, muted, page_title, semibold};
use super::{GuiApp, Page, SlotState};
use crate::i18n::{tf, tl, tn};
use crate::utils::day_text;

mod lane;
mod model;
mod table;

pub use model::*;

/// The page, on the central panel.
pub fn page(g: &mut GuiApp, ui: &mut Ui) {
    let theme = g.theme;
    let now = Utc::now();
    let mut rows = rows(g, ui.ctx(), now);
    sort(&mut rows, g.portfolio_order);

    let mut copy = false;
    ui.horizontal(|ui| {
        let subtitle = if rows.len() < 2 {
            tl("Every project open in a tab, side by side: open another project in a tab to compare them")
                .to_string()
        } else {
            tl("Every project open in a tab, side by side · a click opens its tab on the Cockpit")
                .to_string()
        };
        page_title(ui, &theme, tl("Portfolio"), subtitle);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            copy = button(ui, &theme, None, tl("Copy as Markdown"), false).clicked();
            let labels = [tl("Needs attention"), tl("Next date"), tl("Tab order")];
            let orders = [Order::Attention, Order::NextDate, Order::Tabs];
            let selected = orders
                .iter()
                .position(|o| *o == g.portfolio_order)
                .unwrap_or(0);
            if let Some(picked) =
                super::board::segmented(ui, &theme, "portfolio_order", &labels, selected)
            {
                g.portfolio_order = orders[picked];
            }
        });
    });
    if copy {
        ui.ctx().copy_text(markdown(&rows));
        g.app
            .flash(format!("✔ {}", tl("Portfolio copied as Markdown")), false);
    }
    ui.add_space(14.0);

    egui::ScrollArea::vertical()
        .id_salt("portfolio")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            tiles(ui, &theme, &rows, now);
            ui.add_space(14.0);
            if let Some(tab) = table::table(ui, &theme, &rows) {
                g.activate(tab);
                g.open_page(Page::Cockpit);
                return;
            }
            ui.add_space(14.0);
            lane::lane(ui, &theme, &rows, now);
        });
}

/// The last delivery note of a project: its branch, and when.
type Delivered = Option<(String, DateTime<Utc>)>;

/// One row per loaded tab. The project's overview is asked for as each
/// tab's own pages would (kept for the refresh interval): no other read.
fn rows(g: &mut GuiApp, ctx: &egui::Context, now: DateTime<Utc>) -> Vec<Row> {
    let mine = super::today::collect(g);
    let for_me = |tab: usize| {
        mine.0
            .iter()
            .filter(|i| {
                i.tab == tab
                    && i.snoozed.is_none()
                    && matches!(i.kind, super::today::Kind::Review | super::today::Kind::Fix)
            })
            .count()
    };
    let delivered = |project: &str| {
        g.delivery_note
            .delivered
            .iter()
            .filter(|((p, _), _)| p == project)
            .max_by_key(|(_, at)| **at)
            .and_then(|((_, branch), at)| {
                DateTime::from_timestamp(*at, 0).map(|at| (branch.clone(), at))
            })
    };
    let mut inputs = Vec::new();
    for (tab, slot) in g.tabs.iter().enumerate() {
        match &slot.state {
            SlotState::Active | SlotState::Parked(_) => inputs.push(tab),
            _ => {}
        }
    }
    let wanted: Vec<(usize, usize, Delivered)> = inputs
        .iter()
        .map(|tab| {
            let project = match &g.tabs[*tab].state {
                SlotState::Parked(t) => t.app.project_id.clone(),
                _ => g.app.project_id.clone(),
            };
            (*tab, for_me(*tab), delivered(&project))
        })
        .collect();
    drop(mine);
    let mut rows = Vec::new();
    for (tab, for_me, delivered) in wanted {
        let row = match &mut g.tabs[tab].state {
            SlotState::Parked(parked) => {
                let parked = &mut **parked;
                parked.details.project(&parked.app, ctx);
                model::row(
                    Input {
                        tab,
                        app: &parked.app,
                        overview: parked.details.project_ready(),
                        for_me,
                        delivered,
                    },
                    now,
                )
            }
            _ => {
                g.details.project(&g.app, ctx);
                model::row(
                    Input {
                        tab,
                        app: &g.app,
                        overview: g.details.project_ready(),
                        for_me,
                        delivered,
                    },
                    now,
                )
            }
        };
        rows.push(row);
    }
    rows
}

/// The four figures over the table.
fn tiles(ui: &mut Ui, theme: &Theme, rows: &[Row], now: DateTime<Utc>) {
    let t = &theme.tones;
    let p = &theme.palette;
    let attention = rows.iter().filter(|r| r.level <= Level::Amber).count();
    let for_me: usize = rows.iter().map(|r| r.for_me).sum();
    let with_me = rows.iter().filter(|r| r.for_me > 0).count();
    let releases: Vec<&Event> = rows
        .iter()
        .flat_map(|r| &r.events)
        .filter(|e| matches!(e.kind, EventKind::Release { .. }))
        .collect();
    let late = rows
        .iter()
        .flat_map(|r| r.events.iter().map(move |e| (r, e)))
        .find(|(_, e)| matches!(e.kind, EventKind::Release { late: true, .. }));
    let freeze = rows
        .iter()
        .flat_map(|r| r.events.iter().map(move |e| (r, e)))
        .filter(|(_, e)| e.kind == EventKind::Freeze)
        .min_by_key(|(_, e)| e.start);
    let freeze_projects: Vec<&str> = match freeze {
        Some((_, first)) => rows
            .iter()
            .filter(|r| {
                r.events
                    .iter()
                    .any(|e| e.kind == EventKind::Freeze && e.start == first.start)
            })
            .map(|r| r.name.as_str())
            .collect(),
        None => Vec::new(),
    };
    let today = now.date_naive();
    let tiles: [(String, String, Color32, String, Color32); 4] = [
        (
            tl("Projects").to_string(),
            rows.len().to_string(),
            p.text,
            tn(
                attention as u64,
                "open in tabs · {n} needs attention",
                "open in tabs · {n} need attention",
            ),
            if attention > 0 {
                t.amber.fg
            } else {
                p.text_muted
            },
        ),
        (
            tl("Waiting for you").to_string(),
            for_me.to_string(),
            if for_me > 0 { t.amber.fg } else { p.text },
            tn(
                with_me as u64,
                "reviews and fixes, in {n} project",
                "reviews and fixes, in {n} projects",
            ),
            p.text_muted,
        ),
        (
            tf(
                "Releases in the next {n} days",
                &[("n", &AHEAD_DAYS.to_string())],
            ),
            releases.len().to_string(),
            p.text,
            match late {
                Some((_, e)) => e.text.clone(),
                None => tl("none late").to_string(),
            },
            if late.is_some() {
                t.red.fg
            } else {
                p.text_muted
            },
        ),
        (
            tl("Next freeze").to_string(),
            match freeze {
                Some((_, e)) if e.start <= today => tl("Now").to_string(),
                Some((_, e)) => day_text(e.start),
                None => "—".to_string(),
            },
            p.text,
            match freeze {
                Some((_, e)) => format!("{} · {}", e.text, freeze_projects.join(", ")),
                None => tf(
                    "none in the next {n} days",
                    &[("n", &AHEAD_DAYS.to_string())],
                ),
            },
            p.text_muted,
        ),
    ];
    let gap = 12.0;
    let per_line = if ui.available_width() < 760.0 { 2 } else { 4 };
    let width = (ui.available_width() - gap * (per_line - 1) as f32) / per_line as f32;
    for line in tiles.chunks(per_line) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (label, value, value_color, caption, caption_color) in line {
                ui.allocate_ui_with_layout(
                    Vec2::new(width, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        kpi(
                            ui,
                            theme,
                            label,
                            value,
                            *value_color,
                            caption,
                            *caption_color,
                        );
                    },
                );
            }
        });
        ui.add_space(gap);
    }
}

/// The tone of a level.
fn level_tone(theme: &Theme, level: Level) -> Option<Tone> {
    match level {
        Level::Red => Some(theme.tones.red),
        Level::Amber => Some(theme.tones.amber),
        Level::Calm => Some(theme.tones.green),
        Level::Quiet => None,
    }
}

/// What a project needs, in words: its flags, else that nothing is urgent
/// (or that it is quiet).
fn attention_text(row: &Row) -> String {
    if row.flags.is_empty() {
        return match row.level {
            Level::Quiet => tl("Quiet: no merge for 3 weeks").to_string(),
            _ => tl("Nothing urgent").to_string(),
        };
    }
    row.flags
        .iter()
        .map(|f| f.text.as_str())
        .collect::<Vec<_>>()
        .join(" · ")
}

/// The next release, in words: its title, and its date or what is left.
fn release_text(release: &Release) -> String {
    match release.days_left {
        Some(d) if d < 0 => tn((-d) as u64, "{n} day late", "{n} days late"),
        Some(0) => tl("due today").to_string(),
        Some(d) => tn(d as u64, "in {n} day", "in {n} days"),
        None => tl("no due date").to_string(),
    }
}

/// The portfolio as a Markdown table, for a status mail or a chat.
fn markdown(rows: &[Row]) -> String {
    let mut out = format!(
        "| {} | {} | {} | {} | {} | {} |\n|---|---|---|---|---|---|\n",
        tl("Project"),
        tl("What needs attention"),
        tl("Open MRs"),
        tl("Next release"),
        tl("Production"),
        tl("Last delivery note"),
    );
    for r in rows {
        let release = r.release.as_ref().map_or("—".to_string(), |rel| {
            format!("{} ({})", rel.title, release_text(rel))
        });
        let production = r.production.as_ref().map_or("—".to_string(), |p| {
            p.version.clone().unwrap_or_else(|| p.branch.clone())
        });
        let note = r
            .delivered
            .as_ref()
            .map_or("—".to_string(), |(branch, at)| {
                format!("{branch} · {}", at.date_naive())
            });
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} |\n",
            r.name,
            attention_text(r).replace('|', "/"),
            r.open,
            release,
            production,
            note
        ));
    }
    out
}

/// A rounded chip at `rect`'s left centre: `text` in `tone`; its width.
fn chip(ui: &Ui, theme: &Theme, at: egui::Pos2, text: &str, tone: Tone) -> f32 {
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        fonts::medium(theme.text_size - 2.0),
        tone.fg,
    );
    let size = Vec2::new(galley.size().x + 14.0, 20.0);
    let rect = Rect::from_min_size(at - Vec2::new(0.0, size.y / 2.0), size);
    ui.painter().crisp_frame(
        rect,
        CornerRadius::same(10),
        tone.bg,
        tone.fg.gamma_multiply(0.35),
    );
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, tone.fg);
    size.x
}

/// A date as the rows say it: "Mon 30/11".
fn date_text(at: DateTime<Utc>) -> String {
    day_text(at.with_timezone(&chrono::Local).date_naive())
}

#[cfg(test)]
mod tests;
