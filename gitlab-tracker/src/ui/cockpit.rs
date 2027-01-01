use crate::app::App;
use crate::i18n::{tf, tl};
#[cfg(feature = "stats")]
use crate::merged_range::Period;
use chrono::Utc;
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Wrap},
    Frame,
};
use summary::{release_key, release_summaries, DashboardSummary, ReleaseSummary};

mod summary;

fn release_lines(app: &App, releases: &[ReleaseSummary]) -> Vec<CockpitRow> {
    let today = Utc::now().date_naive();
    let mut lines = Vec::new();

    for release in releases {
        let at_risk = release.is_at_risk(today, &app.config.cockpit_thresholds);
        let title_color = if at_risk {
            app.theme.accent_red
        } else {
            app.theme.accent_cyan
        };
        let due_label = release
            .due_date
            .map(|due_date| {
                let days_left = (due_date - today).num_days();
                if days_left < 0 {
                    format!("D+{}", days_left.abs())
                } else {
                    format!("D-{}", days_left)
                }
            })
            .unwrap_or_else(|| tl("no due date").to_string());
        lines.push(CockpitRow::Heading {
            text: format!("{} ({})", release.title, due_label),
            color: title_color,
            alert: at_risk,
        });
        let title = &release.title;
        lines.push(release_metric_line(
            title,
            "Merged",
            release.merged,
            app.theme.accent_green,
        ));
        lines.push(release_metric_line(
            title,
            "WIP",
            release.in_progress,
            app.theme.fg,
        ));
        lines.push(release_metric_line(
            title,
            "Blocked",
            release.blocked,
            alert_color(release.blocked, app),
        ));
        lines.push(release_metric_line(
            title,
            "Review",
            release.waiting_review,
            warning_color(release.waiting_review, app),
        ));
    }

    if lines.is_empty() {
        lines.push(cockpit_metric_optional(
            "Releases",
            Some(tl("n/a").to_string()),
            app.theme.muted_inactive,
        ));
    }

    lines
}

/// One line of a cockpit card.
#[derive(Debug, Clone)]
pub enum CockpitRow {
    /// A release title; `alert` marks one at risk.
    Heading {
        text: String,
        color: Color,
        alert: bool,
    },
    /// A counter: `nested` ones belong to the heading above them. `key` names
    /// the MRs it counts in [`metric_members`] (`None`: not a count of the listed
    /// MRs, like an average or the stats' history).
    Metric {
        label: String,
        value: String,
        color: Color,
        nested: bool,
        #[cfg_attr(not(feature = "gui"), allow(dead_code))]
        key: Option<String>,
        /// A count of the stats' history: the MRs it lists in the window.
        #[cfg_attr(not(feature = "gui"), allow(dead_code))]
        history: Option<History>,
    },
}

/// What a count of the stats' history counts: the window lists the tracked
/// MRs among them (the others are not tracked: the count can be higher).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(all(feature = "gui", feature = "stats")), allow(dead_code))]
pub enum History {
    /// Merged, over the days of a period (`None`: ever).
    Merged(Option<crate::merged_range::Period>),
    Closed,
}

impl CockpitRow {
    pub fn to_line(&self, app: &App) -> Line<'static> {
        match self {
            CockpitRow::Heading { text, color, alert } => {
                let prefix = if *alert { "⚠ " } else { "  " };
                Line::from(vec![
                    Span::styled(prefix.to_string(), Style::default().fg(*color)),
                    Span::styled(
                        text.clone(),
                        Style::default().fg(*color).add_modifier(Modifier::BOLD),
                    ),
                ])
            }
            CockpitRow::Metric {
                label,
                value,
                color,
                nested,
                ..
            } => {
                let label = if *nested {
                    format!("    {label:<8}")
                } else {
                    format!("  {label:<18}")
                };
                Line::from(vec![
                    Span::styled(label, Style::default().fg(app.theme.fg)),
                    Span::styled(
                        value.clone(),
                        Style::default().fg(*color).add_modifier(Modifier::BOLD),
                    ),
                ])
            }
        }
    }
}

/// The cockpit's cards in display order, as (title, rows). Shared by the terminal
/// layout below and the desktop window.
pub fn cockpit_cards(app: &App) -> Vec<(&'static str, Vec<CockpitRow>)> {
    let summary = DashboardSummary::from_app(app);
    let releases = release_summaries(app);
    let mut cards = Vec::with_capacity(5);
    #[cfg(feature = "stats")]
    if let Some(flow_summary) = DashboardSummary::flow_from_stats_report(app, &summary) {
        cards.push((tl("Flow"), flow_lines(flow_summary, app)));
    }
    cards.push((tl("Attention"), attention_lines(summary, app)));
    cards.push((tl("Delivery Health"), delivery_health_lines(summary, app)));
    cards.push((tl("Quality / Scope"), quality_scope_lines(summary, app)));
    cards.push((tl("Releases"), release_lines(app, &releases)));
    cards
}

/// The ids of the listed MRs behind each counter of [`cockpit_cards`], by the
/// counter's `key`.
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub fn metric_members(app: &App) -> std::collections::HashMap<String, Vec<String>> {
    summary::metric_members(app)
}

/// A release of the cockpit, for the window's progress bars.
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
#[derive(Debug, Clone)]
pub struct ReleaseView {
    pub title: String,
    /// Days until the due date, negative once past.
    pub days_left: Option<i64>,
    pub at_risk: bool,
    pub merged: usize,
    pub in_progress: usize,
    pub blocked: usize,
    pub waiting_review: usize,
}

#[cfg_attr(not(feature = "gui"), allow(dead_code))]
impl ReleaseView {
    /// Its MRs still to merge.
    pub fn remaining(&self) -> usize {
        self.in_progress + self.blocked + self.waiting_review
    }
}

/// The cockpit's headline figures, for the window's tiles.
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
#[derive(Debug, Clone)]
pub struct Headline {
    pub open: usize,
    pub blocked: usize,
    pub awaiting_my_review: usize,
    pub oldest_review_wait_days: Option<i64>,
    pub oldest_open_days: Option<i64>,
    pub old_open_warning_days: i64,
    pub old_open_alert_days: i64,
    /// Days after which a review waits for too long (`review_reminder_hours`).
    pub review_reminder_days: f64,
    pub releases: Vec<ReleaseView>,
}

#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub fn headline(app: &App) -> Headline {
    let summary = DashboardSummary::from_app(app);
    let today = Utc::now().date_naive();
    let thresholds = &app.config.cockpit_thresholds;
    let releases = release_summaries(app)
        .into_iter()
        .map(|r| ReleaseView {
            at_risk: r.is_at_risk(today, thresholds),
            days_left: r.due_date.map(|due| (due - today).num_days()),
            title: r.title,
            merged: r.merged,
            in_progress: r.in_progress,
            blocked: r.blocked,
            waiting_review: r.waiting_review,
        })
        .collect();
    Headline {
        open: summary.open,
        blocked: summary.total_blocked(),
        awaiting_my_review: summary.awaiting_my_review,
        oldest_review_wait_days: summary.oldest_review_wait_days,
        oldest_open_days: summary.oldest_open_days,
        old_open_warning_days: thresholds.old_open_warning_days,
        old_open_alert_days: thresholds.old_open_alert_days,
        review_reminder_days: app.config.review_reminder_hours.max(1) as f64 / 24.0,
        releases,
    }
}

/// The key of a release's row in [`metric_members`].
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub fn release_metric_key(release: &str, bucket: &str) -> String {
    release_key(release, bucket)
}

pub fn render_cockpit(f: &mut Frame, app: &App, area: Rect) {
    let cards = cockpit_cards(app);
    let share = 100 / cards.len().max(1) as u16;
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints(vec![Constraint::Percentage(share); cards.len()])
        .split(area);
    for ((title, rows), column) in cards.into_iter().zip(columns.iter()) {
        let lines = rows.iter().map(|row| row.to_line(app)).collect();
        f.render_widget(cockpit_block(format!(" {title} "), lines), *column);
    }
}

fn cockpit_block(title: String, lines: Vec<Line<'static>>) -> Paragraph<'static> {
    Paragraph::new(lines)
        .block(Block::default().borders(Borders::ALL).title(title))
        .wrap(Wrap { trim: false })
}

#[cfg(feature = "stats")]
fn flow_lines(summary: DashboardSummary, app: &App) -> Vec<CockpitRow> {
    vec![
        cockpit_metric("Open", summary.open, app.theme.fg),
        cockpit_metric("Mergeable", summary.mergeable, app.theme.accent_green),
        cockpit_metric("Draft", summary.draft, app.theme.muted_dim),
        // From the stats' history, not the listed MRs: nothing to list.
        history_metric(
            "Merged",
            summary.merged,
            app.theme.accent_cyan,
            History::Merged(None),
        ),
        history_metric(
            "Closed",
            summary.closed,
            app.theme.muted_dim,
            History::Closed,
        ),
        history_metric(
            "Merged today",
            summary.merged_today,
            app.theme.accent_green,
            History::Merged(Some(Period::Today)),
        ),
        history_metric(
            "Merged this week",
            summary.merged_this_week,
            app.theme.accent_green,
            History::Merged(Some(Period::ThisWeek)),
        ),
        history_metric(
            "Merged this month",
            summary.merged_this_month,
            app.theme.accent_green,
            History::Merged(Some(Period::ThisMonth)),
        ),
        history_metric(
            "Merged last 7 d",
            summary.merged_last_7_days,
            app.theme.accent_green,
            History::Merged(Some(Period::Last7Days)),
        ),
        history_metric(
            "Merged last 30 d",
            summary.merged_last_30_days,
            app.theme.accent_green,
            History::Merged(Some(Period::Last30Days)),
        ),
    ]
}

fn attention_lines(summary: DashboardSummary, app: &App) -> Vec<CockpitRow> {
    let total_blocked = summary.total_blocked();

    vec![
        cockpit_metric("Blocked", total_blocked, alert_color(total_blocked, app)),
        cockpit_metric(
            "Conflicts",
            summary.conflicts,
            alert_color(summary.conflicts, app),
        ),
        cockpit_metric(
            "Needs rebase",
            summary.needs_rebase,
            warning_color(summary.needs_rebase, app),
        ),
        cockpit_metric(
            "CI failing",
            summary.ci_failing,
            alert_color(summary.ci_failing, app),
        ),
        cockpit_metric(
            "Discussions",
            summary.discussions,
            warning_color(summary.discussions, app),
        ),
        cockpit_metric(
            "Changes req.",
            summary.requested_changes,
            alert_color(summary.requested_changes, app),
        ),
        cockpit_metric(
            "Needs review",
            summary.needs_review,
            warning_color(summary.needs_review, app),
        ),
        cockpit_metric_optional_dynamic(
            "To review (me)",
            tl("To review (me)").to_string(),
            // Count, then the age of the oldest request (short: narrow column).
            Some(match summary.oldest_review_wait_days {
                Some(0) if summary.awaiting_my_review > 0 => {
                    let day = tf("{n} d", &[("n", "1")]);
                    format!("{} (<{day})", summary.awaiting_my_review)
                }
                Some(days) if summary.awaiting_my_review > 0 => {
                    let days = tf("{n} d", &[("n", &days.to_string())]);
                    format!("{} ({days})", summary.awaiting_my_review)
                }
                _ => summary.awaiting_my_review.to_string(),
            }),
            app.theme.accent_yellow,
        ),
        cockpit_metric(
            "No reviewer",
            summary.no_reviewer,
            warning_color(summary.no_reviewer, app),
        ),
        cockpit_metric(
            "No assignee",
            summary.no_assignee,
            warning_color(summary.no_assignee, app),
        ),
        cockpit_metric("Flagged", summary.flagged, app.theme.accent_yellow),
    ]
}

fn delivery_health_lines(summary: DashboardSummary, app: &App) -> Vec<CockpitRow> {
    let thresholds = &app.config.cockpit_thresholds;
    let mut lines = vec![
        cockpit_metric_dynamic(
            "Stale",
            tf(
                "Stale > {n} d",
                &[("n", &thresholds.stale_days.to_string())],
            ),
            summary.stale_7_days,
            warning_color(summary.stale_7_days, app),
        ),
        cockpit_metric_optional(
            "Oldest open",
            summary
                .oldest_open_days
                .map(|days| tf("{n} d", &[("n", &days.to_string())])),
            summary
                .oldest_open_days
                .map_or(app.theme.muted_inactive, |days| {
                    if days >= thresholds.old_open_alert_days {
                        app.theme.accent_red
                    } else if days >= thresholds.old_open_warning_days {
                        app.theme.accent_yellow
                    } else {
                        app.theme.accent_green
                    }
                }),
        ),
        cockpit_metric(
            "No milestone",
            summary.no_milestone,
            warning_color(summary.no_milestone, app),
        ),
        cockpit_metric_dynamic(
            "Due soon",
            tf(
                "Due next {n} d",
                &[("n", &thresholds.due_soon_days.to_string())],
            ),
            summary.due_this_week,
            warning_color(summary.due_this_week, app),
        ),
        cockpit_metric(
            "Overdue",
            summary.overdue,
            alert_color(summary.overdue, app),
        ),
        cockpit_metric(
            "Behind target",
            summary.behind_target,
            warning_color(summary.behind_target, app),
        ),
        cockpit_metric(
            "Hot threads",
            summary.hot_threads,
            warning_color(summary.hot_threads, app),
        ),
    ];

    if app.tracker.is_some() {
        lines.push(cockpit_metric(
            "With ticket",
            summary.with_ticket,
            app.theme.accent_cyan,
        ));
        lines.push(cockpit_metric(
            "No ticket",
            summary.no_ticket,
            warning_color(summary.no_ticket, app),
        ));
        lines.push(cockpit_metric(
            "Over estimate",
            summary.over_estimate,
            alert_color(summary.over_estimate, app),
        ));
    } else {
        lines.push(cockpit_metric_optional(
            "Tracker",
            Some(tl("n/a").to_string()),
            app.theme.muted_inactive,
        ));
    }

    lines
}

fn quality_scope_lines(summary: DashboardSummary, app: &App) -> Vec<CockpitRow> {
    vec![
        cockpit_metric(
            "Complex",
            summary.complex,
            warning_color(summary.complex, app),
        ),
        cockpit_metric_optional(
            "Avg diff lines",
            summary.avg_diff_lines().map(|lines| lines.to_string()),
            app.theme.accent_cyan,
        ),
        cockpit_metric(
            "Large diff",
            summary.large_diff,
            warning_color(summary.large_diff, app),
        ),
        cockpit_metric(
            "Many commits",
            summary.many_commits,
            warning_color(summary.many_commits, app),
        ),
        cockpit_metric(
            "Many files",
            summary.many_files,
            warning_color(summary.many_files, app),
        ),
        cockpit_metric(
            "No diff stats",
            summary.no_diff_stats,
            warning_color(summary.no_diff_stats, app),
        ),
        cockpit_metric(
            "Pipeline unknown",
            summary.pipeline_unknown,
            warning_color(summary.pipeline_unknown, app),
        ),
        cockpit_metric(
            "CI skipped",
            summary.ci_skipped,
            warning_color(summary.ci_skipped, app),
        ),
        cockpit_metric(
            "Recently updated",
            summary.recently_updated,
            app.theme.accent_green,
        ),
    ]
}

/// A count of the listed MRs, keyed by its English label.
fn cockpit_metric(label: &'static str, value: usize, color: Color) -> CockpitRow {
    cockpit_metric_optional_dynamic(label, tl(label).to_string(), Some(value.to_string()), color)
}

#[cfg(feature = "stats")]
fn history_metric(label: &'static str, value: usize, color: Color, history: History) -> CockpitRow {
    let mut row = cockpit_metric_optional(label, Some(value.to_string()), color);
    if let CockpitRow::Metric { history: h, .. } = &mut row {
        *h = Some(history);
    }
    row
}

fn cockpit_metric_dynamic(
    key: &'static str,
    label: String,
    value: usize,
    color: Color,
) -> CockpitRow {
    cockpit_metric_optional_dynamic(key, label, Some(value.to_string()), color)
}

fn release_metric_line(
    release: &str,
    bucket: &'static str,
    value: usize,
    color: Color,
) -> CockpitRow {
    CockpitRow::Metric {
        label: tl(bucket).to_string(),
        value: value.to_string(),
        color,
        nested: true,
        key: Some(release_key(release, bucket)),
        history: None,
    }
}

/// A figure that is not a count of the listed MRs (an age, an average, n/a).
fn cockpit_metric_optional(label: &'static str, value: Option<String>, color: Color) -> CockpitRow {
    CockpitRow::Metric {
        label: tl(label).to_string(),
        value: value.unwrap_or_else(|| "—".to_string()),
        color,
        nested: false,
        key: None,
        history: None,
    }
}

fn cockpit_metric_optional_dynamic(
    key: &'static str,
    label: String,
    value: Option<String>,
    color: Color,
) -> CockpitRow {
    CockpitRow::Metric {
        label,
        value: value.unwrap_or_else(|| "—".to_string()),
        color,
        nested: false,
        key: Some(key.to_string()),
        history: None,
    }
}

fn alert_color(value: usize, app: &App) -> Color {
    if value > 0 {
        app.theme.accent_red
    } else {
        app.theme.muted_inactive
    }
}

fn warning_color(value: usize, app: &App) -> Color {
    if value > 0 {
        app.theme.accent_yellow
    } else {
        app.theme.muted_inactive
    }
}
