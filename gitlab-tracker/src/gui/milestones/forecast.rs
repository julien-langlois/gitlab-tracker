//! Will the milestone make its date: the weekly pace and a Monte Carlo forecast.

use super::super::availability::Strength;
use super::*;

/// The weeks the forecast draws from.
pub const WEEKS: usize = 8;

/// The weeks of history a forecast needs at least.
pub(super) const MIN_WEEKS: usize = 3;

/// The MRs merged in each of the last [`WEEKS`] weeks, the oldest first,
/// from the first week with a merge. The project's merges when they were read
/// (`overview`: every MR, tracked or not, the team's real pace), else those of
/// the tracked MRs. The weeks before the first merge are weeks nothing is
/// known of, not weeks without work: drawn as zeros they would slow the
/// forecast down for no reason.
///
/// Merges, not arrivals on the last branch: production gets MRs in batches at
/// release time, so its weeks say when releases happen, not how fast the work
/// is done.
pub fn weekly_merges(
    app: &App,
    overview: Option<&crate::gitlab_detail::ProjectOverview>,
    now: DateTime<Utc>,
) -> Vec<u32> {
    let mut weeks = vec![0_u32; WEEKS];
    // A history still being read for the first time has only its oldest weeks.
    let project: Vec<&str> = overview
        .filter(|o| o.merges.is_current(now))
        .map(|o| o.merges.merged.values().map(String::as_str).collect())
        .unwrap_or_default();
    let dates: Vec<&str> = if project.is_empty() {
        app.mrs
            .iter()
            .filter(|mr| mr.state == GitlabMrState::Merged)
            .filter_map(|mr| mr.merged_at.as_deref())
            .collect()
    } else {
        project
    };
    for at in dates {
        let Some(at) = board::parse_time(at) else {
            continue;
        };
        let ago = (now - at).num_days();
        if (0..(WEEKS as i64 * 7)).contains(&ago) {
            weeks[WEEKS - 1 - (ago / 7) as usize] += 1;
        }
    }
    let first = weeks.iter().position(|n| *n > 0).unwrap_or(WEEKS);
    weeks.split_off(first)
}

/// A past week with less of the team there says nothing of its pace.
const MIN_STRENGTH: f64 = 0.25;

/// What a forecast draws from: the weeks of merges, and how much of the team
/// was and will be there (`None`: not counted).
#[derive(Debug, Clone, Default)]
pub struct Pace {
    /// See [`weekly_merges`].
    pub weekly: Vec<u32>,
    pub strength: Option<std::rc::Rc<Strength>>,
}

impl Pace {
    /// The shown project's, its absences read for it.
    pub fn read(
        g: &mut GuiApp,
        ctx: &egui::Context,
        overview: Option<&crate::gitlab_detail::ProjectOverview>,
        now: DateTime<Utc>,
    ) -> Pace {
        Pace {
            weekly: weekly_merges(&g.app, overview, now),
            strength: super::super::availability::strength(g, ctx),
        }
    }

    /// The same, the team whole every week.
    pub(super) fn whole(&self) -> Pace {
        Pace {
            weekly: self.weekly.clone(),
            strength: None,
        }
    }

    /// The MRs a whole team would have merged each of the weeks. The weeks
    /// hardly anyone worked are left out, as long as enough others are known.
    pub fn drawn(&self) -> Vec<f64> {
        let Some(strength) = &self.strength else {
            return self.weekly.iter().map(|n| f64::from(*n)).collect();
        };
        let weeks: Vec<(f64, f64)> = self
            .weekly
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let there = strength.past(self.weekly.len() - 1 - i);
                (f64::from(*n) / there.max(MIN_STRENGTH), there)
            })
            .collect();
        let worked = weeks.iter().filter(|w| w.1 >= MIN_STRENGTH).count();
        weeks
            .into_iter()
            .filter(|w| worked < MIN_WEEKS || w.1 >= MIN_STRENGTH)
            .map(|w| w.0)
            .collect()
    }

    /// A whole team's usual week: the mean of [`Self::drawn`]; `None` with
    /// fewer than [`MIN_WEEKS`] weeks to draw from.
    #[cfg_attr(not(feature = "stats"), allow(dead_code))]
    pub fn usual(&self) -> Option<f64> {
        let weeks = self.drawn();
        (weeks.len() >= MIN_WEEKS).then(|| weeks.iter().sum::<f64>() / weeks.len() as f64)
    }

    /// The share of the team there `week` weeks ahead.
    pub fn coming(&self, week: i64) -> f64 {
        self.strength
            .as_ref()
            .map_or(1.0, |s| s.coming(week as usize))
    }
}

/// The MRs merged a week, on the last four weeks of `weekly` (fewer when the
/// history is shorter).
pub(super) fn pace_of(weekly: &[u32]) -> f64 {
    let recent = &weekly[weekly.len().saturating_sub(4)..];
    f64::from(recent.iter().sum::<u32>()) / recent.len().max(1) as f64
}

/// The MRs of `m` not merged yet: what the forecast waits for.
pub(super) fn left_to_merge(m: &Milestone) -> usize {
    m.items
        .iter()
        .filter(|i| !matches!(i.stand, Stand::Delivered | Stand::OnTheWay))
        .count()
}

/// When a milestone will be done, from a Monte Carlo simulation: weeks drawn
/// at random from the recent ones until what is left is delivered, many
/// times over.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Forecast {
    /// Half the runs were done by then.
    pub p50: Option<NaiveDate>,
    /// 85 % of them were: the date to commit to.
    pub p85: Option<NaiveDate>,
    /// The share of the runs done by the due date.
    pub chance: Option<f64>,
}

/// Runs of the simulation.
pub(super) const RUNS: usize = 2000;

/// A small, seeded random generator: the same forecast on every frame.
pub(super) struct XorShift(u64);

impl XorShift {
    pub(super) fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

/// When every MR of `m` is merged, at the `pace` of the last weeks.
pub fn forecast(m: &Milestone, pace: &Pace, now: DateTime<Utc>) -> Forecast {
    let today = now.date_naive();
    if left_to_merge(m) == 0 {
        return Forecast {
            p50: Some(today),
            p85: Some(today),
            chance: m.due.map(|_| 1.0),
        };
    }
    let Some(days) = simulate(m, pace) else {
        return Forecast::default();
    };
    let at = |p: f64| {
        let d = days[((days.len() - 1) as f64 * p).round() as usize];
        (d < 104 * 7).then(|| today + Duration::days(d))
    };
    Forecast {
        p50: at(0.5),
        p85: at(0.85),
        // A due date already past has no chance left to tell: the dates say
        // how late.
        chance: m.due.filter(|due| *due >= today).map(|due| {
            let within = (due - today).num_days();
            days.iter().filter(|d| **d <= within).count() as f64 / days.len() as f64
        }),
    }
}

/// The days from today each run took to merge what is left of `m`, sorted;
/// `None` with fewer than [`MIN_WEEKS`] weeks of merges to draw from.
pub(super) fn simulate(m: &Milestone, pace: &Pace) -> Option<Vec<i64>> {
    let seed = m.title.bytes().fold(0x9E37_79B9_7F4A_7C15_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3)
    });
    simulate_left(left_to_merge(m) as f64, pace, seed, RUNS)
}

/// The days from today each of `runs` runs took to merge `left` MRs at
/// `pace`, sorted; `None` with fewer than [`MIN_WEEKS`] weeks of merges to
/// draw from. The same `seed`, the same runs.
pub fn simulate_left(left: f64, pace: &Pace, seed: u64, runs: usize) -> Option<Vec<i64>> {
    let weekly = pace.drawn();
    if weekly.len() < MIN_WEEKS || weekly.iter().all(|n| *n == 0.0) {
        return None;
    }
    let mut rng = XorShift(seed | 1);
    let mut days: Vec<i64> = (0..runs)
        .map(|_| {
            let mut done = 0.0;
            let mut week = 0_i64;
            // Two years at most: past that, it is no forecast.
            while week < 104 {
                // A whole team's week, for the part of it that is there.
                let drawn = weekly[(rng.next() % weekly.len() as u64) as usize] * pace.coming(week);
                // Sums of fractions: a hair under the count is the count.
                if done + drawn >= left - 1e-9 && drawn > 0.0 {
                    // Within the week, in proportion to what was left.
                    let share = ((left - done) / drawn).clamp(0.0, 1.0);
                    return week * 7 + (share * 7.0 - 1e-9).ceil() as i64;
                }
                done += drawn;
                week += 1;
            }
            week * 7
        })
        .collect();
    days.sort_unstable();
    Some(days)
}

/// How many MRs each of `runs` runs merged in the next `days` days at
/// `pace` (a part week in proportion), sorted; `None` as
/// [`simulate_left`].
#[cfg_attr(not(feature = "stats"), allow(dead_code))]
pub fn merged_within(days: i64, pace: &Pace, seed: u64, runs: usize) -> Option<Vec<f64>> {
    let weekly = pace.drawn();
    if weekly.len() < MIN_WEEKS || days < 0 {
        return None;
    }
    let mut rng = XorShift(seed | 1);
    let mut counts: Vec<f64> = (0..runs)
        .map(|_| {
            let mut done = 0.0;
            let mut left = days as f64 / 7.0;
            let mut week = 0_i64;
            while left > 0.0 {
                let drawn = weekly[(rng.next() % weekly.len() as u64) as usize] * pace.coming(week);
                done += drawn * left.min(1.0);
                left -= 1.0;
                week += 1;
            }
            done
        })
        .collect();
    counts.sort_by(f64::total_cmp);
    Some(counts)
}

/// The inspector's forecast: the share of the simulations done by the end of
/// each coming week, the due date's week marked, and the 50 / 85 / 95 % dates.
pub(super) fn forecast_section(
    ui: &mut Ui,
    theme: &Theme,
    m: &Milestone,
    pace: &Pace,
    now: DateTime<Utc>,
) {
    let Some(days) = simulate(m, pace) else {
        return;
    };
    let today = now.date_naive();
    let f = forecast(m, pace, now);
    board::section(
        ui,
        theme,
        tl("Forecast"),
        &tf("{runs} simulations", &[("runs", &RUNS.to_string())]),
        |ui| {
            let p95 = days[((days.len() - 1) as f64 * 0.95).round() as usize];
            let weeks = ((p95 + 6) / 7).clamp(1, 16) as usize;
            // Every run done within the week: one full bar says nothing, the
            // dates under it do.
            if weeks > 1 {
                let due_week = m
                    .due
                    .map(|d| ((d - today).num_days() as f64 / 7.0).ceil() as i64);
                let (area, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 92.0), Sense::hover());
                let slot = area.width() / weeks as f32;
                for w in 0..weeks {
                    let end = (w as i64 + 1) * 7;
                    let share =
                        days.iter().filter(|d| **d <= end).count() as f32 / days.len() as f32;
                    let h = (area.height() - 18.0) * share;
                    let bar = Rect::from_min_max(
                        egui::pos2(
                            area.left() + w as f32 * slot + 2.0,
                            area.bottom() - 16.0 - h,
                        ),
                        egui::pos2(
                            area.left() + (w as f32 + 1.0) * slot - 2.0,
                            area.bottom() - 16.0,
                        ),
                    );
                    let in_time = due_week.is_none_or(|d| (w as i64) < d.max(0));
                    let color = if in_time {
                        theme.tones.green.fg
                    } else {
                        theme.tones.amber.fg
                    };
                    ui.painter()
                        .rect_filled(bar, CornerRadius::same(2), color.gamma_multiply(0.8));
                    ui.interact(
                        Rect::from_min_max(egui::pos2(bar.left(), area.top()), bar.max),
                        ui.scope_id().with(("forecast_week", w)),
                        Sense::hover(),
                    )
                    .rich(forecast_week_tip(theme, &days, w, today, m.due, color));
                    if w % (weeks / 4).max(1) == 0 {
                        board::paint_text(
                            ui,
                            egui::pos2(bar.center().x, area.bottom() - 6.0),
                            Align2::CENTER_CENTER,
                            &tf("W{n}", &[("n", &(w + 1).to_string())]),
                            FontId::proportional(theme.text_size - 3.0),
                            theme.palette.text_muted,
                            slot * 2.0,
                        );
                    }
                }
                if let Some(d) = due_week.filter(|d| *d > 0 && (*d as usize) <= weeks) {
                    let x = area.left() + d as f32 * slot;
                    dashed(
                        ui,
                        egui::pos2(x, area.top()),
                        egui::pos2(x, area.bottom() - 14.0),
                        theme.tones.amber.fg,
                    );
                }
            }
            ui.add_space(8.0);
            let date = |d: Option<NaiveDate>| {
                d.map_or_else(|| board::dash().to_string(), crate::utils::day_text)
            };
            let p95_date = (p95 < 104 * 7).then(|| today + Duration::days(p95));
            let mut rows = vec![
                (tl("50 % sure by"), date(f.p50)),
                (tl("85 % sure by"), date(f.p85)),
                (tl("95 % sure by"), date(p95_date)),
            ];
            if let Some(c) = f.chance {
                rows.push((tl("Chance by the due date"), board::percent(c)));
            }
            board::facts(ui, theme, &rows);
        },
    );
}

/// One coming week of the forecast: the share of the simulations done in it
/// and by its end, and the due date when it falls in it.
fn forecast_week_tip(
    theme: &Theme,
    days: &[i64],
    w: usize,
    today: NaiveDate,
    due: Option<NaiveDate>,
    color: Color32,
) -> Tip {
    let end = (w as i64 + 1) * 7;
    let runs = days.len().max(1);
    let by_end = days.iter().filter(|d| **d <= end).count();
    let in_week = days.iter().filter(|d| **d > end - 7 && **d <= end).count();
    let first = today + Duration::days(end - 6);
    let last = today + Duration::days(end);
    let share = |n: usize| board::percent(n as f64 / runs as f64);
    let mut tip = Tip::new()
        .title(tf("W{n}", &[("n", &(w + 1).to_string())]))
        .subtitle(format!(
            "{} – {}",
            crate::utils::day_text(first),
            crate::utils::day_text(last)
        ))
        .stat(
            Stat::new(tl("Done that week"), share(in_week))
                .square(color)
                .note(tn(in_week as u64, "{n} simulation", "{n} simulations")),
        )
        .stat(Stat::new(tl("Done by its end"), share(by_end)).strong());
    if let Some(due) = due.filter(|d| *d >= first && *d <= last) {
        tip = tip.stat(
            Stat::new(tl("Due date"), crate::utils::day_text(due)).dash(theme.tones.amber.fg),
        );
    } else if due.is_some_and(|d| d < first) {
        tip = tip.note(tl("After the due date."));
    }
    tip
}

/// When the milestone can be promised: the forecast's 85 % date.
pub(super) fn projection(m: &Milestone, pace: &Pace, now: DateTime<Utc>) -> Option<NaiveDate> {
    forecast(m, pace, now).p85
}
