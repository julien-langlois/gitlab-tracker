//! Over the tickets: where they stand (the milestone and its due date from
//! GitLab, the tracker's statuses in one bar, rings for the time used, the
//! tickets in step with their code and those on production) beside where the
//! time went, by ticket type. And the milestone picker of the page's title.

use std::f32::consts::{FRAC_PI_2, TAU};

use bevel_theme::{fonts, Theme};
use bevel_widgets::kit;
use chrono::NaiveDate;
use egui::{Align, Align2, Color32, Layout, RichText, Sense, Stroke, Ui, Vec2};
use gitlab_tracker_core::TicketTransitionTarget;

use super::super::board::{legend, segmented, segmented_width, stacked_bar};
use super::super::inspector::duration;
use super::super::tip::TipExt;
use super::super::tones;
use super::super::widgets::{card_frame, long_date, muted, semibold};
use super::drift::Drifting;
use super::{is_over, Row, Scope};
use crate::i18n::{tf, tl, tn};
use crate::models::GitLabMilestone;

/// The time card's width beside the band, on a wide page.
const TIME_CARD_WIDTH: f32 = 320.0;
/// Below this width the time card goes under the band.
const SIDE_BY_SIDE: f32 = 960.0;
/// A ring's room: its circle and caption.
const RING_WIDTH: f32 = 92.0;
/// At most this many ticket types; the rest are added up as "Other".
const TYPES: usize = 4;
/// A due date this close reads amber.
const SOON_DAYS: i64 = 14;

/// What the summary reads, gathered by the page.
pub(super) struct Inputs<'a> {
    pub rows: &'a [Row],
    pub scope: &'a Scope,
    /// The milestones of the tickets' MRs and their due dates, soonest first.
    pub milestones: &'a [(String, Option<String>)],
    /// GitLab's milestones, to leave the closed ones out of "next".
    pub closed: &'a [GitLabMilestone],
    pub statuses: Option<&'a [TicketTransitionTarget]>,
    pub drifting: &'a [Drifting],
    pub production: &'a str,
    /// The journey's last step: production.
    pub last_stage: usize,
    /// The MRs in scope with no ticket.
    pub orphans: usize,
    pub today: NaiveDate,
}

/// How close a due date is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Urgency {
    Later,
    Soon,
    Overdue,
}

/// The figures of the summary, computed once a frame from the rows in scope.
#[derive(Debug)]
pub(super) struct Facts {
    pub title: String,
    /// "due Thu 19 December · in 11 days", and how close.
    pub due: Option<(String, Urgency)>,
    pub tickets: usize,
    pub mrs: usize,
    pub orphans: usize,
    pub over: usize,
    /// Each status with its count, in the tracker's order.
    pub statuses: Vec<(String, usize)>,
    pub spent: u32,
    pub estimate: u32,
    /// The tickets in step with their code; `None` while the tracker's closed
    /// statuses are not known (or no branch is tracked).
    pub in_step: Option<usize>,
    /// The tickets with every MR on production; `None` without a tracked branch.
    pub shipped: Option<usize>,
    pub production: String,
    /// Each ticket type with its time spent and estimated, the most spent first.
    pub types: Vec<(String, u32, u32)>,
}

impl Facts {
    pub fn new(i: Inputs) -> Self {
        let rows = i.rows;
        let tickets = rows.len();
        let spent = rows.iter().filter_map(|r| r.ticket.time_spent).sum();
        let estimate = rows.iter().filter_map(|r| r.ticket.time_estimate).sum();
        let title = match i.scope {
            Scope::All => tl("All milestones").to_owned(),
            Scope::Milestone(t) => t.clone(),
            Scope::NoMilestone => tl("No milestone").to_owned(),
        };
        Self {
            title,
            due: due_line(&i),
            tickets,
            mrs: rows.iter().map(|r| r.mrs.len()).sum(),
            orphans: i.orphans,
            over: rows.iter().filter(|r| is_over(&r.ticket)).count(),
            statuses: statuses(rows, i.statuses),
            spent,
            estimate,
            in_step: (i.statuses.is_some() && !i.production.is_empty())
                .then(|| tickets.saturating_sub(i.drifting.len())),
            shipped: (!i.production.is_empty()).then(|| {
                rows.iter()
                    .filter(|r| {
                        let placed: Vec<usize> = r.mrs.iter().filter_map(|m| m.stage).collect();
                        !placed.is_empty() && placed.iter().all(|s| *s == i.last_stage)
                    })
                    .count()
            }),
            production: i.production.to_owned(),
            types: types(rows),
        }
    }
}

/// The due date of the milestone in scope, or of the next open one with a
/// date when every ticket shows: GitLab's, the milestones of the tracker are
/// rarely kept up to date.
fn due_line(i: &Inputs) -> Option<(String, Urgency)> {
    let date = |d: &Option<String>| {
        d.as_deref()
            .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
    };
    let closed = |title: &str| i.closed.iter().any(|m| m.title == title && m.is_closed());
    let (title, day) = match i.scope {
        Scope::Milestone(t) => {
            let (_, due) = i.milestones.iter().find(|(m, _)| m == t)?;
            if closed(t) {
                return None;
            }
            (None, date(due)?)
        }
        Scope::All => i
            .milestones
            .iter()
            .filter(|(m, _)| !closed(m))
            .find_map(|(m, d)| date(d).filter(|d| *d >= i.today).map(|d| (Some(m), d)))?,
        Scope::NoMilestone => return None,
    };
    let days = (day - i.today).num_days();
    let when = long_date(day, false);
    let (left, urgency) = match days {
        d if d < 0 => (
            tn(d.unsigned_abs(), "{n} day overdue", "{n} days overdue"),
            Urgency::Overdue,
        ),
        0 => (tl("today").to_owned(), Urgency::Soon),
        d => (
            tn(d as u64, "in {n} day", "in {n} days"),
            if d <= SOON_DAYS {
                Urgency::Soon
            } else {
                Urgency::Later
            },
        ),
    };
    let text = match title {
        Some(m) => tf(
            "next: {milestone} due {date} · {left}",
            &[("milestone", m), ("date", &when), ("left", &left)],
        ),
        None => tf("due {date} · {left}", &[("date", &when), ("left", &left)]),
    };
    Some((text, urgency))
}

/// Each status with its count: the tracker's statuses in its order, then the
/// others as they show up.
fn statuses(rows: &[Row], known: Option<&[TicketTransitionTarget]>) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = known
        .unwrap_or_default()
        .iter()
        .map(|s| (s.label.clone(), 0))
        .collect();
    for row in rows {
        let status = &row.ticket.status;
        match out.iter_mut().find(|(s, _)| s.eq_ignore_ascii_case(status)) {
            Some((_, n)) => *n += 1,
            None => out.push((status.clone(), 1)),
        }
    }
    out.retain(|(_, n)| *n > 0);
    out
}

/// The time spent and estimated by ticket type, the most spent first; past
/// [`TYPES`], the rest as "Other".
fn types(rows: &[Row]) -> Vec<(String, u32, u32)> {
    let mut out: Vec<(String, u32, u32)> = Vec::new();
    for row in rows {
        let t = &row.ticket;
        let name = t
            .tracker_type
            .clone()
            .unwrap_or_else(|| tl("No type").to_owned());
        let (spent, estimate) = (t.time_spent.unwrap_or(0), t.time_estimate.unwrap_or(0));
        match out.iter_mut().find(|(n, _, _)| *n == name) {
            Some((_, s, e)) => {
                *s += spent;
                *e += estimate;
            }
            None => out.push((name, spent, estimate)),
        }
    }
    out.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.cmp(&a.2)).then(a.0.cmp(&b.0)));
    if out.len() > TYPES {
        let rest = out.split_off(TYPES - 1);
        let (s, e) = rest
            .iter()
            .fold((0, 0), |(s, e), (_, ts, te)| (s + ts, e + te));
        out.push((tl("Other").to_owned(), s, e));
    }
    out
}

/// The band and the time card, side by side on a wide page, one under the
/// other else, as tall as each other. Returns the list a link asks for (the
/// cockpit counter's key and label).
pub(super) fn show(
    ui: &mut Ui,
    theme: &Theme,
    facts: &Facts,
) -> Option<(&'static str, &'static str)> {
    let mut clicked = None;
    let key = ui.scope_id().with("tracker_summary_height");
    let height: f32 = ui.data(|d| d.get_temp(key)).unwrap_or(0.0);
    let mut tallest: f32 = 0.0;
    if ui.available_width() >= SIDE_BY_SIDE {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            let band_width = ui.available_width() - TIME_CARD_WIDTH - 14.0;
            ui.allocate_ui_with_layout(
                Vec2::new(band_width, 0.0),
                Layout::top_down(Align::Min),
                |ui| tallest = tallest.max(band(ui, theme, facts, height, &mut clicked)),
            );
            ui.allocate_ui_with_layout(
                Vec2::new(TIME_CARD_WIDTH, 0.0),
                Layout::top_down(Align::Min),
                |ui| tallest = tallest.max(time_card(ui, theme, facts, height)),
            );
        });
    } else {
        band(ui, theme, facts, 0.0, &mut clicked);
        ui.add_space(14.0);
        time_card(ui, theme, facts, 0.0);
    }
    ui.data_mut(|d| d.insert_temp(key, tallest));
    clicked
}

/// Where the tickets stand: title and due date, counts and links, the
/// statuses' bar and its legend, and the rings. Returns its content's height.
fn band(
    ui: &mut Ui,
    theme: &Theme,
    f: &Facts,
    height: f32,
    clicked: &mut Option<(&'static str, &'static str)>,
) -> f32 {
    let mut content = 0.0;
    card_frame(ui, theme).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height(height);
        let rings = rings_of(f);
        let rings_width = rings.len() as f32 * RING_WIDTH;
        let beside = ui.available_width() - rings_width >= 300.0;
        let top = ui.cursor().top();
        ui.horizontal_top(|ui| {
            let text_width = if beside {
                ui.available_width() - rings_width - 16.0
            } else {
                ui.available_width()
            };
            ui.allocate_ui_with_layout(
                Vec2::new(text_width, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(text_width);
                    standing(ui, theme, f, clicked);
                },
            );
            if beside {
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for r in rings.iter().rev() {
                        ring(ui, theme, r);
                    }
                });
            }
        });
        if !beside && !rings.is_empty() {
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for r in &rings {
                    ring(ui, theme, r);
                }
            });
        }
        content = ui.cursor().top() - top;
    });
    content
}

/// The band's text: title and due date, counts and links, statuses.
fn standing(
    ui: &mut Ui,
    theme: &Theme,
    f: &Facts,
    clicked: &mut Option<(&'static str, &'static str)>,
) {
    ui.label(semibold(&f.title, theme.text_size + 3.0));
    if let Some((due, urgency)) = &f.due {
        let color = match urgency {
            Urgency::Later => theme.palette.text_secondary,
            Urgency::Soon => theme.tones.amber.fg,
            Urgency::Overdue => theme.tones.red.fg,
        };
        ui.add_space(2.0);
        ui.label(RichText::new(due).color(color).size(theme.text_size - 1.0))
            .tip(tl("The milestone's due date on GitLab"));
    }
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        // Wrapped lines as close as text lines, not a control's height apart.
        ui.spacing_mut().interact_size.y = 0.0;
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 2.0);
        let counts = format!(
            "{} · {}",
            tn(f.tickets as u64, "{n} ticket", "{n} tickets"),
            tn(f.mrs as u64, "{n} MR", "{n} MRs")
        );
        ui.label(muted(theme, counts).size(theme.text_size - 1.0));
        if f.orphans > 0 {
            ui.label(muted(theme, "·").size(theme.text_size - 1.0));
            let text = tn(
                f.orphans as u64,
                "{n} MR without a ticket",
                "{n} MRs without a ticket",
            );
            if ui
                .add(kit::Link::new(&text).small())
                .tip(tl("Click to list these MRs"))
                .clicked()
            {
                *clicked = Some(("No ticket", "No ticket"));
            }
        }
        if f.over > 0 {
            ui.label(muted(theme, "·").size(theme.text_size - 1.0));
            let text = tn(
                f.over as u64,
                "{n} over its estimate",
                "{n} over their estimate",
            );
            if ui
                .add(kit::Link::new(&text).small())
                .tip(tl("Click to list these MRs"))
                .clicked()
            {
                *clicked = Some(("Over estimate", "Over estimate"));
            }
        }
    });
    ui.add_space(12.0);
    let parts: Vec<(f32, Color32)> = f
        .statuses
        .iter()
        .map(|(s, n)| (*n as f32, tones::ticket_status(s, &theme.tones).fg))
        .collect();
    stacked_bar(ui, theme, &parts, 10.0, 2.0);
    ui.add_space(8.0);
    let items: Vec<(Color32, String)> = f
        .statuses
        .iter()
        .map(|(s, n)| (tones::ticket_status(s, &theme.tones).fg, format!("{s} {n}")))
        .collect();
    legend(ui, theme, &items);
}

/// The theme's color of a ring's arc.
#[derive(Debug, Clone, Copy)]
enum Hue {
    Accent,
    Green,
    Amber,
    Purple,
}

impl Hue {
    fn color(self, theme: &Theme) -> Color32 {
        match self {
            Hue::Accent => theme.palette.accent,
            Hue::Green => theme.tones.green.fg,
            Hue::Amber => theme.tones.amber.fg,
            Hue::Purple => theme.tones.purple.fg,
        }
    }
}

/// A ring: its value in the middle, its arcs (where each ends, its hue), its
/// caption.
struct Ring {
    value: String,
    arcs: Vec<(f32, Hue)>,
    caption: String,
    tip: String,
}

/// The time used, the tickets in step, the tickets on production: those known.
fn rings_of(f: &Facts) -> Vec<Ring> {
    let mut rings = Vec::new();
    if f.estimate > 0 {
        let used = f.spent as f32 / f.estimate as f32;
        rings.push(Ring {
            value: format!("{:.0}%", used * 100.0),
            arcs: vec![(used.min(1.0), Hue::Accent)],
            caption: format!(
                "{}\n{} / {}",
                tl("time used"),
                duration(f.spent),
                duration(f.estimate)
            ),
            tip: tl("Time spent on these tickets, against their estimate").to_owned(),
        });
    }
    let share = |n: usize| {
        if f.tickets == 0 {
            0.0
        } else {
            n as f32 / f.tickets as f32
        }
    };
    if let Some(n) = f.in_step {
        rings.push(Ring {
            value: format!("{n}/{}", f.tickets),
            // Green for those in step, amber for the rest.
            arcs: vec![(share(n), Hue::Green), (1.0, Hue::Amber)],
            caption: format!("{}\n{}", tl("in step"), tl("with their code")),
            tip: tl(
                "Tickets whose status agrees with their MRs; the others are listed first, in amber",
            )
            .to_owned(),
        });
    }
    if let Some(n) = f.shipped {
        rings.push(Ring {
            value: format!("{n}/{}", f.tickets),
            arcs: vec![(share(n), Hue::Purple)],
            caption: tf("on {branch}", &[("branch", &f.production)]),
            tip: tf(
                "Tickets with every MR on {branch}",
                &[("branch", &f.production)],
            ),
        });
    }
    rings
}

/// Paints a ring: a track, its arcs from the top clockwise, the value inside,
/// the caption under it.
fn ring(ui: &mut Ui, theme: &Theme, r: &Ring) {
    ui.allocate_ui_with_layout(
        Vec2::new(RING_WIDTH, 0.0),
        Layout::top_down(Align::Center),
        |ui| {
            ui.set_width(RING_WIDTH);
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(66.0), Sense::hover());
            let center = rect.center();
            let radius = 29.0;
            let width = 6.0;
            let painter = ui.painter();
            painter.circle_stroke(
                center,
                radius,
                Stroke::new(width, theme.palette.border_soft),
            );
            let mut from = 0.0;
            for (to, hue) in &r.arcs {
                let color = hue.color(theme);
                let to = to.clamp(0.0, 1.0);
                if to > from {
                    let steps = ((to - from) * 64.0).ceil().max(2.0) as usize;
                    let points = (0..=steps)
                        .map(|s| {
                            let t = from + (to - from) * s as f32 / steps as f32;
                            center + radius * Vec2::angled(-FRAC_PI_2 + TAU * t)
                        })
                        .collect();
                    painter.add(egui::Shape::line(points, Stroke::new(width, color)));
                }
                from = to;
            }
            painter.text(
                center,
                Align2::CENTER_CENTER,
                &r.value,
                fonts::semibold(theme.text_size + 1.0),
                theme.palette.text,
            );
            let caption = r.caption.replace('\n', " ");
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Image, true, format!("{} {caption}", r.value))
            });
            response.tip(&r.tip);
            ui.add_space(4.0);
            for line in r.caption.lines() {
                ui.label(muted(theme, line).size(theme.text_size - 2.0));
            }
        },
    );
}

/// Where the time went: by ticket type, the spent over the estimated.
/// Returns its content's height.
fn time_card(ui: &mut Ui, theme: &Theme, f: &Facts, height: f32) -> f32 {
    let mut content = 0.0;
    card_frame(ui, theme).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height(height);
        let top = ui.cursor().top();
        ui.label(semibold(tl("Where the time went"), theme.text_size + 1.0));
        let caption = if f.estimate > 0 {
            tf(
                "{spent} spent of {estimate}, by ticket type",
                &[
                    ("spent", &duration(f.spent)),
                    ("estimate", &duration(f.estimate)),
                ],
            )
        } else {
            tf(
                "{spent} spent, by ticket type",
                &[("spent", &duration(f.spent))],
            )
        };
        ui.label(muted(theme, caption).size(theme.text_size - 1.5));
        let most = f
            .types
            .iter()
            .map(|(_, s, e)| (*s).max(*e))
            .max()
            .unwrap_or(0)
            .max(1) as f32;
        for (name, spent, estimate) in &f.types {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(name).size(theme.text_size - 1.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let text = if *estimate > 0 {
                        format!("{} / {}", duration(*spent), duration(*estimate))
                    } else {
                        duration(*spent)
                    };
                    ui.label(muted(theme, text).size(theme.text_size - 1.5));
                });
            });
            let (track, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), Sense::hover());
            let painter = ui.painter();
            let radius = egui::CornerRadius::same(3);
            painter.rect_filled(track, radius, theme.palette.border_soft);
            let part = |share: f32| {
                let mut r = track;
                r.set_right(track.left() + track.width() * share.clamp(0.0, 1.0));
                r
            };
            let over = *estimate > 0 && spent > estimate;
            let color = if over {
                theme.tones.red.fg
            } else {
                theme.palette.accent
            };
            if *estimate > 0 {
                painter.rect_filled(
                    part(*estimate as f32 / most),
                    radius,
                    theme.palette.accent.gamma_multiply(0.3),
                );
            }
            painter.rect_filled(part(*spent as f32 / most), radius, color);
        }
        content = ui.cursor().top() - top;
    });
    content
}

/// The milestone picker: every ticket, a milestone of their MRs, or the
/// tickets with none. Segments while they fit, a menu past that. Returns the
/// scope picked.
pub(super) fn scope_picker(
    ui: &mut Ui,
    scope: &Scope,
    milestones: &[(String, Option<String>)],
    unplanned: bool,
) -> Option<Scope> {
    let mut scopes = vec![Scope::All];
    scopes.extend(milestones.iter().map(|(m, _)| Scope::Milestone(m.clone())));
    if unplanned {
        scopes.push(Scope::NoMilestone);
    }
    let names: Vec<String> = scopes
        .iter()
        .map(|s| match s {
            Scope::All => tl("All").to_owned(),
            Scope::Milestone(m) => m.clone(),
            Scope::NoMilestone => tl("No milestone").to_owned(),
        })
        .collect();
    let labels: Vec<&str> = names.iter().map(String::as_str).collect();
    let current = scopes.iter().position(|s| s == scope).unwrap_or(0);
    let picked = if scopes.len() <= 5 && segmented_width(ui, &labels) <= ui.available_width() * 0.6
    {
        let theme = Theme::get(ui.ctx());
        segmented(ui, &theme, "tracker_scope", &labels, current)
    } else {
        let mut index = current;
        let width = super::super::widgets::select_width(ui, &labels, 140.0);
        kit::Select::new(&mut index, &labels)
            .name(tl("Milestone"))
            .width(width)
            .id_salt("tracker_scope")
            .show(ui)
            .changed()
            .then_some(index)
    };
    picked.and_then(|i| scopes.get(i).cloned())
}
