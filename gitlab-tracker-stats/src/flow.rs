//! How MRs flow: the time to merge by type and by target branch, and how many
//! MRs sit in each stage (draft, up for review, merged) day by day.

use std::collections::{BTreeMap, HashSet};

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::aggregator::{latest_per_mr, QueryFilter, TimeWindow};
use crate::db::StoredSnapshot;
use crate::metrics::PerMrMetrics;
use crate::snapshot::SnapshotTrigger;
use crate::spread::Spread;

/// The types an MR can have, from its labels or its conventional title.
const TYPES: [&str; 11] = [
    "bug", "feature", "chore", "docs", "refactor", "perf", "test", "ci", "build", "style",
    "security",
];

/// The most points of the cumulative flow: a long window is sampled.
const MAX_POINTS: usize = 120;

/// An MR's type: the first of its labels that names one (`bug`, `type::bug`,
/// `kind/feature`…), else its title's conventional prefix (`fix(api): …` is a
/// bug, `feat: …` a feature). `None` when neither says.
pub fn mr_type(labels: &[String], title: &str) -> Option<&'static str> {
    let known = |word: &str| -> Option<&'static str> {
        let word = word.trim().to_ascii_lowercase();
        let word = match word.as_str() {
            "fix" | "bugfix" | "defect" => "bug",
            "feat" | "enhancement" => "feature",
            "documentation" => "docs",
            "performance" => "perf",
            "tests" => "test",
            other => other,
        };
        TYPES.iter().copied().find(|t| *t == word)
    };
    let from_label = labels.iter().find_map(|label| {
        let last = label.rsplit([':', '/']).next().unwrap_or(label);
        known(last)
    });
    from_label.or_else(|| {
        let head = title.split(':').next().filter(|h| h.len() < title.len())?;
        let head = head.split('(').next()?.trim_end_matches('!');
        known(head)
    })
}

/// The name an MR's target branch is grouped under: the branch itself, or
/// `prefix/*` when the sample has several branches under that prefix.
fn branch_groups<'a>(branches: impl Iterator<Item = &'a str>) -> BTreeMap<String, String> {
    let names: HashSet<&str> = branches.collect();
    let mut under: BTreeMap<&str, usize> = BTreeMap::new();
    for name in &names {
        if let Some((prefix, _)) = name.split_once('/') {
            *under.entry(prefix).or_default() += 1;
        }
    }
    names
        .iter()
        .map(|name| {
            let group = match name.split_once('/') {
                Some((prefix, _)) if under.get(prefix).copied().unwrap_or(0) > 1 => {
                    format!("{prefix}/*")
                }
                _ => (*name).to_string(),
            };
            ((*name).to_string(), group)
        })
        .collect()
}

/// The merged MRs of `snapshots` (each once, its latest snapshot), with their
/// time to merge.
fn merges<'a>(
    snapshots: &'a [StoredSnapshot],
    metrics: &'a [PerMrMetrics],
) -> Vec<(&'a StoredSnapshot, f64)> {
    latest_per_mr(snapshots)
        .into_iter()
        .filter(|&i| snapshots[i].snapshot.trigger == SnapshotTrigger::OnMerge)
        .filter_map(|i| Some((&snapshots[i], metrics[i].cycle_time_hours?)))
        .collect()
}

/// Spreads of `groups` (key, value), the most MRs first, then by key.
fn spreads(groups: impl Iterator<Item = (String, f64)>) -> Vec<Spread> {
    let mut by: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for (key, value) in groups {
        by.entry(key).or_default().push(value);
    }
    let mut out: Vec<Spread> = by
        .into_iter()
        .filter_map(|(key, values)| Spread::of(key, values))
        .collect();
    out.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.key.cmp(&b.key)));
    out
}

/// The time to merge of the merged MRs by type ([`mr_type`]); the MRs
/// without one under an empty key, last.
pub fn by_type(snapshots: &[StoredSnapshot], metrics: &[PerMrMetrics]) -> Vec<Spread> {
    let mut out = spreads(merges(snapshots, metrics).into_iter().map(|(s, hours)| {
        let key = mr_type(&s.snapshot.labels, &s.snapshot.title).unwrap_or("");
        (key.to_string(), hours)
    }));
    // "No type" last, whatever its count.
    out.sort_by_key(|s| s.key.is_empty());
    out
}

/// The time to merge of the merged MRs by target branch (`prefix/*` for a
/// prefix shared by several branches).
pub fn by_target(snapshots: &[StoredSnapshot], metrics: &[PerMrMetrics]) -> Vec<Spread> {
    let merged = merges(snapshots, metrics);
    let groups = branch_groups(
        merged
            .iter()
            .map(|(s, _)| s.snapshot.target_branch.as_str()),
    );
    spreads(merged.into_iter().map(|(s, hours)| {
        let key = groups
            .get(&s.snapshot.target_branch)
            .cloned()
            .unwrap_or_else(|| s.snapshot.target_branch.clone());
        (key, hours)
    }))
}

/// How many MRs sat in each stage at one moment of the window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlowPoint {
    /// The moment, RFC 3339.
    pub at: String,
    /// Open and still in draft.
    pub draft: usize,
    /// Open and up for review.
    pub review: usize,
    /// Merged since the window's start.
    pub merged: usize,
}

/// The cumulative flow over `filter`'s window at `now`: at each day's end
/// (sampled over a long window), the MRs in draft, up for review, and merged
/// since the start. An MR's move to ready is its snapshot's `ready_at`,
/// except for the open drafts of `filter` (still in draft today: their
/// snapshot cannot tell). Empty without a window start.
pub fn cumulative(
    snapshots: &[StoredSnapshot],
    filter: &QueryFilter,
    now: DateTime<Utc>,
) -> Vec<FlowPoint> {
    let parse = |at: Option<&str>| at.and_then(|a| a.parse::<DateTime<Utc>>().ok());
    let start = match &filter.window {
        Some(TimeWindow::LastDays(days)) => now - Duration::days(i64::from(*days)),
        Some(TimeWindow::Range { from, .. }) => match parse(Some(from)) {
            Some(from) => from,
            None => return Vec::new(),
        },
        None => match crate::aggregator::oldest_date(snapshots) {
            Some(oldest) => oldest,
            None => return Vec::new(),
        },
    };
    let end = match &filter.window {
        Some(TimeWindow::Range { to, .. }) => parse(Some(to)).unwrap_or(now),
        _ => now,
    };
    if end <= start {
        return Vec::new();
    }
    let drafts: HashSet<&str> = filter.open_drafts.iter().map(String::as_str).collect();
    // Each MR as its latest snapshot says: opened, ready, finished, merged.
    let lives: Vec<_> = latest_per_mr(snapshots)
        .into_iter()
        .filter_map(|i| {
            let s = &snapshots[i].snapshot;
            let opened = parse(s.created_at.as_deref())?;
            let (finished, merged) = match s.trigger {
                SnapshotTrigger::OnMerge => (parse(s.merged_at.as_deref()), true),
                SnapshotTrigger::OnClose => (
                    parse(s.updated_at.as_deref())
                        .or_else(|| parse(Some(&snapshots[i].recorded_at))),
                    false,
                ),
                _ => (None, false),
            };
            let ready = if finished.is_none() && drafts.contains(s.mr_id.as_str()) {
                None
            } else {
                parse(s.ready_at.as_deref()).or(Some(opened))
            };
            Some((opened, ready, finished, merged))
        })
        .collect();
    let days = (end - start).num_days().max(1) as usize;
    let points = (days + 1).min(MAX_POINTS);
    (0..points)
        .map(|k| {
            let at = start + (end - start) * k as i32 / (points - 1).max(1) as i32;
            let mut point = FlowPoint {
                at: at.to_rfc3339(),
                draft: 0,
                review: 0,
                merged: 0,
            };
            for (opened, ready, finished, merged) in &lives {
                if *opened > at {
                    continue;
                }
                match finished {
                    Some(done) if *done <= at => {
                        if *merged && *done >= start {
                            point.merged += 1;
                        }
                    }
                    _ if ready.is_some_and(|r| r <= at) => point.review += 1,
                    _ => point.draft += 1,
                }
            }
            point
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::MrStatsSnapshot;

    #[test]
    fn a_type_comes_from_a_label_else_the_title() {
        let labels = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            mr_type(&labels(&["api", "type::bug"]), "feat: x"),
            Some("bug")
        );
        assert_eq!(mr_type(&labels(&["kind/Feature"]), ""), Some("feature"));
        assert_eq!(mr_type(&[], "fix(api): Stop leaking"), Some("bug"));
        assert_eq!(mr_type(&[], "feat!: Drop v1"), Some("feature"));
        assert_eq!(mr_type(&[], "chore(deps): Update sqlx"), Some("chore"));
        assert_eq!(mr_type(&[], "Revert \"feat: x\""), None);
        assert_eq!(mr_type(&labels(&["database"]), "Update the README"), None);
    }

    #[test]
    fn branches_sharing_a_prefix_are_grouped() {
        let groups = branch_groups(["main", "hotfix/a", "hotfix/b", "release/2.4"].into_iter());
        assert_eq!(groups["hotfix/a"], "hotfix/*");
        assert_eq!(groups["release/2.4"], "release/2.4");
        assert_eq!(groups["main"], "main");
    }

    fn snap(
        id: &str,
        trigger: SnapshotTrigger,
        created: &str,
        ready: Option<&str>,
        merged: Option<&str>,
    ) -> StoredSnapshot {
        StoredSnapshot {
            id: 0,
            recorded_at: merged.unwrap_or(created).into(),
            snapshot: MrStatsSnapshot {
                mr_id: id.into(),
                project_id: "1".into(),
                title: format!("fix: {id}"),
                trigger,
                author: "a".into(),
                assignee: None,
                reviewers: Vec::new(),
                merged_by: None,
                milestone: None,
                labels: Vec::new(),
                target_branch: "main".into(),
                state: String::new(),
                created_at: Some(created.into()),
                merged_at: merged.map(Into::into),
                updated_at: merged.map(Into::into),
                ready_at: ready.map(Into::into),
                files_changed: 1,
                additions: 1,
                deletions: 0,
                commits_count: 1,
                diff_difficulty: None,
                user_notes_count: 0,
                pipeline_count: 0,
                pipeline_failure_count: 0,
            },
        }
    }

    #[test]
    fn each_day_counts_the_mrs_in_each_stage() {
        let now: DateTime<Utc> = "2026-12-15T12:00:00Z".parse().unwrap();
        let snapshots = vec![
            // Draft two days, up for review two days, merged on the 14th.
            snap(
                "1",
                SnapshotTrigger::OnMerge,
                "2026-12-10T12:00:00Z",
                Some("2026-12-12T12:00:00Z"),
                Some("2026-12-14T12:00:00Z"),
            ),
            // Open since the 13th, still a draft (its snapshot says ready).
            snap(
                "2",
                SnapshotTrigger::OnRefresh,
                "2026-12-13T12:00:00Z",
                Some("2026-12-13T12:00:00Z"),
                None,
            ),
        ];
        let filter = QueryFilter {
            window: Some(TimeWindow::LastDays(5)),
            open_drafts: vec!["2".into()],
            ..QueryFilter::default()
        };
        let flow = cumulative(&snapshots, &filter, now);
        assert_eq!(flow.len(), 6);
        let at = |k: usize| (flow[k].draft, flow[k].review, flow[k].merged);
        assert_eq!(at(0), (1, 0, 0)); // the 10th
        assert_eq!(at(2), (0, 1, 0)); // the 12th
        assert_eq!(at(3), (1, 1, 0)); // the 13th
        assert_eq!(at(5), (1, 0, 1)); // the 15th
    }

    #[test]
    fn the_spreads_put_the_mrs_without_a_type_last() {
        let mut untyped = snap(
            "3",
            SnapshotTrigger::OnMerge,
            "2026-12-01T00:00:00Z",
            None,
            Some("2026-12-02T00:00:00Z"),
        );
        untyped.snapshot.title = "Update".into();
        let snapshots = vec![
            untyped,
            snap(
                "1",
                SnapshotTrigger::OnMerge,
                "2026-12-01T00:00:00Z",
                None,
                Some("2026-12-03T00:00:00Z"),
            ),
        ];
        let metrics: Vec<PerMrMetrics> =
            snapshots.iter().map(PerMrMetrics::from_snapshot).collect();
        let types = by_type(&snapshots, &metrics);
        assert_eq!(
            types.iter().map(|s| s.key.as_str()).collect::<Vec<_>>(),
            ["bug", ""]
        );
        assert_eq!(types[0].median, 48.0);
        assert_eq!(by_target(&snapshots, &metrics)[0].count, 2);
    }
}
