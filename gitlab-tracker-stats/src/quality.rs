//! What the Quality tab reads beyond the aggregates: the MRs merged without
//! a reviewer, the MRs undone by a revert, how much of the sample carries
//! the data each figure needs, and the bots' MRs left out of every figure.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::aggregator::latest_per_mr;
use crate::db::StoredSnapshot;
use crate::snapshot::SnapshotTrigger;

/// Changed lines (added + removed) past which an MR counts as large.
pub const LARGE_DIFF_LINES: u32 = 400;

/// A merged MR undone by a later revert.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reverted {
    pub mr_id: String,
    pub title: String,
    /// The MR that reverted it.
    pub revert_id: String,
}

/// The Quality tab's own reading of the window.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Quality {
    /// MRs in the sample (each once), bots left out.
    pub mrs: usize,
    /// Merged MRs (each once).
    pub merged: usize,
    /// Merged MRs with no reviewer but their author.
    pub unreviewed: Vec<String>,
    /// Of [`Self::unreviewed`], those merged by their own author.
    pub self_merged: usize,
    /// Merged MRs undone by a later merged `Revert "…"` MR.
    pub reverted: Vec<Reverted>,
    /// Merged MRs whose move to "up for review" is known.
    pub ready_known: usize,
    /// MRs whose type a label or the title tells.
    pub typed: usize,
    /// Bots' MRs (Renovate, Dependabot…) left out of every figure.
    pub bots_left_out: usize,
}

/// `snapshots` without the bots' MRs, and how many MRs that left out.
pub fn without_bots(snapshots: Vec<StoredSnapshot>) -> (Vec<StoredSnapshot>, usize) {
    let mut bots: HashSet<(String, String)> = HashSet::new();
    let kept = snapshots
        .into_iter()
        .filter(|s| {
            let bot = gitlab_tracker_core::domain::is_bot(&s.snapshot.author);
            if bot {
                bots.insert((s.snapshot.project_id.clone(), s.snapshot.mr_id.clone()));
            }
            !bot
        })
        .collect();
    (kept, bots.len())
}

/// The title a `Revert "…"` title undoes.
fn reverts(title: &str) -> Option<&str> {
    title.strip_prefix("Revert \"")?.strip_suffix('"')
}

/// The Quality reading of `snapshots` (bots already left out:
/// `bots_left_out` of them).
pub fn quality(snapshots: &[StoredSnapshot], bots_left_out: usize) -> Quality {
    let latest: Vec<&StoredSnapshot> = latest_per_mr(snapshots)
        .into_iter()
        .map(|i| &snapshots[i])
        .collect();
    let merged: Vec<&StoredSnapshot> = latest
        .iter()
        .copied()
        .filter(|s| s.snapshot.trigger == SnapshotTrigger::OnMerge)
        .collect();
    let mut unreviewed = Vec::new();
    let mut self_merged = 0;
    for s in &merged {
        let snap = &s.snapshot;
        let reviewed = snap
            .reviewers
            .iter()
            .any(|r| *r != snap.author && !gitlab_tracker_core::domain::is_bot(r));
        if !reviewed {
            unreviewed.push(snap.mr_id.clone());
            if snap.merged_by.as_deref() == Some(snap.author.as_str()) {
                self_merged += 1;
            }
        }
    }
    // The merged MRs by title, to find what each revert undid.
    let by_title: HashMap<&str, &StoredSnapshot> = merged
        .iter()
        .map(|s| (s.snapshot.title.as_str(), *s))
        .collect();
    let mut reverted: Vec<Reverted> = merged
        .iter()
        .filter_map(|revert| {
            let undone = by_title.get(reverts(&revert.snapshot.title)?)?;
            Some(Reverted {
                mr_id: undone.snapshot.mr_id.clone(),
                title: undone.snapshot.title.clone(),
                revert_id: revert.snapshot.mr_id.clone(),
            })
        })
        .collect();
    reverted.sort_by(|a, b| a.mr_id.cmp(&b.mr_id));
    Quality {
        mrs: latest.len(),
        merged: merged.len(),
        unreviewed,
        self_merged,
        reverted,
        ready_known: merged
            .iter()
            .filter(|s| s.snapshot.ready_at.is_some())
            .count(),
        typed: latest
            .iter()
            .filter(|s| crate::flow::mr_type(&s.snapshot.labels, &s.snapshot.title).is_some())
            .count(),
        bots_left_out,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::MrStatsSnapshot;

    fn merged(id: &str, title: &str, author: &str, reviewers: &[&str]) -> StoredSnapshot {
        StoredSnapshot {
            id: 0,
            recorded_at: "2026-12-10T12:00:00Z".into(),
            snapshot: MrStatsSnapshot {
                mr_id: id.into(),
                project_id: "1".into(),
                title: title.into(),
                trigger: SnapshotTrigger::OnMerge,
                author: author.into(),
                assignee: None,
                reviewers: reviewers.iter().map(|r| r.to_string()).collect(),
                merged_by: Some(author.into()),
                milestone: None,
                labels: Vec::new(),
                target_branch: "main".into(),
                state: "merged".into(),
                created_at: Some("2026-12-09T12:00:00Z".into()),
                merged_at: Some("2026-12-10T12:00:00Z".into()),
                updated_at: Some("2026-12-10T12:00:00Z".into()),
                ready_at: None,
                files_changed: 1,
                additions: 10,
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
    fn it_finds_the_unreviewed_the_reverted_and_leaves_the_bots_out() {
        let snapshots = vec![
            merged("1", "feat: Add a cache", "ana", &["bob"]),
            merged("2", "fix: Typo", "ana", &["ana"]),
            merged("3", "Revert \"feat: Add a cache\"", "bob", &["ana"]),
            merged("4", "chore(deps): Update x", "renovate-bot", &[]),
        ];
        let (kept, bots) = without_bots(snapshots);
        assert_eq!((kept.len(), bots), (3, 1));
        let q = quality(&kept, bots);
        assert_eq!(q.merged, 3);
        // Reviewed by its author only: not reviewed, and self-merged.
        assert_eq!(
            (q.unreviewed.clone(), q.self_merged),
            (vec!["2".to_string()], 1)
        );
        assert_eq!(q.reverted.len(), 1);
        assert_eq!(
            (
                q.reverted[0].mr_id.as_str(),
                q.reverted[0].revert_id.as_str()
            ),
            ("1", "3")
        );
        // "Revert …" has no type; the two others have one.
        assert_eq!(q.typed, 2);
        assert_eq!(q.bots_left_out, 1);
    }
}
