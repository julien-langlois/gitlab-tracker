use crate::calendar::{hours, WorkCalendar};
use crate::db::StoredSnapshot;
use crate::snapshot::SnapshotTrigger;

/// Per-MR metrics derived from a single [`StoredSnapshot`].
///
/// All duration fields are expressed in **fractional hours** so they can be
/// averaged, ranked, and correlated without unit-conversion boilerplate at
/// the call site. `None` means the required timestamps were absent.
#[derive(Debug, Clone)]
pub struct PerMrMetrics {
    pub mr_id: String,
    /// The MR's title, to name it (a dot on a scatter plot).
    pub title: String,
    pub project_id: String,
    pub author: String,
    pub milestone: Option<String>,
    pub trigger: SnapshotTrigger,

    /// Total elapsed time from MR creation to merge, in hours (working hours
    /// when computed with a calendar). `None` when `created_at` or `merged_at`
    /// is absent.
    pub cycle_time_hours: Option<f64>,

    /// The same in calendar hours, whatever the calendar: what Little's law
    /// compares with the throughput per calendar week.
    pub cycle_time_calendar_hours: Option<f64>,

    /// From the opening to up for review, in hours: the time in draft (0 for
    /// an MR opened ready). `None` when `ready_at` is not known.
    pub draft_hours: Option<f64>,

    /// From up for review (out of draft, else the first review request) to
    /// the merge, in hours: the time to merge without the development, for an
    /// MR opened as a draft when the work starts. `None` when `ready_at` is
    /// not known.
    pub ready_to_merge_hours: Option<f64>,

    /// Total changed lines (additions + deletions).
    pub diff_size: u32,

    /// Files the MR changes.
    pub files_changed: u32,

    /// Reviewers asked on the MR.
    pub reviewers_count: u32,

    /// Pre-computed review difficulty in [0.0, 1.0], if available.
    pub diff_difficulty: Option<f64>,

    /// Raw comment count.
    pub user_notes_count: u32,

    /// Number of commits in the MR.
    pub commits_count: u32,

    /// Fraction of pipeline runs that failed: `failure_count / total_count`.
    /// `None` when no pipelines were recorded.
    pub pipeline_failure_rate: Option<f64>,

    /// Comments per 100 changed lines — normalised discussion density.
    /// `None` when `diff_size` is 0.
    pub comment_density: Option<f64>,
}

impl PerMrMetrics {
    /// Derives all metrics from a stored snapshot, durations in calendar hours.
    pub fn from_snapshot(snap: &StoredSnapshot) -> Self {
        Self::with_calendar(snap, None)
    }

    /// Derives all metrics from a stored snapshot, durations in working hours
    /// with a `calendar` (see [`WorkCalendar`]), else in calendar hours.
    pub fn with_calendar(snap: &StoredSnapshot, calendar: Option<&WorkCalendar>) -> Self {
        let created = snap.snapshot.created_at.as_deref();
        let ready = snap.snapshot.ready_at.as_deref();
        let merged = snap.snapshot.merged_at.as_deref();
        let cycle_time_hours = hours(created, merged, calendar);
        let cycle_time_calendar_hours = hours(created, merged, None);
        let ready_to_merge_hours = hours(ready, merged, calendar);
        let draft_hours = hours(created, ready, calendar);

        let diff_size = snap.snapshot.additions + snap.snapshot.deletions;

        let pipeline_failure_rate = if snap.snapshot.pipeline_count > 0 {
            Some(snap.snapshot.pipeline_failure_count as f64 / snap.snapshot.pipeline_count as f64)
        } else {
            None
        };

        let comment_density = if diff_size > 0 {
            Some(snap.snapshot.user_notes_count as f64 / diff_size as f64 * 100.0)
        } else {
            None
        };

        Self {
            mr_id: snap.snapshot.mr_id.clone(),
            title: snap.snapshot.title.clone(),
            project_id: snap.snapshot.project_id.clone(),
            author: snap.snapshot.author.clone(),
            milestone: snap.snapshot.milestone.clone(),
            trigger: snap.snapshot.trigger,
            cycle_time_hours,
            cycle_time_calendar_hours,
            draft_hours,
            ready_to_merge_hours,
            files_changed: snap.snapshot.files_changed,
            reviewers_count: snap.snapshot.reviewers.len() as u32,
            commits_count: snap.snapshot.commits_count,
            diff_size,
            diff_difficulty: snap.snapshot.diff_difficulty,
            user_notes_count: snap.snapshot.user_notes_count,
            pipeline_failure_rate,
            comment_density,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duration_hours_basic() {
        let h = hours(
            Some("2024-01-01T08:00:00Z"),
            Some("2024-01-01T10:30:00Z"),
            None,
        );
        assert!((h.unwrap() - 2.5).abs() < 1e-9);
    }

    #[test]
    fn duration_hours_negative_returns_none() {
        let h = hours(
            Some("2024-01-01T10:00:00Z"),
            Some("2024-01-01T08:00:00Z"),
            None,
        );
        assert!(h.is_none());
    }

    #[test]
    fn duration_hours_missing_returns_none() {
        assert!(hours(None, Some("2024-01-01T10:00:00Z"), None).is_none());
    }
}
