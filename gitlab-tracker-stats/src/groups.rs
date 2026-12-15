//! Two groups of merged MRs compared: whether one takes longer to merge than
//! the other, with a Mann-Whitney test (no assumption on the shape of the
//! times, which are skewed).

use serde::{Deserialize, Serialize};

use crate::aggregator::percentile;
use crate::correlation::rank_vector;
use crate::db::StoredSnapshot;
use crate::metrics::PerMrMetrics;

/// Up for review within this many hours of the opening reads as opened
/// ready: the reviews are asked a few minutes after.
pub const OPENED_READY_HOURS: f64 = 1.0;

/// The fewest MRs a group needs to be compared.
pub const MIN_GROUP: usize = 3;

/// Which two groups are compared.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupKind {
    /// MRs with a failed pipeline against those without, time to merge.
    FailedPipeline,
    /// The two most common types against each other, time to merge.
    Types { first: String, second: String },
    /// Opened as a draft against opened ready, review time (ready → merge).
    OpenedAsDraft,
    /// Two reviewers or more against one, time to merge.
    Reviewers,
}

/// Two groups' medians and how likely the gap is chance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroupComparison {
    pub kind: GroupKind,
    /// The medians in hours: the first group, the second.
    pub medians: [f64; 2],
    /// The MRs in each group.
    pub sizes: [usize; 2],
    /// Two-sided Mann-Whitney p-value.
    pub p_value: f64,
}

impl GroupComparison {
    /// The gap in hours: the first group's median less the second's.
    pub fn gap_hours(&self) -> f64 {
        self.medians[0] - self.medians[1]
    }

    /// Whether the gap is unlikely to be chance (p < 0.05).
    pub fn significant(&self) -> bool {
        self.p_value < crate::correlation::SIGNIFICANCE
    }
}

/// The comparisons the merged MRs allow, one MR each (its latest snapshot).
pub fn comparisons(mrs: &[(&StoredSnapshot, &PerMrMetrics)]) -> Vec<GroupComparison> {
    let merged: Vec<_> = mrs
        .iter()
        .filter(|(_, m)| m.cycle_time_hours.is_some())
        .collect();
    let split = |kind: GroupKind,
                 side: &dyn Fn(&StoredSnapshot, &PerMrMetrics) -> Option<bool>,
                 value: &dyn Fn(&PerMrMetrics) -> Option<f64>| {
        let (mut a, mut b) = (Vec::new(), Vec::new());
        for (s, m) in &merged {
            let (Some(first), Some(v)) = (side(s, m), value(m)) else {
                continue;
            };
            if first {
                a.push(v);
            } else {
                b.push(v);
            }
        }
        compare(kind, a, b)
    };
    let cycle = |m: &PerMrMetrics| m.cycle_time_hours;
    let mut out = Vec::new();
    out.extend(split(
        GroupKind::FailedPipeline,
        &|_, m| m.pipeline_failure_rate.map(|r| r > 0.0),
        &cycle,
    ));
    // The two most common types.
    let mut counts: Vec<(&'static str, usize)> = Vec::new();
    for (s, _) in &merged {
        if let Some(t) = crate::flow::mr_type(&s.snapshot.labels, &s.snapshot.title) {
            match counts.iter_mut().find(|(k, _)| *k == t) {
                Some((_, n)) => *n += 1,
                None => counts.push((t, 1)),
            }
        }
    }
    counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    if let [(first, _), (second, _), ..] = counts[..] {
        out.extend(split(
            GroupKind::Types {
                first: first.into(),
                second: second.into(),
            },
            &|s, _| {
                let t = crate::flow::mr_type(&s.snapshot.labels, &s.snapshot.title)?;
                (t == first || t == second).then_some(t == first)
            },
            &cycle,
        ));
    }
    out.extend(split(
        GroupKind::OpenedAsDraft,
        // Up for review within the hour of opening: opened ready (the
        // reviews asked a few minutes after).
        &|_, m| m.draft_hours.map(|d| d > OPENED_READY_HOURS),
        &|m| m.ready_to_merge_hours,
    ));
    out.extend(split(
        GroupKind::Reviewers,
        &|_, m| match m.reviewers_count {
            0 => None,
            1 => Some(false),
            _ => Some(true),
        },
        &cycle,
    ));
    out
}

fn compare(kind: GroupKind, mut a: Vec<f64>, mut b: Vec<f64>) -> Option<GroupComparison> {
    if a.len() < MIN_GROUP || b.len() < MIN_GROUP {
        return None;
    }
    let p_value = mann_whitney(&a, &b);
    a.sort_by(f64::total_cmp);
    b.sort_by(f64::total_cmp);
    Some(GroupComparison {
        kind,
        medians: [percentile(&a, 50.0)?, percentile(&b, 50.0)?],
        sizes: [a.len(), b.len()],
        p_value,
    })
}

/// The two-sided p-value of the Mann-Whitney U test, by the normal
/// approximation with the tie and continuity corrections.
pub fn mann_whitney(a: &[f64], b: &[f64]) -> f64 {
    let (n1, n2) = (a.len() as f64, b.len() as f64);
    let n = n1 + n2;
    if n1 == 0.0 || n2 == 0.0 {
        return 1.0;
    }
    let all: Vec<f64> = a.iter().chain(b).copied().collect();
    let ranks = rank_vector(&all);
    let r1: f64 = ranks[..a.len()].iter().sum();
    let u1 = r1 - n1 * (n1 + 1.0) / 2.0;
    let mean = n1 * n2 / 2.0;
    // Ties shrink the variance: Σ(t³ − t) over the groups of equal values.
    let mut sorted = all;
    sorted.sort_by(f64::total_cmp);
    let mut ties = 0.0;
    let mut i = 0;
    while i < sorted.len() {
        let mut j = i;
        while j < sorted.len() && sorted[j] == sorted[i] {
            j += 1;
        }
        let t = (j - i) as f64;
        ties += t * t * t - t;
        i = j;
    }
    let variance = n1 * n2 / 12.0 * ((n + 1.0) - ties / (n * (n - 1.0)));
    if variance <= 0.0 {
        return 1.0;
    }
    let z = ((u1 - mean).abs() - 0.5).max(0.0) / variance.sqrt();
    erfc(z / std::f64::consts::SQRT_2).clamp(0.0, 1.0)
}

/// The complementary error function (Numerical Recipes' Chebyshev fit,
/// relative error under 1.2e-7).
fn erfc(x: f64) -> f64 {
    let z = x.abs();
    let t = 1.0 / (1.0 + 0.5 * z);
    let r = t
        * (-z * z - 1.265_512_23
            + t * (1.000_023_68
                + t * (0.374_091_96
                    + t * (0.096_784_18
                        + t * (-0.186_288_06
                            + t * (0.278_868_07
                                + t * (-1.135_203_98
                                    + t * (1.488_515_87
                                        + t * (-0.822_152_23 + t * 0.170_872_77)))))))))
            .exp();
    if x >= 0.0 {
        r
    } else {
        2.0 - r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mann_whitney_matches_reference() {
        // SciPy: mannwhitneyu([1,2,3,4,5], [6,7,8,9,10], method="asymptotic")
        // → p = 0.01193 (with the continuity correction).
        let p = mann_whitney(&[1.0, 2.0, 3.0, 4.0, 5.0], &[6.0, 7.0, 8.0, 9.0, 10.0]);
        assert!((p - 0.01193).abs() < 5e-4, "{p}");
        // Mixed groups: nothing to see.
        let p = mann_whitney(&[1.0, 4.0, 5.0, 8.0], &[2.0, 3.0, 6.0, 7.0]);
        assert!(p > 0.8, "{p}");
        // All equal: no evidence.
        assert_eq!(mann_whitney(&[1.0, 1.0, 1.0], &[1.0, 1.0, 1.0]), 1.0);
    }

    #[test]
    fn erfc_matches_reference() {
        assert!((erfc(0.0) - 1.0).abs() < 1e-7);
        assert!((erfc(1.0) - 0.157_299_2).abs() < 1e-6);
        assert!((erfc(-1.0) - 1.842_700_8).abs() < 1e-6);
    }

    fn mr(
        id: usize,
        labels: &[&str],
        hours: f64,
        failure: f64,
        draft: f64,
        reviewers: u32,
    ) -> (StoredSnapshot, PerMrMetrics) {
        let stored = StoredSnapshot {
            id: id as i64,
            recorded_at: String::new(),
            snapshot: crate::MrStatsSnapshot {
                mr_id: id.to_string(),
                project_id: "1".into(),
                title: "t".into(),
                trigger: crate::SnapshotTrigger::OnMerge,
                author: "a".into(),
                assignee: None,
                reviewers: Vec::new(),
                merged_by: None,
                milestone: None,
                labels: labels.iter().map(|l| l.to_string()).collect(),
                target_branch: "main".into(),
                state: "merged".into(),
                created_at: None,
                merged_at: None,
                updated_at: None,
                ready_at: None,
                files_changed: 1,
                additions: 1,
                deletions: 0,
                commits_count: 1,
                diff_difficulty: None,
                user_notes_count: 0,
                pipeline_count: 0,
                pipeline_failure_count: 0,
            },
        };
        let mut m = PerMrMetrics::from_snapshot(&stored);
        m.cycle_time_hours = Some(hours);
        m.pipeline_failure_rate = Some(failure);
        m.draft_hours = Some(draft);
        m.ready_to_merge_hours = Some(hours - draft);
        m.reviewers_count = reviewers;
        (stored, m)
    }

    #[test]
    fn each_comparison_needs_both_groups() {
        let mut mrs = Vec::new();
        for i in 0..8 {
            // Failed pipelines and features take longer.
            let failed = i % 2 == 0;
            let label = if failed { "feature" } else { "bug" };
            let hours = if failed {
                80.0 + i as f64
            } else {
                20.0 + i as f64
            };
            mrs.push(mr(
                i,
                &[label],
                hours,
                if failed { 0.5 } else { 0.0 },
                2.0,
                1,
            ));
        }
        let pairs: Vec<_> = mrs.iter().map(|(s, m)| (s, m)).collect();
        let out = comparisons(&pairs);
        let failed = out
            .iter()
            .find(|c| c.kind == GroupKind::FailedPipeline)
            .expect("both groups");
        assert!(failed.gap_hours() > 50.0 && failed.significant());
        assert!(out.iter().any(|c| matches!(
            &c.kind,
            GroupKind::Types { first, second } if first == "bug" && second == "feature"
        )));
        // Every MR was a draft: no "opened ready" group; one reviewer each.
        assert!(!out.iter().any(|c| c.kind == GroupKind::OpenedAsDraft));
        assert!(!out.iter().any(|c| c.kind == GroupKind::Reviewers));
    }
}
