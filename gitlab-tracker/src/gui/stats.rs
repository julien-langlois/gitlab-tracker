//! The statistics page: the tabs and the time window in a side panel, each tab
//! drawn natively (KPI cards, bars, signals), and summary insights on the right.

use bevel_theme::{Theme, Tone};
use egui::{Align, Color32, CornerRadius, Layout, Margin, RichText, Sense, Ui, Vec2};
use gitlab_tracker_stats::poisson::{AnomalySeverity, QueueStatus};
use gitlab_tracker_stats::{CorrelationStrength, MetricPair, StatReport};

use super::shell::Sizes;
use super::tip::{Stat, Tip, TipExt};
use super::widgets::{
    badge, card, dot, mono, muted, page_title, rule, section_title, semibold, spinner,
};
use super::GuiApp;
use crate::actions::Action;
use crate::app::{StatsTab, StatsWindow};
use crate::i18n::{tc, tf, tl, tn};

mod aging;
mod ahead;
mod correlations;
mod figures;
mod flow_tab;
mod forecasts;
mod insights;
mod lives;
mod overview;
mod quality;
mod sparks;

use aging::*;
use ahead::*;
use bevel_widgets::kit::paint::Crisp as _;
use correlations::*;
use figures::*;
use flow_tab::*;
use forecasts::*;
use insights::*;
use lives::*;
use overview::*;
use quality::*;
use sparks::*;

const TABS: [StatsTab; 5] = [
    StatsTab::Overview,
    StatsTab::Flow,
    StatsTab::Quality,
    StatsTab::Forecasts,
    StatsTab::Correlations,
];

/// The time windows' short names (English: translated where drawn).
const WINDOWS: [(StatsWindow, &str); 4] = [
    (StatsWindow::Last30Days, "30 d"),
    (StatsWindow::Last90Days, "90 d"),
    (StatsWindow::Last365Days, "1 y"),
    (StatsWindow::AllTime, "All"),
];

const GAP: f32 = 12.0;

/// MRs from which the sample-based figures (medians, correlations) are reliable.
const SAMPLE_TARGET: usize = 30;

pub fn screen(g: &mut GuiApp, ui: &mut Ui, sizes: &Sizes) {
    let theme = g.theme;
    if let Some(width) = sizes.views {
        egui::Panel::left("stats_nav")
            .show_separator_line(false)
            .exact_size(width)
            .resizable(false)
            .frame(theme.panel_frame())
            .show(ui, |ui| {
                let edge = ui.max_rect();
                ui.painter()
                    .hairline_v(edge.right() - 0.5, edge.y_range(), theme.palette.border);
                ui.set_max_width(ui.available_width());
                nav(g, ui);
            });
    }
    let report = g.app.stats_view.report.clone();
    if let (Some(width), Some(report)) = (sizes.inspector, report.as_ref()) {
        egui::Panel::right("stats_insights")
            .show_separator_line(false)
            .exact_size(width)
            .resizable(false)
            .frame(theme.panel_frame())
            .show(ui, |ui| {
                let edge = ui.max_rect();
                ui.painter()
                    .hairline_v(edge.left(), edge.y_range(), theme.palette.border);
                ui.set_max_width(ui.available_width());
                insights_panel(ui, &theme, report, &mut g.app.stats_view.tab);
            });
    }
    egui::CentralPanel::default()
        .frame(
            theme
                .content_frame()
                .inner_margin(Margin::symmetric(24, 20)),
        )
        .show(ui, |ui| main(g, ui, sizes.views.is_none()));
}

// ── Side panel ───────────────────────────────────────────────────────────────

fn nav(g: &mut GuiApp, ui: &mut Ui) {
    let theme = g.theme;
    egui::Frame::new()
        .inner_margin(Margin {
            left: 14,
            right: 14,
            top: 14,
            bottom: 12,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.label(semibold(tl("Statistics"), theme.text_size + 1.0));
            ui.label(muted(&theme, tl("Local SQLite snapshots")));
        });
    rule(ui, &theme);
    egui::Frame::new()
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            for (i, tab) in TABS.into_iter().enumerate() {
                let selected = g.app.stats_view.tab == tab;
                let (rect, response) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::click());
                let fill = if selected {
                    theme.palette.selection
                } else if response.hovered() {
                    theme.palette.raised
                } else {
                    Color32::TRANSPARENT
                };
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(theme.radii.medium), fill);
                let (font, color) = if selected {
                    (
                        bevel_theme::fonts::medium(theme.text_size),
                        theme.palette.text,
                    )
                } else {
                    (
                        egui::FontId::proportional(theme.text_size),
                        theme.palette.text_secondary,
                    )
                };
                ui.painter().text(
                    egui::pos2(rect.left() + 10.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    tab.label(),
                    font,
                    color,
                );
                ui.painter().text(
                    egui::pos2(rect.right() - 10.0, rect.center().y),
                    egui::Align2::RIGHT_CENTER,
                    (i + 1).to_string(),
                    egui::FontId::proportional(theme.text_size - 2.0),
                    theme.palette.text_muted,
                );
                if response
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    g.app.stats_view.tab = tab;
                }
            }
        });
    egui::Frame::new()
        .inner_margin(Margin::symmetric(14, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(muted(&theme, tl("Period (W)")));
            period_selector(g, ui);
            ui.add_space(8.0);
            ui.label(muted(&theme, tl("Durations")));
            durations_selector(g, ui);
            ui.label(
                RichText::new(tl(
                    "Weekends and public holidays (from Availability) are left out of every duration on every tab.",
                ))
                .size(theme.text_size - 2.0)
                .color(theme.palette.text_muted),
            );
        });
    footer(g, ui);
}

/// Height of the side panel's footer (its hairline included).
const FOOTER: f32 = 60.0;

/// The side panel's foot: when the report was computed, and the button that
/// computes it again.
fn footer(g: &mut GuiApp, ui: &mut Ui) {
    let theme = g.theme;
    let report = g.app.stats_view.report.as_ref();
    let at = report.and_then(computed_at);
    let sample = report.map(|r| r.aggregated.total_mrs);
    let room = ui.available_height() - FOOTER;
    if room > 0.0 {
        ui.add_space(room);
    }
    let edge = ui.cursor().top();
    ui.painter()
        .hairline_h(ui.max_rect().x_range(), edge + 0.5, theme.palette.border);
    egui::Frame::new()
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let (icon, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                super::icons::paint(
                    ui.painter(),
                    icon,
                    super::icons::Icon::Clock,
                    theme.palette.text_muted,
                );
                let loading = g.app.stats_view.loading;
                let when = ui
                    .vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(
                            RichText::new(tl("Last computed"))
                                .size(theme.text_size - 2.0)
                                .color(theme.palette.text_muted),
                        );
                        let value = if loading {
                            tl("Computing…").to_string()
                        } else {
                            at.map_or_else(|| tl("Not yet").to_string(), relative)
                        };
                        ui.label(semibold(value, theme.text_size));
                    })
                    .response;
                let mut tip = Tip::new()
                    .title(tl("Last computed"))
                    .subtitle(g.app.stats_view.window.label());
                if let Some(at) = at {
                    tip = tip.stat(Stat::new(
                        tl("Computed on"),
                        at.format("%d/%m/%Y %H:%M").to_string(),
                    ));
                }
                if let Some(sample) = sample {
                    tip = tip.stat(Stat::new(tl("MRs in sample"), sample.to_string()));
                }
                when.rich(tip.hint(tl("R computes the report again")));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let style = theme.icon_button();
                    if super::widgets::icon_button_tip(
                        ui,
                        tl("Recompute"),
                        super::icons::Icon::Refresh,
                        &style,
                        28.0,
                        Tip::new().text(tl("Recompute the report (R)")),
                    )
                    .clicked()
                    {
                        g.pending.push(Action::RefreshStats);
                    }
                });
            });
        });
}

/// When the report was computed, in local time.
fn computed_at(report: &StatReport) -> Option<chrono::DateTime<chrono::Local>> {
    chrono::DateTime::parse_from_rfc3339(&report.generated_at)
        .ok()
        .map(|at| at.with_timezone(&chrono::Local))
}

/// "Today, 13:39", "Yesterday, 18:02", or the day before that.
fn relative(at: chrono::DateTime<chrono::Local>) -> String {
    let time = at.format("%H:%M").to_string();
    let today = chrono::Local::now().date_naive();
    match (today - at.date_naive()).num_days() {
        0 => tf("Today, {time}", &[("time", &time)]),
        1 => tf("Yesterday, {time}", &[("time", &time)]),
        _ => at.format("%d/%m/%Y %H:%M").to_string(),
    }
}

/// When the report was computed, in local time: "Generated 16/12/2026 14:32".
fn generated(report: &StatReport) -> String {
    let date = computed_at(report).map_or_else(
        || report.generated_at.clone(),
        |at| at.format("%d/%m/%Y %H:%M").to_string(),
    );
    tf("Generated {date}", &[("date", &date)])
}

/// The time windows as a segmented control.
fn period_selector(g: &mut GuiApp, ui: &mut Ui) {
    let theme = g.theme;
    let labels = WINDOWS.map(|(_, label)| tl(label));
    let tips = WINDOWS.map(|(window, _)| window.label());
    let selected = WINDOWS
        .iter()
        .position(|(window, _)| g.app.stats_view.window == *window)
        .unwrap_or(0);
    if let Some(i) = segments(ui, &theme, "period", &labels, &tips, selected) {
        g.app.stats_view.window = WINDOWS[i].0;
        g.pending.push(Action::RefreshStats);
    }
}

/// Calendar or working days, as a segmented control.
fn durations_selector(g: &mut GuiApp, ui: &mut Ui) {
    let theme = g.theme;
    let labels = [tl("Calendar"), tl("Working days")];
    let tips = [
        format!(
            "{}\n{}",
            labels[0],
            tl("Every day counts, weekends included")
        ),
        format!(
            "{}\n{}",
            labels[1],
            tl("Weekends and public holidays left out")
        ),
    ];
    let tips = tips.each_ref().map(String::as_str);
    let selected = usize::from(g.app.stats_view.working_days);
    if let Some(i) = segments(ui, &theme, "durations", &labels, &tips, selected) {
        g.app.stats_view.working_days = i == 1;
        g.pending.push(Action::RefreshStats);
    }
}

/// A segmented control of `labels` (each with its tip), `selected` raised;
/// the segment clicked, when it is not the selected one.
fn segments(
    ui: &mut Ui,
    theme: &Theme,
    id: &str,
    labels: &[&str],
    tips: &[&str],
    selected: usize,
) -> Option<usize> {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::hover());
    let radius = CornerRadius::same(theme.radii.medium);
    ui.painter()
        .crisp_frame(rect, radius, theme.palette.input, theme.palette.border);
    let inner = rect.shrink(2.0);
    let width = inner.width() / labels.len() as f32;
    let mut picked = None;
    for (i, label) in labels.iter().enumerate() {
        let segment = egui::Rect::from_min_size(
            egui::pos2(inner.left() + i as f32 * width, inner.top()),
            Vec2::new(width, inner.height()),
        );
        let response = ui.interact(segment, ui.scope_id().with((id, i)), Sense::click());
        let on = i == selected;
        if on {
            ui.painter()
                .rect_filled(segment, CornerRadius::same(4), theme.palette.raised);
        }
        let color = if on || response.hovered() {
            theme.palette.text
        } else {
            theme.palette.text_muted
        };
        ui.painter().text(
            segment.center(),
            egui::Align2::CENTER_CENTER,
            *label,
            egui::FontId::proportional(theme.text_size - 1.0),
            color,
        );
        response
            .widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, *label));
        if response
            .tip_lines(tips.get(i).copied().unwrap_or(""))
            .clicked()
            && !on
        {
            picked = Some(i);
        }
    }
    picked
}

// ── Main area ────────────────────────────────────────────────────────────────

fn main(g: &mut GuiApp, ui: &mut Ui, compact: bool) {
    let theme = g.theme;
    // The Forecasts tab's look ahead: the pace of the last weeks, with the
    // absences, as Milestones reads it.
    let ahead = (g.app.stats_view.tab == StatsTab::Forecasts && g.app.stats_view.report.is_some())
        .then(|| {
            let ctx = ui.ctx().clone();
            let now = chrono::Utc::now();
            let overview = g.details.project(&g.app, &ctx).cloned();
            Ahead {
                pace: super::milestones::Pace::read(g, &ctx, overview.as_ref(), now),
                open: Live::of(&g.app).open,
                now,
            }
        });
    let view = &g.app.stats_view;
    let tab = view.tab;
    let detail = match view.report.as_ref() {
        Some(report) => {
            let mut detail = format!(
                "{} · {}",
                view.window.label(),
                tn(
                    report.aggregated.total_mrs as u64,
                    "{n} MR in sample",
                    "{n} MRs in sample"
                ),
            );
            if report.working_days {
                detail.push_str(" · ");
                detail.push_str(tl("durations in working days"));
            }
            let bots = report.quality.bots_left_out;
            if bots > 0 {
                detail.push_str(" · ");
                detail.push_str(&tn(
                    bots as u64,
                    "{n} bot MR left out",
                    "{n} bot MRs left out",
                ));
            }
            detail
        }
        None => view.window.label().to_string(),
    };
    page_title(ui, &theme, tab.label(), detail);
    if compact {
        // No side panel: tabs and window inline.
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let mut picked = TABS.iter().position(|t| *t == tab).unwrap_or_default();
            let names = TABS.map(StatsTab::label);
            ui.add(bevel_widgets::kit::Segmented::new(&mut picked, &names).id_salt("stats_tabs"));
            g.app.stats_view.tab = TABS[picked];
            ui.add_space(12.0);
            ui.allocate_ui(Vec2::new(220.0, 28.0), |ui| period_selector(g, ui));
        });
    }
    ui.add_space(16.0);

    let view = &g.app.stats_view;
    if view.loading {
        ui.horizontal(|ui| {
            spinner(
                ui,
                ui.spacing().interact_size.y,
                ui.visuals().strong_text_color(),
            );
            ui.label(muted(&theme, tl("Computing statistics…")));
        });
        return;
    }
    if let Some(error) = &view.error {
        ui.label(RichText::new(format!("✘ {error}")).color(theme.tones.red.fg));
        return;
    }
    let Some(report) = view.report.clone() else {
        ui.label(muted(
            &theme,
            tl(
                "No stats available yet. They are recorded as MRs are merged or refreshed: \
             come back after a few MR events.",
            ),
        ));
        return;
    };
    let live = Live::of(&g.app);
    let mut pick = None;
    let mut opened = None;
    let mut quality_pick = None;
    let scroll = egui::ScrollArea::vertical().auto_shrink(false);
    // Development aid (debug builds): `GITLAB_TRACKER_GUI_STATS=flow,scroll=900`
    // opens the tab scrolled down, to capture its lower cards.
    #[cfg(debug_assertions)]
    let scroll = match std::env::var("GITLAB_TRACKER_GUI_STATS")
        .unwrap_or_default()
        .split(',')
        .find_map(|w| w.strip_prefix("scroll=")?.parse::<f32>().ok())
    {
        Some(offset) if ui.ctx().cumulative_pass_nr() < 12 => scroll.vertical_scroll_offset(offset),
        _ => scroll,
    };
    scroll.show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = GAP;
        match tab {
            StatsTab::Overview => {
                let days = match view.window.to_query_window() {
                    Some(gitlab_tracker_stats::TimeWindow::LastDays(n)) => Some(i64::from(n)),
                    _ => None,
                };
                pick = overview(ui, &theme, &report, &live, days);
            }
            StatsTab::Flow => {
                let open = open_mrs(&g.app, report.calendar.as_ref(), chrono::Utc::now());
                opened = flow(ui, &theme, &report, &open);
            }
            StatsTab::Quality => {
                let place = &g.app.config.public_holidays;
                let place = (report.working_days && !place.is_empty()).then_some(place.as_str());
                quality_pick = quality(ui, &theme, &report, place);
            }
            StatsTab::Forecasts => {
                if let Some(ahead) = &ahead {
                    forecasts(ui, &theme, &report, ahead);
                }
            }
            StatsTab::Correlations => {
                if let Some(id) = correlations(ui, &theme, &report) {
                    opened = Some(id);
                }
            }
        }
        // Without the side panel, the report's time closes the page.
        if compact {
            ui.add_space(4.0);
            ui.label(muted(&theme, generated(&report)));
        }
    });
    if let Some((key, label)) = pick {
        g.focus_on(&key, label);
    }
    if let Some(id) = opened {
        g.open_mr(&id);
    }
    match quality_pick {
        Some(QualityPick::List(label, ids)) => g.focus_on_ids(label, ids),
        Some(QualityPick::Open(id)) => g.open_mr(&id),
        None => {}
    }
}

/// What is open right now, from the tracked MRs: the backlog shows the same
/// MRs as the cockpit (the snapshots only know the MRs recorded in the window).
struct Live {
    /// Open MRs.
    open: usize,
    /// Ages in days of the open MRs (those with a creation date), ascending.
    ages: Vec<f64>,
    /// Open MRs untouched for 7, 14 and 30 days.
    stale: [usize; 3],
}

impl Live {
    fn of(app: &crate::app::App) -> Self {
        let now = chrono::Utc::now();
        let days = |at: Option<&str>| {
            at.and_then(|at| at.parse::<chrono::DateTime<chrono::Utc>>().ok())
                .map(|at| (now - at).num_hours() as f64 / 24.0)
        };
        let open: Vec<_> = app
            .mrs
            .iter()
            .filter(|mr| mr.state == crate::models::GitlabMrState::Opened)
            .collect();
        let mut ages: Vec<f64> = open
            .iter()
            .filter_map(|mr| days(mr.created_at.as_deref()))
            .collect();
        ages.sort_by(f64::total_cmp);
        let idle: Vec<f64> = open
            .iter()
            .filter_map(|mr| days(mr.updated_at.as_deref()))
            .collect();
        let stale = [7.0, 14.0, 30.0].map(|limit| idle.iter().filter(|d| **d >= limit).count());
        Self {
            open: open.len(),
            ages,
            stale,
        }
    }
}
