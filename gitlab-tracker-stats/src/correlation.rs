use serde::{Deserialize, Serialize};

use crate::metrics::PerMrMetrics;

/// A pair of metrics to correlate using Spearman's rank correlation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetricPair {
    /// Do larger MRs take longer to merge?
    DiffSizeVsCycleTime,
    /// Do larger MRs generate more comments?
    DiffSizeVsComments,
    /// Do more commented MRs take longer to merge (review bottleneck signal)?
    CommentsVsCycleTime,
    /// Do MRs with more pipeline failures have longer cycle times?
    PipelineFailuresVsCycleTime,
    /// Do MRs with more commits take longer to merge?
    CommitsCountVsCycleTime,
    /// Do more difficult MRs (diff_difficulty) take longer to merge?
    DiffDifficultyVsCycleTime,
    /// Do MRs with more reviewers take longer to merge?
    ReviewersVsCycleTime,
    /// Do MRs touching more files get more comments?
    FilesChangedVsComments,
    /// Does a longer draft shorten the review (from up for review to merge)?
    DraftTimeVsReviewTime,
}

impl MetricPair {
    /// Every pair, in the order they are computed.
    pub const ALL: [MetricPair; 9] = [
        MetricPair::DiffSizeVsCycleTime,
        MetricPair::DiffSizeVsComments,
        MetricPair::CommentsVsCycleTime,
        MetricPair::PipelineFailuresVsCycleTime,
        MetricPair::CommitsCountVsCycleTime,
        MetricPair::DiffDifficultyVsCycleTime,
        MetricPair::ReviewersVsCycleTime,
        MetricPair::FilesChangedVsComments,
        MetricPair::DraftTimeVsReviewTime,
    ];

    /// Whether one side of the pair is the diff size itself: then "at equal
    /// size" means nothing.
    pub fn involves_size(&self) -> bool {
        matches!(
            self,
            MetricPair::DiffSizeVsCycleTime | MetricPair::DiffSizeVsComments
        )
    }
}

/// How a correlation reads once the corrections are made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CorrelationReading {
    /// Significant after the correction for the pairs tested together: its
    /// strength.
    Holds,
    /// Significant, but most of it goes when the MR size is held equal.
    MostlySize,
    /// p < 0.05 on its own, but not once corrected for the pairs tested.
    NotAfterCorrection,
    /// Not significant.
    NotSignificant,
}

/// One MR of a correlation: its id and both values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CorrelationPoint {
    pub mr_id: String,
    #[serde(default)]
    pub title: String,
    pub x: f64,
    pub y: f64,
}

/// Qualitative strength label derived from the absolute Spearman ρ value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CorrelationStrength {
    /// |ρ| < 0.10 — no meaningful relationship.
    Negligible,
    /// 0.10 ≤ |ρ| < 0.30 — small, possibly noise.
    Weak,
    /// 0.30 ≤ |ρ| < 0.50 — moderate, worth investigating.
    Moderate,
    /// 0.50 ≤ |ρ| < 0.70 — strong relationship.
    Strong,
    /// |ρ| ≥ 0.70 — very strong, highly reliable.
    VeryStrong,
}

impl CorrelationStrength {
    fn from_rho(rho: f64) -> Self {
        let abs = rho.abs();
        if abs < 0.10 {
            Self::Negligible
        } else if abs < 0.30 {
            Self::Weak
        } else if abs < 0.50 {
            Self::Moderate
        } else if abs < 0.70 {
            Self::Strong
        } else {
            Self::VeryStrong
        }
    }
}

/// Result of a Spearman rank correlation for a specific [`MetricPair`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CorrelationResult {
    pub pair: MetricPair,

    /// Spearman's rank correlation coefficient ρ in [-1.0, 1.0].
    /// Positive: both metrics increase together. Negative: inverse relationship.
    pub rho: f64,

    /// Two-tailed p-value for the null hypothesis H₀: ρ = 0.
    /// Values < 0.05 are conventionally considered statistically significant.
    /// Approximated via the t-distribution (reliable for n > 10).
    pub p_value: f64,

    /// Number of data points used (MRs with both metrics present).
    pub sample_size: usize,

    /// Human-readable interpretation of |ρ|.
    pub interpretation: CorrelationStrength,

    /// The 95 % confidence interval of ρ (Fisher's z, with the
    /// Fieller–Hartley–Pearson variance for Spearman); `None` under 4 MRs.
    #[serde(default)]
    pub ci95: Option<[f64; 2]>,

    /// ρ with the MR size held equal (partial Spearman correlation on the
    /// diff size); `None` when one side is the size itself.
    #[serde(default)]
    pub at_equal_size: Option<f64>,

    /// The p-value corrected for every pair tested together
    /// (Benjamini–Hochberg); `None` before the correction.
    #[serde(default)]
    pub q_value: Option<f64>,

    /// The MRs, for a scatter plot.
    #[serde(default)]
    pub points: Vec<CorrelationPoint>,
}

/// Below this q a correlation is read as significant.
pub const SIGNIFICANCE: f64 = 0.05;

impl CorrelationResult {
    /// How it reads: significant after the correction, mostly size, or not.
    pub fn reading(&self) -> CorrelationReading {
        let q = self.q_value.unwrap_or(self.p_value);
        if q >= SIGNIFICANCE {
            return if self.p_value < SIGNIFICANCE {
                CorrelationReading::NotAfterCorrection
            } else {
                CorrelationReading::NotSignificant
            };
        }
        match self.at_equal_size {
            // Less than half of it left at equal size: the size explains it.
            Some(partial) if partial.abs() < self.rho.abs() / 2.0 => CorrelationReading::MostlySize,
            _ => CorrelationReading::Holds,
        }
    }
}

/// Computes all defined [`MetricPair`] correlations over a slice of metrics.
///
/// MRs missing either value for a given pair are silently excluded from that
/// pair's sample — this avoids artificially deflating ρ with imputed zeros.
pub fn compute_all_correlations(metrics: &[PerMrMetrics]) -> Vec<CorrelationResult> {
    let mut results: Vec<CorrelationResult> = MetricPair::ALL
        .into_iter()
        .filter_map(|pair| compute_correlation(metrics, pair))
        .collect();
    let q = benjamini_hochberg(&results.iter().map(|r| r.p_value).collect::<Vec<_>>());
    for (r, q) in results.iter_mut().zip(q) {
        r.q_value = Some(q);
    }
    results
}

/// The Benjamini–Hochberg q-values of `p`, in the same order: each p-value
/// corrected for the number tested at once.
pub fn benjamini_hochberg(p: &[f64]) -> Vec<f64> {
    let m = p.len();
    let mut order: Vec<usize> = (0..m).collect();
    order.sort_by(|a, b| p[*a].total_cmp(&p[*b]));
    let mut q = vec![1.0; m];
    let mut running = 1.0_f64;
    for (rank, &i) in order.iter().enumerate().rev() {
        running = running.min(p[i] * m as f64 / (rank + 1) as f64);
        q[i] = running.min(1.0);
    }
    q
}

/// The 95 % confidence interval of a Spearman ρ over `n` points.
fn fisher_ci(rho: f64, n: usize) -> Option<[f64; 2]> {
    if n < 4 {
        return None;
    }
    let z = rho.clamp(-0.9999, 0.9999).atanh();
    // Fieller, Hartley & Pearson (1957): Spearman's z varies by 1.06/(n−3).
    let se = (1.06 / (n - 3) as f64).sqrt();
    Some([(z - 1.96 * se).tanh(), (z + 1.96 * se).tanh()])
}

/// The partial correlation of x and y given z, from the three pairwise ones.
fn partial(r_xy: f64, r_xz: f64, r_yz: f64) -> Option<f64> {
    let denominator = ((1.0 - r_xz * r_xz) * (1.0 - r_yz * r_yz)).sqrt();
    (denominator > 1e-9).then(|| ((r_xy - r_xz * r_yz) / denominator).clamp(-1.0, 1.0))
}

/// Computes the Spearman ρ for a single [`MetricPair`].
///
/// Returns `None` when fewer than 3 data points are available (ρ would be
/// meaningless and the p-value approximation breaks down).
fn compute_correlation(metrics: &[PerMrMetrics], pair: MetricPair) -> Option<CorrelationResult> {
    // Extract the (x, y) pairs for this metric combination, with the size.
    let kept: Vec<(&PerMrMetrics, (f64, f64))> = metrics
        .iter()
        .filter_map(|m| Some((m, extract_pair(m, &pair)?)))
        .collect();
    let points: Vec<(f64, f64)> = kept.iter().map(|(_, xy)| *xy).collect();

    let n = points.len();
    if n < 3 {
        return None;
    }

    let rho = spearman_rho(&points);
    let p_value = spearman_p_value(rho, n);
    let at_equal_size = (!pair.involves_size())
        .then(|| {
            let size: Vec<f64> = kept.iter().map(|(m, _)| m.diff_size as f64).collect();
            let with = |side: fn(&(f64, f64)) -> f64| {
                let pairs: Vec<(f64, f64)> =
                    points.iter().map(side).zip(size.iter().copied()).collect();
                spearman_rho(&pairs)
            };
            partial(rho, with(|p| p.0), with(|p| p.1))
        })
        .flatten();

    Some(CorrelationResult {
        interpretation: CorrelationStrength::from_rho(rho),
        pair,
        rho,
        p_value,
        sample_size: n,
        ci95: fisher_ci(rho, n),
        at_equal_size,
        q_value: None,
        points: kept
            .iter()
            .map(|(m, (x, y))| CorrelationPoint {
                mr_id: m.mr_id.clone(),
                title: m.title.clone(),
                x: *x,
                y: *y,
            })
            .collect(),
    })
}

/// Extracts the (x, y) value pair for a given [`MetricPair`] from a single MR.
fn extract_pair(m: &PerMrMetrics, pair: &MetricPair) -> Option<(f64, f64)> {
    match pair {
        MetricPair::DiffSizeVsCycleTime => Some((m.diff_size as f64, m.cycle_time_hours?)),
        MetricPair::DiffSizeVsComments => Some((m.diff_size as f64, m.user_notes_count as f64)),
        MetricPair::CommentsVsCycleTime => Some((m.user_notes_count as f64, m.cycle_time_hours?)),
        MetricPair::PipelineFailuresVsCycleTime => {
            Some((m.pipeline_failure_rate?, m.cycle_time_hours?))
        }
        MetricPair::CommitsCountVsCycleTime => Some((m.commits_count as f64, m.cycle_time_hours?)),
        MetricPair::DiffDifficultyVsCycleTime => Some((m.diff_difficulty?, m.cycle_time_hours?)),
        MetricPair::ReviewersVsCycleTime => Some((m.reviewers_count as f64, m.cycle_time_hours?)),
        MetricPair::FilesChangedVsComments => {
            Some((m.files_changed as f64, m.user_notes_count as f64))
        }
        MetricPair::DraftTimeVsReviewTime => Some((m.draft_hours?, m.ready_to_merge_hours?)),
    }
}

/// Computes Spearman's ρ from a slice of (x, y) pairs.
///
/// Algorithm:
/// 1. Replace each value by its rank (average ranks for ties).
/// 2. Compute the Pearson correlation of the rank vectors.
///
/// This is mathematically equivalent to `1 - 6Σd²/n(n²-1)` but handles ties
/// correctly, which the simplified formula does not.
fn spearman_rho(points: &[(f64, f64)]) -> f64 {
    let n = points.len();
    let xs: Vec<f64> = points.iter().map(|(x, _)| *x).collect();
    let ys: Vec<f64> = points.iter().map(|(_, y)| *y).collect();

    let rx = rank_vector(&xs);
    let ry = rank_vector(&ys);

    pearson_r(&rx, &ry, n)
}

/// Assigns ranks to a vector of values, using average ranks for ties.
pub(crate) fn rank_vector(values: &[f64]) -> Vec<f64> {
    let n = values.len();
    // Build (value, original_index) pairs sorted by value.
    let mut indexed: Vec<(f64, usize)> = values
        .iter()
        .copied()
        .enumerate()
        .map(|(i, v)| (v, i))
        .collect();
    indexed.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut ranks = vec![0.0f64; n];
    let mut i = 0;
    while i < n {
        // Find the extent of the tie group.
        let mut j = i;
        // Exact equality: ties are identical source values (counts, hours), and an
        // absolute epsilon would be meaningless across the metrics' scales.
        while j < n && indexed[j].0 == indexed[i].0 {
            j += 1;
        }
        // Average rank for the tie group (1-based ranks).
        let avg_rank = (i + 1 + j) as f64 / 2.0;
        for k in i..j {
            ranks[indexed[k].1] = avg_rank;
        }
        i = j;
    }
    ranks
}

/// Pearson correlation coefficient of two equal-length vectors.
fn pearson_r(x: &[f64], y: &[f64], n: usize) -> f64 {
    let mean_x = x.iter().sum::<f64>() / n as f64;
    let mean_y = y.iter().sum::<f64>() / n as f64;

    let cov: f64 = x
        .iter()
        .zip(y)
        .map(|(xi, yi)| (xi - mean_x) * (yi - mean_y))
        .sum();
    let var_x: f64 = x.iter().map(|xi| (xi - mean_x).powi(2)).sum();
    let var_y: f64 = y.iter().map(|yi| (yi - mean_y).powi(2)).sum();

    let denom = (var_x * var_y).sqrt();
    if denom < f64::EPSILON {
        0.0
    } else {
        (cov / denom).clamp(-1.0, 1.0)
    }
}

/// Approximates the two-tailed p-value for a Spearman ρ using the t-distribution.
///
/// The test statistic `t = ρ√(n-2) / √(1-ρ²)` follows a t-distribution with
/// `n-2` degrees of freedom under H₀: ρ = 0. The approximation is accurate
/// for n > 10 and degrades gracefully for smaller samples.
///
/// The CDF is approximated via the regularised incomplete beta function
/// using a continued-fraction expansion (Abramowitz & Stegun 26.5.8).
fn spearman_p_value(rho: f64, n: usize) -> f64 {
    if n <= 2 {
        return 1.0;
    }
    let df = (n - 2) as f64;
    let t = rho * (df / (1.0 - rho * rho).max(f64::EPSILON)).sqrt();
    let x = df / (df + t * t);
    // Two-tailed p-value = I_x(df/2, 1/2).
    regularised_incomplete_beta(x, df / 2.0, 0.5)
}

/// Regularised incomplete beta function I_x(a, b) via continued-fraction expansion.
///
/// Used exclusively for the p-value approximation. Accurate to ~1e-7 for the
/// parameter ranges encountered in Spearman p-value computation.
fn regularised_incomplete_beta(x: f64, a: f64, b: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    // Use the symmetry relation when x > (a+1)/(a+b+2) for better convergence.
    if x > (a + 1.0) / (a + b + 2.0) {
        return 1.0 - regularised_incomplete_beta(1.0 - x, b, a);
    }

    let log_beta = ln_beta(a, b);
    let front = (x.powf(a) * (1.0 - x).powf(b)) / a;
    let cf = beta_continued_fraction(x, a, b);
    (front * cf * (-log_beta).exp()).clamp(0.0, 1.0)
}

/// Lentz's continued-fraction algorithm for the incomplete beta function.
fn beta_continued_fraction(x: f64, a: f64, b: f64) -> f64 {
    const MAX_ITER: usize = 200;
    const EPS: f64 = 1e-10;

    let mut c = 1.0f64;
    let mut d = 1.0 - (a + b) / (a + 1.0) * x;
    if d.abs() < f64::MIN_POSITIVE {
        d = f64::MIN_POSITIVE;
    }
    d = 1.0 / d;
    let mut h = d;

    for m in 1..=MAX_ITER {
        let m = m as f64;
        // Even step.
        let num_even = m * (b - m) * x / ((a + 2.0 * m - 1.0) * (a + 2.0 * m));
        d = 1.0 + num_even * d;
        if d.abs() < f64::MIN_POSITIVE {
            d = f64::MIN_POSITIVE;
        }
        c = 1.0 + num_even / c;
        if c.abs() < f64::MIN_POSITIVE {
            c = f64::MIN_POSITIVE;
        }
        d = 1.0 / d;
        h *= d * c;

        // Odd step.
        let num_odd = -(a + m) * (a + b + m) * x / ((a + 2.0 * m) * (a + 2.0 * m + 1.0));
        d = 1.0 + num_odd * d;
        if d.abs() < f64::MIN_POSITIVE {
            d = f64::MIN_POSITIVE;
        }
        c = 1.0 + num_odd / c;
        if c.abs() < f64::MIN_POSITIVE {
            c = f64::MIN_POSITIVE;
        }
        d = 1.0 / d;
        let delta = d * c;
        h *= delta;

        if (delta - 1.0).abs() < EPS {
            break;
        }
    }
    h
}

/// Natural log of the beta function: ln B(a, b) = ln Γ(a) + ln Γ(b) - ln Γ(a+b).
fn ln_beta(a: f64, b: f64) -> f64 {
    use crate::poisson::ln_gamma;
    ln_gamma(a) + ln_gamma(b) - ln_gamma(a + b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perfect_positive_correlation() {
        let points: Vec<(f64, f64)> = (1..=10).map(|i| (i as f64, i as f64)).collect();
        let rho = spearman_rho(&points);
        assert!((rho - 1.0).abs() < 1e-9, "expected ρ ≈ 1.0, got {rho}");
    }

    #[test]
    fn p_value_matches_reference() {
        // Reference values from scipy.stats (t-distribution, two-tailed).
        let cases = [(0.5, 20, 0.0248), (0.3, 30, 0.1072), (0.8, 10, 0.0055)];
        for (rho, n, expected) in cases {
            let p = spearman_p_value(rho, n);
            assert!(
                (p - expected).abs() < 5e-4,
                "rho={rho} n={n}: expected p≈{expected}, got {p}"
            );
        }
    }

    #[test]
    fn benjamini_hochberg_matches_reference() {
        // R: p.adjust(c(0.01, 0.04, 0.03, 0.005), "BH").
        let q = benjamini_hochberg(&[0.01, 0.04, 0.03, 0.005]);
        let expected = [0.02, 0.04, 0.04, 0.02];
        for (q, e) in q.iter().zip(expected) {
            assert!((q - e).abs() < 1e-9, "{q} vs {e}");
        }
        assert!(benjamini_hochberg(&[]).is_empty());
    }

    #[test]
    fn the_interval_holds_rho_and_narrows_with_more_mrs() {
        let [lo, hi] = fisher_ci(0.5, 20).expect("enough MRs");
        assert!(lo < 0.5 && 0.5 < hi);
        let [lo2, hi2] = fisher_ci(0.5, 200).expect("enough MRs");
        assert!(hi2 - lo2 < hi - lo);
        assert!(fisher_ci(0.5, 3).is_none());
    }

    #[test]
    fn a_link_carried_by_size_goes_at_equal_size() {
        // x and y both follow z, nothing else: no link left at equal z.
        let r = partial(0.64, 0.8, 0.8).expect("defined");
        assert!(r.abs() < 1e-9, "{r}");
        // x and y unrelated to z: the link stays whole.
        assert!((partial(0.5, 0.0, 0.0).expect("defined") - 0.5).abs() < 1e-9);
    }

    fn metric(id: usize, size: u32, files: u32, notes: u32, hours: f64) -> PerMrMetrics {
        PerMrMetrics {
            mr_id: id.to_string(),
            title: format!("MR {id}"),
            project_id: "1".into(),
            author: "a".into(),
            milestone: None,
            trigger: crate::snapshot::SnapshotTrigger::OnMerge,
            cycle_time_hours: Some(hours),
            cycle_time_calendar_hours: Some(hours),
            draft_hours: Some(0.0),
            ready_to_merge_hours: Some(hours),
            diff_size: size,
            files_changed: files,
            reviewers_count: 1,
            diff_difficulty: None,
            user_notes_count: notes,
            commits_count: 1,
            pipeline_failure_rate: None,
            comment_density: None,
        }
    }

    #[test]
    fn files_and_comments_that_only_follow_size_read_as_mostly_size() {
        // Files and comments both grow with the size, with their own noise.
        let metrics: Vec<PerMrMetrics> = (0..40)
            .map(|i| {
                let size = 10 * (i as u32 + 1);
                let files = size / 10 + [0, 3, 1, 4][i % 4];
                let notes = size / 10 + [2, 0, 4, 1][(i / 2) % 4];
                metric(i, size, files, notes, 1.0)
            })
            .collect();
        let all = compute_all_correlations(&metrics);
        let files = all
            .iter()
            .find(|r| r.pair == MetricPair::FilesChangedVsComments)
            .expect("computed");
        assert!(files.rho > 0.8 && files.q_value.is_some());
        assert_eq!(files.reading(), CorrelationReading::MostlySize);
        assert_eq!(files.points.len(), 40);
        let size = all
            .iter()
            .find(|r| r.pair == MetricPair::DiffSizeVsComments)
            .expect("computed");
        assert!(size.at_equal_size.is_none());
        assert_eq!(size.reading(), CorrelationReading::Holds);
    }

    #[test]
    fn perfect_negative_correlation() {
        let points: Vec<(f64, f64)> = (1..=10).map(|i| (i as f64, (11 - i) as f64)).collect();
        let rho = spearman_rho(&points);
        assert!((rho + 1.0).abs() < 1e-9, "expected ρ ≈ -1.0, got {rho}");
    }

    #[test]
    fn rank_ties_handled() {
        // All x values identical → ρ should be 0 (no rank variation on x).
        let points: Vec<(f64, f64)> = vec![(1.0, 1.0), (1.0, 2.0), (1.0, 3.0)];
        let rho = spearman_rho(&points);
        assert_eq!(rho, 0.0);
    }

    #[test]
    fn strength_classification() {
        assert_eq!(
            CorrelationStrength::from_rho(0.05),
            CorrelationStrength::Negligible
        );
        assert_eq!(
            CorrelationStrength::from_rho(0.20),
            CorrelationStrength::Weak
        );
        assert_eq!(
            CorrelationStrength::from_rho(0.40),
            CorrelationStrength::Moderate
        );
        assert_eq!(
            CorrelationStrength::from_rho(0.60),
            CorrelationStrength::Strong
        );
        assert_eq!(
            CorrelationStrength::from_rho(0.80),
            CorrelationStrength::VeryStrong
        );
        // Negative values mirror positive.
        assert_eq!(
            CorrelationStrength::from_rho(-0.65),
            CorrelationStrength::Strong
        );
    }
}
