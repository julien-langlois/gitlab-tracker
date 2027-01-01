//! The lines under the Overview's figures: the window period by period (week by
//! week, or month by month over a long window), each point in its card's unit
//! (the throughput per week, the medians in hours, the failure rate in %), and
//! the open MRs under the backlog's count.

use super::*;
use crate::gui::board::Spark;
use chrono::{DateTime, Datelike, Local, Utc};
use gitlab_tracker_stats::{SeriesStep, StatPeriod, StatSeries};

/// The lines of the Overview, each `None` when its figure has no point.
pub(super) struct Sparks {
    /// The merges added up period by period: the card's total as it grew.
    pub(super) merged: Option<Spark>,
    pub(super) throughput: Option<Spark>,
    pub(super) cycle: Option<Spark>,
    pub(super) ready: Option<Spark>,
    pub(super) failures: Option<Spark>,
    pub(super) open: Option<Spark>,
    /// Quality: the mean size of the MRs finished each period, and the share
    /// of them closed without a merge.
    pub(super) diff: Option<Spark>,
    pub(super) abandoned: Option<Spark>,
}

pub(super) fn local(at: &str) -> Option<DateTime<Local>> {
    at.parse::<DateTime<Utc>>()
        .ok()
        .map(|t| t.with_timezone(&Local))
}

/// "16/11", with the year when it is not this one.
pub(super) fn day(at: DateTime<Local>) -> String {
    if at.year() == Local::now().year() {
        at.format("%d/%m").to_string()
    } else {
        at.format("%d/%m/%y").to_string()
    }
}

/// A period's days, its last day included: "16/11 – 22/11".
fn range(p: &StatPeriod) -> String {
    match (local(&p.start), local(&p.end)) {
        (Some(start), Some(end)) => {
            let last = end - chrono::Duration::seconds(1);
            format!("{} – {}", day(start), day(last))
        }
        _ => String::new(),
    }
}

/// A period's days, as its tips say them.
pub(super) fn period_range(p: &StatPeriod) -> String {
    range(p)
}

/// A period's short name under a bar: its ISO week ("W47") week by week,
/// its month month by month.
pub(super) fn period_name(step: SeriesStep, p: &StatPeriod) -> String {
    let Some(last) = local(&p.end).map(|t| t - chrono::Duration::seconds(1)) else {
        return String::new();
    };
    match step {
        SeriesStep::Week => tf("W{n}", &[("n", &last.iso_week().week().to_string())]),
        SeriesStep::Month => crate::gui::widgets::month_short(last.month0() as usize).to_string(),
    }
}

/// Under the line's ends: the first period's start and the last one's end,
/// as days week by week, as months month by month.
fn ends(series: &StatSeries) -> (String, String) {
    let label = |at: Option<DateTime<Local>>| match (at, series.step) {
        (Some(at), SeriesStep::Week) => day(at),
        // With its year when it is not this one: a year back reads "Dec 2025".
        (Some(at), SeriesStep::Month) => {
            let month = crate::gui::widgets::month_short(at.month0() as usize);
            if at.year() == Local::now().year() {
                month.to_string()
            } else {
                format!("{month} {}", at.year())
            }
        }
        (None, _) => String::new(),
    };
    let first = label(series.periods.first().and_then(|p| local(&p.start)));
    let last = label(
        series
            .periods
            .last()
            .and_then(|p| local(&p.end))
            .map(|t| t - chrono::Duration::seconds(1)),
    );
    (first, last)
}

/// The periods of a series, for the tab's charts to mark the same one.
pub(super) fn keys(series: &StatSeries) -> Vec<linked::Key> {
    series
        .periods
        .iter()
        .enumerate()
        // A date that does not read: a key of its own, no other chart's.
        .map(|(i, p)| {
            local(&p.start).map_or(linked::Key::MIN + i as linked::Key, |at| {
                linked::key(at.date_naive())
            })
        })
        .collect()
}

/// The window's lines, from `series` (`None`: no line at all).
pub(super) fn sparks(theme: &Theme, series: Option<&StatSeries>) -> Sparks {
    let none = || Sparks {
        merged: None,
        throughput: None,
        cycle: None,
        ready: None,
        failures: None,
        open: None,
        diff: None,
        abandoned: None,
    };
    let Some(series) = series.filter(|s| s.periods.len() >= 2) else {
        return none();
    };
    let (first, last) = ends(series);
    let accent = theme.tones.blue.fg;
    let p90_color = theme.tones.purple.fg;
    let mrs = |n: usize| tn(n as u64, "{n} MR", "{n} MRs");
    // One figure's line: its value each period and what each point says, under
    // the period as the tooltip's title.
    let line = |value: &dyn Fn(&StatPeriod) -> Option<f64>,
                tip: &dyn Fn(&StatPeriod, Tip) -> Tip|
     -> Option<Spark> {
        let points: Vec<Option<f64>> = series.periods.iter().map(value).collect();
        points.iter().any(Option::is_some).then(|| Spark {
            points,
            keys: keys(series),
            first: first.clone(),
            last: last.clone(),
            tips: series
                .periods
                .iter()
                .map(|p| tip(p, Tip::new().title(range(p))))
                .collect(),
            color: accent,
            tail: None,
        })
    };
    // A median's line with its P90 dashed beside it, the tip saying both.
    let with_tail = |spark: Option<Spark>, p90: &dyn Fn(&StatPeriod) -> Option<f64>| {
        spark.map(|mut spark| {
            let points: Vec<Option<f64>> = series.periods.iter().map(p90).collect();
            for (tip, value) in spark.tips.iter_mut().zip(&points) {
                if let Some(h) = value {
                    *tip =
                        std::mem::take(tip).stat(Stat::new("P90", hours(Some(*h))).dash(p90_color));
                }
            }
            spark.tail = Some((points, p90_color));
            spark
        })
    };
    // A median of a period's merges, or why there is none.
    let median = |value: Option<f64>, n: usize, p: &StatPeriod, tip: Tip| match value {
        Some(h) => tip.stat(
            Stat::new(tl("Median"), hours(Some(h)))
                .dot(accent)
                .note(mrs(n)),
        ),
        None if p.merged == 0 => tip.note(tn(p.merged as u64, "{n} MR merged", "{n} MRs merged")),
        None => tip.note(tl("not kept yet")),
    };
    // The merges so far at each period's end.
    let totals: Vec<usize> = series
        .periods
        .iter()
        .scan(0, |total, p| {
            *total += p.merged;
            Some(*total)
        })
        .collect();
    let total_at = |p: &StatPeriod| {
        let i = series
            .periods
            .iter()
            .position(|q| std::ptr::eq(q, p))
            .unwrap_or(0);
        totals.get(i).copied().unwrap_or(0)
    };
    let closed_merged = |p: &StatPeriod, tip: Tip| {
        tip.stat(Stat::new(tl("Merged"), p.merged.to_string()))
            .stat(Stat::new(tl("Closed"), p.closed.to_string()))
    };
    Sparks {
        merged: line(&|p| Some(total_at(p) as f64), &|p, tip| {
            tip.stat(Stat::new(tl("Merged so far"), total_at(p).to_string()).dot(accent))
                .stat(Stat::new(tl("This period"), format!("+{}", p.merged)))
        }),
        throughput: line(&|p| Some(p.throughput_per_week), &|p, tip| {
            tip.stat(
                Stat::new(tl("Throughput"), per_week(p.throughput_per_week))
                    .dot(accent)
                    .note(mrs(p.merged)),
            )
        }),
        cycle: with_tail(
            line(&|p| p.cycle_time_median_hours, &|p, tip| {
                median(p.cycle_time_median_hours, p.cycle_time_sample_size, p, tip)
            }),
            &|p| p.cycle_time_p90_hours,
        ),
        ready: with_tail(
            line(&|p| p.ready_to_merge_median_hours, &|p, tip| {
                median(
                    p.ready_to_merge_median_hours,
                    p.ready_to_merge_sample_size,
                    p,
                    tip,
                )
            }),
            &|p| p.ready_to_merge_p90_hours,
        ),
        failures: line(
            &|p| p.pipeline_failure_rate,
            &|p, tip| match p.pipeline_failure_rate {
                Some(rate) => tip.stat(
                    Stat::new(tl("Failure rate"), percent(Some(rate)))
                        .dot(accent)
                        .note(tn(
                            p.pipeline_sample_size as u64,
                            "{n} MR with pipelines",
                            "{n} MRs with pipelines",
                        )),
                ),
                None => tip.note(tn(p.merged as u64, "{n} MR merged", "{n} MRs merged")),
            },
        ),
        open: line(&|p| Some(p.open_at_end as f64), &|p, tip| {
            tip.stat(Stat::new(tl("Open MRs"), p.open_at_end.to_string()).dot(accent))
        }),
        diff: line(&|p| p.avg_diff_size, &|p, tip| match p.avg_diff_size {
            Some(size) => tip.stat(
                Stat::new(
                    tl("Average size"),
                    tf("{n} lines", &[("n", &format!("{size:.0}"))]),
                )
                .dot(accent)
                .note(mrs(p.merged + p.closed)),
            ),
            None => tip.note(tl("No MR merged or closed")),
        }),
        abandoned: line(&|p| p.abandon_rate(), &|p, tip| match p.abandon_rate() {
            Some(rate) => closed_merged(
                p,
                tip.stat(Stat::new(tl("Abandon rate"), percent(Some(rate))).dot(accent)),
            ),
            None => tip.note(tl("No MR merged or closed")),
        }),
    }
}

/// The lead time to each other tracked branch period by period: its median
/// each period (a gap without an arrival), by branch name.
pub(super) fn promotion_sparks(theme: &Theme, series: Option<&StatSeries>) -> Vec<(String, Spark)> {
    let Some(series) = series.filter(|s| s.periods.len() >= 2) else {
        return Vec::new();
    };
    let (first, last) = ends(series);
    series
        .promotions
        .iter()
        .filter(|b| b.median_hours.iter().any(Option::is_some))
        .map(|b| {
            let tips = series
                .periods
                .iter()
                .zip(b.median_hours.iter().zip(&b.arrivals))
                .map(|(p, (median, n))| {
                    let tip = Tip::new().title(range(p));
                    match median {
                        Some(h) => tip.stat(
                            Stat::new(tl("Median"), hours(Some(*h)))
                                .dot(theme.tones.blue.fg)
                                .note(tn(*n as u64, "{n} MR", "{n} MRs")),
                        ),
                        None => tip.note(tl("No arrival")),
                    }
                })
                .collect();
            let spark = Spark {
                points: b.median_hours.clone(),
                keys: keys(series),
                first: first.clone(),
                last: last.clone(),
                tips,
                color: theme.tones.blue.fg,
                tail: None,
            };
            (b.branch.clone(), spark)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn period(start: &str, end: &str, merged: usize, cycle: Option<f64>) -> StatPeriod {
        StatPeriod {
            start: start.into(),
            end: end.into(),
            merged,
            throughput_per_week: merged as f64,
            cycle_time_median_hours: cycle,
            cycle_time_p90_hours: cycle,
            cycle_time_sample_size: merged,
            ready_to_merge_median_hours: None,
            ready_to_merge_p90_hours: None,
            ready_to_merge_sample_size: 0,
            pipeline_failure_rate: None,
            pipeline_sample_size: 0,
            open_at_end: 3,
            opened: 2,
            draft_median_hours: None,
            closed: 1,
            avg_diff_size: Some(40.0),
            large_share: None,
        }
    }

    #[test]
    fn a_period_is_named_by_its_iso_week_or_its_month() {
        // Mid-day: the same day in every time zone.
        let p = period("2026-11-16T12:00:00Z", "2026-11-22T12:00:00Z", 1, None);
        assert_eq!(period_name(SeriesStep::Week, &p), "W47");
        assert_eq!(
            period_name(SeriesStep::Month, &p),
            crate::gui::widgets::month_short(10)
        );
    }

    #[test]
    fn each_line_reads_in_its_cards_unit() {
        let theme = Theme::dark();
        let series = StatSeries {
            step: SeriesStep::Week,
            periods: vec![
                period(
                    "2026-11-30T12:00:00Z",
                    "2026-12-07T12:00:00Z",
                    2,
                    Some(30.0),
                ),
                period("2026-12-07T12:00:00Z", "2026-12-14T12:00:00Z", 0, None),
            ],
            promotions: Vec::new(),
        };
        let s = sparks(&theme, Some(&series));
        // Merged adds up: 2, then still 2.
        let merged = s.merged.expect("a merged line");
        assert_eq!(merged.points, vec![Some(2.0), Some(2.0)]);
        let tip = merged.tips[1].plain_text();
        assert!(tip.ends_with("+0"), "{tip}");
        let throughput = s.throughput.expect("a throughput line");
        assert_eq!(throughput.points, vec![Some(2.0), Some(0.0)]);
        // Per week, as its card, even at zero.
        let tip = throughput.tips[1].plain_text();
        assert!(tip.contains(&per_week(0.0)), "{tip}");
        // A week without a merge has no median: a gap, said in its tip.
        let cycle = s.cycle.expect("a cycle line");
        assert_eq!(cycle.points, vec![Some(30.0), None]);
        assert!(cycle.tips[0].plain_text().contains(&hours(Some(30.0))));
        // Abandoned in shares: 1 closed of 3 finished, then 1 of 1.
        let abandoned = s.abandoned.expect("an abandoned line");
        assert_eq!(abandoned.points[1], Some(1.0));
        assert!(s.diff.is_some());
        // Never recorded: no line.
        assert!(s.ready.is_none() && s.failures.is_none());
        assert_eq!(
            s.open.expect("an open line").points,
            vec![Some(3.0), Some(3.0)]
        );
        // A single period is no line.
        let one = StatSeries {
            step: SeriesStep::Month,
            periods: series.periods[..1].to_vec(),
            promotions: Vec::new(),
        };
        assert!(sparks(&theme, Some(&one)).throughput.is_none());
        // A branch's promotions: a gap where nothing arrived.
        let with = StatSeries {
            promotions: vec![gitlab_tracker_stats::BranchSeries {
                branch: "prod".into(),
                median_hours: vec![Some(5.0), None],
                arrivals: vec![2, 0],
            }],
            ..series
        };
        let branches = promotion_sparks(&theme, Some(&with));
        assert_eq!(branches.len(), 1);
        assert_eq!(branches[0].1.points, vec![Some(5.0), None]);
        assert!(branches[0].1.tips[1]
            .plain_text()
            .ends_with(tl("No arrival")));
    }
}
