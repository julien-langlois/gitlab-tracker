use crate::app::App;
use crate::config::CockpitThresholds;
use crate::models::{GitlabMrState, MergeabilityStatus, PipelineState, TrackedMr};
use crate::utils::{awaiting_review_by, matches_gitlab_username, review_waiting_since};
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, TimeZone, Utc};
use std::collections::BTreeMap;

const MERGED_LAST_7_DAYS_WINDOW: i64 = 7;
const MERGED_LAST_30_DAYS_WINDOW: i64 = 30;

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct DashboardSummary {
    pub(super) open: usize,
    pub(super) merged: usize,
    pub(super) closed: usize,
    pub(super) mergeable: usize,
    pub(super) draft: usize,
    pub(super) merged_today: usize,
    pub(super) merged_this_week: usize,
    pub(super) merged_this_month: usize,
    pub(super) merged_last_7_days: usize,
    pub(super) merged_last_30_days: usize,
    pub(super) conflicts: usize,
    pub(super) needs_rebase: usize,
    pub(super) ci_failing: usize,
    pub(super) ci_running: usize,
    pub(super) discussions: usize,
    pub(super) requested_changes: usize,
    pub(super) needs_review: usize,
    pub(super) assigned_to_me: usize,
    /// Reviews waiting for me (open, not draft, not approved by me yet).
    pub(super) awaiting_my_review: usize,
    /// Age in days of the oldest of those review requests.
    pub(super) oldest_review_wait_days: Option<i64>,
    pub(super) no_reviewer: usize,
    pub(super) no_assignee: usize,
    pub(super) flagged: usize,
    pub(super) stale_7_days: usize,
    pub(super) oldest_open_days: Option<i64>,
    pub(super) no_milestone: usize,
    pub(super) due_this_week: usize,
    pub(super) overdue: usize,
    pub(super) behind_target: usize,
    pub(super) hot_threads: usize,
    pub(super) with_ticket: usize,
    pub(super) no_ticket: usize,
    pub(super) over_estimate: usize,
    pub(super) complex: usize,
    pub(super) large_diff: usize,
    pub(super) many_commits: usize,
    pub(super) many_files: usize,
    pub(super) no_diff_stats: usize,
    diff_stats_count: usize,
    total_diff_lines: u64,
    avg_diff_lines_from_stats: Option<u64>,
    pub(super) pipeline_unknown: usize,
    pub(super) ci_skipped: usize,
    pub(super) recently_updated: usize,
}

#[derive(Debug, Default)]
pub(super) struct ReleaseSummary {
    pub(super) title: String,
    pub(super) due_date: Option<NaiveDate>,
    pub(super) merged: usize,
    pub(super) in_progress: usize,
    pub(super) blocked: usize,
    pub(super) waiting_review: usize,
}

impl ReleaseSummary {
    fn remaining(&self) -> usize {
        self.in_progress + self.blocked + self.waiting_review
    }

    pub(super) fn is_at_risk(&self, today: NaiveDate, thresholds: &CockpitThresholds) -> bool {
        let Some(due_date) = self.due_date else {
            return false;
        };

        let days_left = (due_date - today).num_days();
        self.remaining() > 0
            && (days_left < 0
                || (days_left <= thresholds.release_urgent_days
                    && self.remaining() >= thresholds.release_urgent_remaining)
                || (days_left <= thresholds.release_soon_days
                    && self.remaining() >= thresholds.release_soon_remaining))
    }
}

impl DashboardSummary {
    pub(super) fn from_app(app: &App) -> Self {
        Self::from_mrs(app, app.visible_mrs())
    }

    /// Flow counters. Merges and closes come from the stats snapshots over the
    /// whole retained history (not the window selected in the overlay), so they
    /// outlive the tracked list. What is open right now — "Open", "Mergeable",
    /// "Draft" — comes from `live` (the tracked MRs): snapshots know nothing about
    /// mergeability, and an MR no longer tracked would stay "open" in them forever.
    #[cfg(feature = "stats")]
    pub(super) fn flow_from_stats_report(app: &App, live: &Self) -> Option<Self> {
        let stats = app.stats_view.cockpit.as_ref()?;
        let mut summary = Self {
            open: live.open,
            merged: stats.merged_count,
            closed: stats.closed_count,
            mergeable: live.mergeable,
            draft: live.draft,
            merged_today: stats.merged_today,
            merged_this_week: stats.merged_this_week,
            merged_this_month: stats.merged_this_month,
            merged_last_7_days: stats.merged_last_7_days,
            merged_last_30_days: stats.merged_last_30_days,
            avg_diff_lines_from_stats: (stats.avg_diff_size > 0.0)
                .then(|| stats.avg_diff_size.round() as u64),
            ..Self::default()
        };

        if let Some(oldest_open_age) = stats.open_mr_ages_days.last() {
            summary.oldest_open_days = Some(oldest_open_age.floor() as i64);
        }

        Some(summary)
    }

    /// The counters over `mrs`. Over a single MR, each counter is 0 or 1: which
    /// counters it is part of (see [`metric_members`]).
    fn from_mrs<'a>(app: &App, mrs: impl Iterator<Item = &'a TrackedMr>) -> Self {
        let mut summary = Self::default();
        // Local time: "today", "this week" and "overdue" follow the user's calendar,
        // not UTC (a merge at 23:30 UTC is tomorrow in UTC+2).
        let now = Local::now();
        let today = now.date_naive();
        let current_iso_week = now.iso_week();
        let current_year = now.year();
        let current_month = now.month();
        let username = app.config.gitlab_username.as_deref();
        let tracker_enabled = app.tracker.is_some();
        let thresholds = &app.config.cockpit_thresholds;

        for mr in mrs {
            match mr.state {
                GitlabMrState::Opened => summary.open += 1,
                GitlabMrState::Merged => {
                    summary.merged += 1;
                    if let Some(merged_at) = parse_gitlab_datetime(mr.merged_at.as_deref(), &Local)
                    {
                        if merged_at.date_naive() == today {
                            summary.merged_today += 1;
                        }
                        if merged_at.iso_week() == current_iso_week {
                            summary.merged_this_week += 1;
                        }
                        if merged_at.year() == current_year && merged_at.month() == current_month {
                            summary.merged_this_month += 1;
                        }
                        // Whole days, today included, as "Merged between" lists them.
                        let days_ago = (today - merged_at.date_naive()).num_days();
                        if (0..MERGED_LAST_7_DAYS_WINDOW).contains(&days_ago) {
                            summary.merged_last_7_days += 1;
                        }
                        if (0..MERGED_LAST_30_DAYS_WINDOW).contains(&days_ago) {
                            summary.merged_last_30_days += 1;
                        }
                    }
                }
                GitlabMrState::Closed => summary.closed += 1,
            }

            if mr.flagged {
                summary.flagged += 1;
            }
            if mr.recently_updated {
                summary.recently_updated += 1;
            }

            if tracker_enabled {
                if let Some(ticket) = &mr.linked_ticket {
                    summary.with_ticket += 1;
                    if is_over_estimate(ticket.time_estimate, ticket.time_spent) {
                        summary.over_estimate += 1;
                    }
                } else {
                    summary.no_ticket += 1;
                }
            }

            if mr.state != GitlabMrState::Opened {
                continue;
            }

            match mr.mergeability {
                MergeabilityStatus::Mergeable => summary.mergeable += 1,
                MergeabilityStatus::Draft => summary.draft += 1,
                MergeabilityStatus::Conflict => summary.conflicts += 1,
                MergeabilityStatus::NeedsRebase => summary.needs_rebase += 1,
                MergeabilityStatus::DiscussionsNotResolved => summary.discussions += 1,
                MergeabilityStatus::RequestedChanges => summary.requested_changes += 1,
                MergeabilityStatus::CiStillRunning => summary.ci_running += 1,
                MergeabilityStatus::NotApproved => summary.needs_review += 1,
                _ => {}
            }

            match mr.pipelines.first().map(|pipeline| &pipeline.status) {
                Some(PipelineState::Failed) => summary.ci_failing += 1,
                Some(PipelineState::Skipped) => summary.ci_skipped += 1,
                None => summary.pipeline_unknown += 1,
                _ => {}
            }

            if mr.reviewers.is_empty() {
                summary.no_reviewer += 1;
            }
            if mr.assignee.is_none() {
                summary.no_assignee += 1;
            }

            if let Some(username) = username {
                if mr
                    .assignee
                    .as_deref()
                    .is_some_and(|assignee| matches_gitlab_username(assignee, username))
                {
                    summary.assigned_to_me += 1;
                }
                if awaiting_review_by(
                    mr.state,
                    mr.mergeability,
                    &mr.reviewers,
                    &mr.approved_by,
                    username,
                ) {
                    summary.awaiting_my_review += 1;
                    let waited = review_waiting_since(
                        mr.review.as_ref(),
                        mr.created_at.as_deref(),
                        username,
                    )
                    .map(|since| {
                        let now = chrono::Utc::now();
                        let off = app.days_off.off(&[username], since, now);
                        ((now - since).num_minutes() as f64 / 1440.0 - off).max(0.0) as i64
                    });
                    summary.oldest_review_wait_days = summary.oldest_review_wait_days.max(waited);
                }
            }

            if parse_gitlab_datetime(mr.updated_at.as_deref(), &Local)
                .is_some_and(|updated_at| updated_at < now - Duration::days(thresholds.stale_days))
            {
                summary.stale_7_days += 1;
            }

            if let Some(created_at) = parse_gitlab_datetime(mr.created_at.as_deref(), &Local) {
                let age_days = (now - created_at).num_days().max(0);
                summary.oldest_open_days = Some(
                    summary
                        .oldest_open_days
                        .map_or(age_days, |oldest| oldest.max(age_days)),
                );
            }

            if let Some(stats) = &mr.diff_stats {
                let diff_lines = u64::from(stats.additions + stats.deletions);
                summary.diff_stats_count += 1;
                summary.total_diff_lines += diff_lines;

                if stats.difficulty(&app.config.complexity_profile) >= thresholds.complex_score {
                    summary.complex += 1;
                }
                if diff_lines >= u64::from(app.config.complexity_profile.hard_threshold) {
                    summary.large_diff += 1;
                }
                if stats.commits_count >= thresholds.many_commits {
                    summary.many_commits += 1;
                }
                if stats.files_changed >= thresholds.many_files {
                    summary.many_files += 1;
                }
                if stats.commits_behind.is_some_and(|behind| behind > 0) {
                    summary.behind_target += 1;
                }
            } else {
                summary.no_diff_stats += 1;
            }

            if mr.milestone.is_none() {
                summary.no_milestone += 1;
            }
            if let Some(due_date) = parse_gitlab_date(mr.milestone_due_date.as_deref()) {
                if due_date < today {
                    summary.overdue += 1;
                } else if due_date <= today + Duration::days(thresholds.due_soon_days) {
                    summary.due_this_week += 1;
                }
            }

            if mr.user_notes_count >= thresholds.hot_threads {
                summary.hot_threads += 1;
            }
        }

        summary
    }

    pub(super) fn total_blocked(self) -> usize {
        self.conflicts
            + self.needs_rebase
            + self.ci_failing
            + self.discussions
            + self.requested_changes
    }

    pub(super) fn avg_diff_lines(self) -> Option<u64> {
        if self.avg_diff_lines_from_stats.is_some() {
            return self.avg_diff_lines_from_stats;
        }

        if self.diff_stats_count == 0 {
            None
        } else {
            Some(self.total_diff_lines / self.diff_stats_count as u64)
        }
    }
}

impl DashboardSummary {
    /// The counters of the MRs listed, by key (the English label of the cockpit
    /// row; see [`super::metric_members`]).
    pub(super) fn counters(self) -> [(&'static str, usize); 31] {
        [
            ("Open", self.open),
            ("Mergeable", self.mergeable),
            ("Draft", self.draft),
            ("Blocked", self.total_blocked()),
            ("Conflicts", self.conflicts),
            ("Needs rebase", self.needs_rebase),
            ("CI failing", self.ci_failing),
            ("Discussions", self.discussions),
            ("Changes req.", self.requested_changes),
            ("Needs review", self.needs_review),
            ("To review (me)", self.awaiting_my_review),
            ("No reviewer", self.no_reviewer),
            ("No assignee", self.no_assignee),
            ("Flagged", self.flagged),
            ("Stale", self.stale_7_days),
            ("No milestone", self.no_milestone),
            ("Due soon", self.due_this_week),
            ("Overdue", self.overdue),
            ("Behind target", self.behind_target),
            ("Hot threads", self.hot_threads),
            ("With ticket", self.with_ticket),
            ("No ticket", self.no_ticket),
            ("Over estimate", self.over_estimate),
            ("Complex", self.complex),
            ("Large diff", self.large_diff),
            ("Many commits", self.many_commits),
            ("Many files", self.many_files),
            ("No diff stats", self.no_diff_stats),
            ("Pipeline unknown", self.pipeline_unknown),
            ("CI skipped", self.ci_skipped),
            ("Recently updated", self.recently_updated),
        ]
    }
}

/// The ids of the listed MRs behind each cockpit counter, by key: the live
/// counters, and `release:<milestone>:<bucket>` for the release rows.
pub(super) fn metric_members(app: &App) -> std::collections::HashMap<String, Vec<String>> {
    let mut members = std::collections::HashMap::<String, Vec<String>>::new();
    for mr in app.visible_mrs() {
        let one = DashboardSummary::from_mrs(app, std::iter::once(mr));
        for (key, count) in one.counters() {
            if count > 0 {
                members
                    .entry(key.to_string())
                    .or_default()
                    .push(mr.id.clone());
            }
        }
        if let (Some(milestone), Some(bucket)) = (mr.milestone.as_deref(), release_bucket(mr)) {
            members
                .entry(release_key(milestone, bucket))
                .or_default()
                .push(mr.id.clone());
        }
    }
    members
}

/// The key of a release row: `bucket` is one of "Merged", "WIP", "Blocked", "Review".
pub(super) fn release_key(milestone: &str, bucket: &str) -> String {
    format!("release:{milestone}:{bucket}")
}

/// Where an MR counts in its release: merged, in progress, blocked or waiting
/// for a review (closed ones do not count).
fn release_bucket(mr: &TrackedMr) -> Option<&'static str> {
    match mr.state {
        GitlabMrState::Merged => Some("Merged"),
        GitlabMrState::Opened => Some(match mr.mergeability {
            MergeabilityStatus::Conflict | MergeabilityStatus::NeedsRebase => "Blocked",
            MergeabilityStatus::NotApproved | MergeabilityStatus::RequestedChanges => "Review",
            _ => "WIP",
        }),
        GitlabMrState::Closed => None,
    }
}

pub(super) fn release_summaries(app: &App) -> Vec<ReleaseSummary> {
    let today = Local::now().date_naive();
    let mut releases = BTreeMap::<String, ReleaseSummary>::new();

    // Current dashboard data is the baseline source for release health. Stats, when
    // compiled and loaded, only enrich historical completion counters below.
    for mr in app.visible_mrs() {
        let Some(milestone) = mr.milestone.as_deref() else {
            continue;
        };

        let entry = releases
            .entry(milestone.to_string())
            .or_insert_with(|| ReleaseSummary {
                title: milestone.to_string(),
                due_date: parse_gitlab_date(mr.milestone_due_date.as_deref()),
                ..ReleaseSummary::default()
            });

        if entry.due_date.is_none() {
            entry.due_date = parse_gitlab_date(mr.milestone_due_date.as_deref());
        }

        match release_bucket(mr) {
            Some("Merged") => entry.merged += 1,
            Some("Blocked") => entry.blocked += 1,
            Some("Review") => entry.waiting_review += 1,
            Some(_) => entry.in_progress += 1,
            None => {}
        }
    }

    enrich_release_summaries_with_stats(app, &mut releases);

    let mut releases: Vec<ReleaseSummary> = releases.into_values().collect();
    releases.sort_by_key(|release| {
        release
            .due_date
            .map(|due_date| ((due_date - today).num_days().abs(), due_date))
            .unwrap_or((i64::MAX, NaiveDate::MAX))
    });
    releases.truncate(app.config.cockpit_thresholds.max_release_summaries);
    releases
}

#[cfg(feature = "stats")]
fn enrich_release_summaries_with_stats(app: &App, releases: &mut BTreeMap<String, ReleaseSummary>) {
    let Some(stats) = app.stats_view.cockpit.as_ref() else {
        return;
    };

    // Historical completion data belongs to the stats crate: it is persisted and
    // deduplicated by gitlab_tracker_stats::aggregator::aggregate instead of being
    // inferred from the currently visible MR list.
    for (milestone, merged) in &stats.throughput_by_milestone {
        let milestone = milestone.trim();
        // Stats rows recorded before sentinels were stored as NULL may still say "None".
        if milestone.is_empty() || milestone == "None" {
            continue;
        }

        let entry = releases
            .entry(milestone.to_string())
            .or_insert_with(|| ReleaseSummary {
                title: milestone.to_string(),
                ..ReleaseSummary::default()
            });
        entry.merged = *merged as usize;
    }
}

#[cfg(not(feature = "stats"))]
fn enrich_release_summaries_with_stats(
    _app: &App,
    _releases: &mut BTreeMap<String, ReleaseSummary>,
) {
}

fn is_over_estimate(estimate: Option<u32>, spent: Option<u32>) -> bool {
    matches!((estimate, spent), (Some(estimate), Some(spent)) if estimate > 0 && spent > estimate)
}

/// Parses a GitLab (UTC) timestamp and converts it to `tz`, so calendar comparisons
/// (same day, same week) happen in the user's time zone.
fn parse_gitlab_datetime<Tz: TimeZone>(value: Option<&str>, tz: &Tz) -> Option<DateTime<Tz>> {
    Some(value?.parse::<DateTime<Utc>>().ok()?.with_timezone(tz))
}

fn parse_gitlab_date(value: Option<&str>) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(value?, "%Y-%m-%d").ok()
}

#[cfg(test)]
mod tests {

    #[test]
    fn gitlab_datetime_is_bucketed_in_local_day() {
        let paris_summer = chrono::FixedOffset::east_opt(2 * 3600).unwrap();
        let merged = parse_gitlab_datetime(Some("2024-06-01T23:30:00.000Z"), &paris_summer)
            .expect("valid GitLab timestamp");
        assert_eq!(
            merged.date_naive(),
            NaiveDate::from_ymd_opt(2024, 6, 2).unwrap()
        );
        assert!(parse_gitlab_datetime(Some("garbage"), &paris_summer).is_none());
    }

    use super::*;

    #[cfg(feature = "stats")]
    #[tokio::test]
    async fn flow_takes_mergeable_and_draft_from_the_tracked_mrs() {
        use gitlab_tracker_stats::{aggregator::aggregate, QueryFilter, SqliteStatsDb};

        let mut app = crate::app::tests::test_app();
        for (id, mergeability) in [
            ("1", MergeabilityStatus::Mergeable),
            ("2", MergeabilityStatus::Draft),
            ("3", MergeabilityStatus::Draft),
        ] {
            let mut mr = crate::models::TrackedMr::placeholder(id.into(), id.into(), None);
            mr.data.state = GitlabMrState::Opened;
            mr.mergeability = mergeability;
            app.mrs.push(mr);
        }
        let live = DashboardSummary::from_app(&app);
        assert!(DashboardSummary::flow_from_stats_report(&app, &live).is_none());

        // Empty stats: none of their figures can provide the live counters.
        let db = SqliteStatsDb::open(":memory:").await.unwrap();
        app.stats_view.cockpit = Some(aggregate(&db, &QueryFilter::default()).await.unwrap());
        let flow = DashboardSummary::flow_from_stats_report(&app, &live).unwrap();
        assert_eq!((flow.open, flow.mergeable, flow.draft), (3, 1, 2));
    }

    #[test]
    fn release_summary_is_not_at_risk_without_due_date() {
        let release = ReleaseSummary {
            due_date: None,
            in_progress: 5,
            blocked: 2,
            waiting_review: 1,
            ..ReleaseSummary::default()
        };

        let today = NaiveDate::from_ymd_opt(2024, 6, 1).expect("valid test date");
        let thresholds = CockpitThresholds::default();

        assert!(!release.is_at_risk(today, &thresholds));
    }

    #[test]
    fn release_summary_is_at_risk_when_overdue_with_remaining_work() {
        let release = ReleaseSummary {
            due_date: NaiveDate::from_ymd_opt(2024, 5, 31),
            in_progress: 1,
            ..ReleaseSummary::default()
        };

        let today = NaiveDate::from_ymd_opt(2024, 6, 1).expect("valid test date");
        let thresholds = CockpitThresholds::default();

        assert!(release.is_at_risk(today, &thresholds));
    }

    #[test]
    fn release_summary_is_not_at_risk_when_overdue_but_complete() {
        let release = ReleaseSummary {
            due_date: NaiveDate::from_ymd_opt(2024, 5, 31),
            merged: 3,
            ..ReleaseSummary::default()
        };

        let today = NaiveDate::from_ymd_opt(2024, 6, 1).expect("valid test date");
        let thresholds = CockpitThresholds::default();

        assert!(!release.is_at_risk(today, &thresholds));
    }

    #[test]
    fn release_summary_is_at_risk_when_urgent_threshold_is_met() {
        let thresholds = CockpitThresholds::default();
        let release = ReleaseSummary {
            due_date: NaiveDate::from_ymd_opt(2024, 6, 4),
            in_progress: thresholds.release_urgent_remaining,
            ..ReleaseSummary::default()
        };

        let today = NaiveDate::from_ymd_opt(2024, 6, 1).expect("valid test date");

        assert!(release.is_at_risk(today, &thresholds));
    }

    #[test]
    fn dashboard_summary_total_blocked_counts_all_blocking_categories() {
        let summary = DashboardSummary {
            conflicts: 1,
            needs_rebase: 2,
            ci_failing: 3,
            discussions: 4,
            requested_changes: 5,
            ..DashboardSummary::default()
        };

        assert_eq!(summary.total_blocked(), 15);
    }

    #[test]
    fn dashboard_summary_avg_diff_lines_uses_runtime_diff_stats() {
        let summary = DashboardSummary {
            diff_stats_count: 2,
            total_diff_lines: 101,
            ..DashboardSummary::default()
        };

        assert_eq!(summary.avg_diff_lines(), Some(50));
    }

    #[test]
    fn dashboard_summary_avg_diff_lines_prefers_persisted_stats_report_value() {
        let summary = DashboardSummary {
            diff_stats_count: 2,
            total_diff_lines: 100,
            avg_diff_lines_from_stats: Some(42),
            ..DashboardSummary::default()
        };

        assert_eq!(summary.avg_diff_lines(), Some(42));
    }

    #[test]
    fn over_estimate_requires_positive_estimate_and_spent_above_estimate() {
        assert!(is_over_estimate(Some(3600), Some(7200)));
        assert!(!is_over_estimate(Some(3600), Some(3600)));
        assert!(!is_over_estimate(Some(0), Some(3600)));
        assert!(!is_over_estimate(None, Some(3600)));
        assert!(!is_over_estimate(Some(3600), None));
    }
}
