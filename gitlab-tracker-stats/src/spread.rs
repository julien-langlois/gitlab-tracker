//! How far a figure can be trusted: the 95 % confidence interval of a median
//! by bootstrap, and a group's spread (P25, median, P75).

use serde::{Deserialize, Serialize};

use crate::aggregator::percentile;

/// Resamples of a bootstrap: enough for stable 2.5 / 97.5 percentiles, cheap
/// on a few hundred MRs.
const RESAMPLES: usize = 1000;

/// Below this many values, an interval says nothing.
pub const MIN_INTERVAL_SAMPLE: usize = 3;

/// A small, seeded random generator: the same interval for the same data,
/// recomputing the report does not move it.
pub(crate) struct XorShift(u64);

impl XorShift {
    pub(crate) fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    pub(crate) fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// An index below `n` (`n` > 0).
    pub(crate) fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// The 95 % confidence interval of the median of `sorted` (ascending), by
/// bootstrap: the 2.5th and 97.5th percentiles of the medians of resamples
/// drawn with replacement. `None` under [`MIN_INTERVAL_SAMPLE`] values.
pub fn median_interval(sorted: &[f64]) -> Option<[f64; 2]> {
    let n = sorted.len();
    if n < MIN_INTERVAL_SAMPLE {
        return None;
    }
    let seed = sorted.iter().fold(0x9E37_79B9_7F4A_7C15_u64, |h, v| {
        (h ^ v.to_bits()).wrapping_mul(0x100_0000_01B3)
    });
    let mut rng = XorShift::new(seed);
    let mut sample = vec![0.0; n];
    let mut medians: Vec<f64> = (0..RESAMPLES)
        .map(|_| {
            for slot in sample.iter_mut() {
                *slot = sorted[rng.below(n)];
            }
            sample.sort_by(f64::total_cmp);
            percentile(&sample, 50.0).unwrap_or(0.0)
        })
        .collect();
    medians.sort_by(f64::total_cmp);
    Some([percentile(&medians, 2.5)?, percentile(&medians, 97.5)?])
}

/// The spread of one group's values: how many, the middle half and the median.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spread {
    /// The group: a type (`bug`, `feature`, `chore`, empty for none) or a branch.
    pub key: String,
    pub count: usize,
    pub p25: f64,
    pub median: f64,
    pub p75: f64,
}

impl Spread {
    /// The spread of `values` under `key`; `None` without a value.
    pub fn of(key: impl Into<String>, mut values: Vec<f64>) -> Option<Self> {
        values.sort_by(f64::total_cmp);
        Some(Self {
            key: key.into(),
            count: values.len(),
            p25: percentile(&values, 25.0)?,
            median: percentile(&values, 50.0)?,
            p75: percentile(&values, 75.0)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_interval_holds_the_median_and_narrows_with_more_values() {
        let few: Vec<f64> = (1..=6).map(f64::from).collect();
        let many: Vec<f64> = (1..=60).map(|i| f64::from(i % 6 + 1)).collect();
        let mut many = many;
        many.sort_by(f64::total_cmp);
        let [low, high] = median_interval(&few).unwrap();
        assert!(low <= 3.5 && 3.5 <= high, "{low} {high}");
        let [l2, h2] = median_interval(&many).unwrap();
        assert!(h2 - l2 < high - low, "{l2}–{h2} against {low}–{high}");
        // The same data, the same interval.
        assert_eq!(median_interval(&few), median_interval(&few));
        assert_eq!(median_interval(&[1.0, 2.0]), None);
    }

    #[test]
    fn a_spread_has_its_quartiles() {
        let s = Spread::of("bug", vec![4.0, 1.0, 3.0, 2.0, 5.0]).unwrap();
        assert_eq!((s.count, s.p25, s.median, s.p75), (5, 2.0, 3.0, 4.0));
        assert!(Spread::of("x", Vec::new()).is_none());
    }
}
