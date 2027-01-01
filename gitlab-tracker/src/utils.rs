use crate::i18n::{tf, tl, tn};
use chrono::{DateTime, Utc};

/// Returns `true` when a GitLab display string belongs to the configured username.
///
/// GitLab user fields are rendered as `Full Name (@username)` in this application.
/// Matching on `@username` keeps the check stable when the display name changes.
pub fn matches_gitlab_username(display: &str, username: &str) -> bool {
    display.contains(format!("@{}", username).as_str())
}

/// Whether an MR waits for `username`'s review: open, not a draft, `username`
/// among its reviewers (display strings) and not among its current approvers.
pub fn awaiting_review_by(
    state: gitlab_tracker_core::GitlabMrState,
    mergeability: gitlab_tracker_core::MergeabilityStatus,
    reviewers: &[String],
    approved_by: &[String],
    username: &str,
) -> bool {
    state == gitlab_tracker_core::GitlabMrState::Opened
        && mergeability != gitlab_tracker_core::MergeabilityStatus::Draft
        && reviewers
            .iter()
            .any(|r| matches_gitlab_username(r, username))
        && !approved_by.iter().any(|a| a == username)
}

/// Since when `username` has been asked to review: their latest review request,
/// else the MR creation (requests made before the discussions were read); a
/// request made while the MR was a draft waits from its move to ready.
pub fn review_waiting_since(
    review: Option<&crate::models::ReviewActivity>,
    created_at: Option<&str>,
    username: &str,
) -> Option<DateTime<Utc>> {
    let asked = review
        .and_then(|r| r.review_requested_at.get(username))
        .map(String::as_str)
        .or(created_at)
        .and_then(parse_utc)?;
    Some(review.map_or(asked, |r| waits_from(r, asked)))
}

/// When a review asked at `asked` starts to wait: then, or when the MR was
/// put up for review if that came later. A review asked on a draft puts it up
/// for review, so the wait starts at the request.
pub fn waits_from(review: &crate::models::ReviewActivity, asked: DateTime<Utc>) -> DateTime<Utc> {
    review
        .up_for_review_at()
        .and_then(parse_utc)
        .map_or(asked, |up| up.max(asked))
}

fn parse_utc(at: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(at)
        .ok()
        .map(|at| at.with_timezone(&Utc))
}

/// Computes a fuzzy match score between a `query` and a `haystack` string.
///
/// The algorithm looks for all query characters in order inside `haystack`
/// (subsequence match) and scores the result based on three criteria:
///
/// 1. **Exact substring bonus** — the full query appears verbatim → highest score.
/// 2. **Prefix bonus** — every matched character is immediately followed by the next
///    one (consecutive run starting early in `haystack`).
/// 3. **Proximity penalty** — gaps between matched characters reduce the score.
///
/// Returns `None` when `query` is empty (caller should treat as "always matches")
/// or when no subsequence match is found (caller should treat as "no match").
/// Returns `Some(score)` in `[0.0, 1.0]` otherwise — higher is more relevant.
pub fn fuzzy_score(query: &str, haystack: &str) -> Option<f64> {
    if query.is_empty() {
        return None; // Caller decides: empty query always matches.
    }

    let q = query.to_lowercase();
    let h = haystack.to_lowercase();

    // Fast path: exact substring → maximum relevance.
    if h.contains(q.as_str()) {
        // Boost score based on how early the match appears (earlier = more relevant).
        let pos = h.find(q.as_str()).unwrap_or(0);
        let position_bonus = 1.0 - (pos as f64 / h.len() as f64).min(1.0);
        return Some(0.8 + 0.2 * position_bonus);
    }

    // Subsequence match: find each query char in order inside haystack.
    let q_chars: Vec<char> = q.chars().collect();
    let h_chars: Vec<char> = h.chars().collect();

    let mut q_idx = 0;
    let mut match_positions: Vec<usize> = Vec::with_capacity(q_chars.len());

    for (h_idx, &hc) in h_chars.iter().enumerate() {
        if q_idx < q_chars.len() && hc == q_chars[q_idx] {
            match_positions.push(h_idx);
            q_idx += 1;
        }
    }

    // All query characters must be present as a subsequence.
    if q_idx < q_chars.len() {
        return None;
    }

    // Score: reward consecutive runs, penalise large gaps.
    let (&first, &last) = (match_positions.first()?, match_positions.last()?);
    let total_span = last - first + 1;
    let matched = match_positions.len() as f64;
    let span = total_span as f64;

    // Compactness: ratio of matched chars to the span they occupy.
    let compactness = matched / span;

    // Position bonus: earlier first match → higher relevance.
    let first_pos = first as f64;
    let position_bonus = 1.0 - (first_pos / h_chars.len() as f64).min(1.0);

    // Combine: compactness weighted 70%, position 30%, capped at 0.79
    // so subsequence matches always rank below exact substring matches.
    let score = (0.7 * compactness + 0.3 * position_bonus) * 0.79;
    Some(score.clamp(0.0, 0.79))
}

/// A day as the window shows it: "Fri 27/11", or "27/11/2025" when it is
/// neither this year nor within six months (in January, last December reads as
/// well without its year). Text meant to be pasted elsewhere (reports, notes) keeps ISO
/// dates instead.
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub fn day_text(day: chrono::NaiveDate) -> String {
    day_text_at(day, chrono::Local::now().date_naive())
}

#[cfg_attr(not(feature = "gui"), allow(dead_code))]
fn day_text_at(day: chrono::NaiveDate, today: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    if day.year() == today.year() || (day - today).num_days().abs() <= 180 {
        format!(
            "{} {}",
            crate::snooze::weekday_short(day.weekday()),
            day.format("%d/%m")
        )
    } else {
        day.format("%d/%m/%Y").to_string()
    }
}

/// A moment in the machine's zone, as the window shows it: "Fri 27/11 09:00",
/// or "27/11/2025 09:00" when [`day_text`] writes the year.
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub fn moment_text(at: DateTime<Utc>) -> String {
    let local = at.with_timezone(&chrono::Local);
    format!("{} {}", day_text(local.date_naive()), local.format("%H:%M"))
}

/// Formats an ISO 8601 timestamp string into a human-readable relative date label.
///
/// Returns English labels such as "just now", "5 min ago", "yesterday", "3 days ago",
/// "2 months ago", or their future counterparts ("in 3 days", "next week").
/// Falls back to a compact absolute date ("2024-06-01 14:32:00") when the timestamp
/// cannot be parsed.
pub fn format_relative_date(iso: &str) -> String {
    let Ok(dt) = iso.parse::<DateTime<Utc>>() else {
        // Graceful fallback: show a compact absolute date (drop sub-seconds and TZ).
        return iso.get(..19).unwrap_or(iso).replace('T', " ");
    };

    let now = Utc::now();
    let diff = now.signed_duration_since(dt);
    let secs = diff.num_seconds();
    let minutes = diff.num_minutes();
    let hours = diff.num_hours();
    let days = diff.num_days();

    // Handle future dates (e.g. milestone due dates in the future).
    if secs < 0 {
        let future_diff = dt.signed_duration_since(now);
        let future_days = future_diff.num_days();
        let future_hours = future_diff.num_hours();
        let future_minutes = future_diff.num_minutes();
        let future_secs = future_diff.num_seconds();

        let future_months = future_days / 30;
        let future_years = future_days / 365;

        let n = |n: i64| n.unsigned_abs();
        return match (future_secs, future_minutes, future_hours, future_days) {
            (s, _, _, _) if s < 60 => tl("just now").to_string(),
            (_, m, _, _) if m < 60 => tn(n(m), "in {n} min", "in {n} min"),
            (_, _, h, _) if h < 24 => tn(n(h), "in {n} h", "in {n} h"),
            (_, _, _, 1) => tl("tomorrow").to_string(),
            (_, _, _, d) if d < 7 => tn(n(d), "in {n} day", "in {n} days"),
            (_, _, _, d) if d < 14 => tl("next week").to_string(),
            (_, _, _, d) if d < 30 => tn(n(d / 7), "in {n} week", "in {n} weeks"),
            (_, _, _, d) if d < 60 => tl("in about a month").to_string(),
            _ if future_years >= 1 => tn(n(future_years), "in {n} year", "in {n} years"),
            _ => tn(n(future_months), "in {n} month", "in {n} months"),
        };
    }

    let months = days / 30;
    let years = days / 365;

    let n = |n: i64| n.unsigned_abs();
    match (secs, minutes, hours, days) {
        (s, _, _, _) if s < 60 => tl("just now").to_string(),
        (_, m, _, _) if m < 60 => tn(n(m), "{n} min ago", "{n} min ago"),
        (_, _, h, _) if h < 24 => tn(n(h), "{n} h ago", "{n} h ago"),
        (_, _, _, 1) => tl("yesterday").to_string(),
        (_, _, _, d) if d < 7 => tn(n(d), "{n} day ago", "{n} days ago"),
        (_, _, _, d) if d < 14 => tl("last week").to_string(),
        (_, _, _, d) if d < 30 => tn(n(d / 7), "{n} week ago", "{n} weeks ago"),
        (_, _, _, d) if d < 60 => tl("about a month ago").to_string(),
        _ if years >= 1 => tn(n(years), "{n} year ago", "{n} years ago"),
        _ => tn(n(months), "{n} month ago", "{n} months ago"),
    }
}

impl DurationError {
    /// The message in the window's language (the `Display` text stays English).
    pub fn translated(&self) -> String {
        match self {
            Self::InvalidHours(s) => tf("Invalid hours in \"{value}\"", &[("value", s)]),
            Self::InvalidMinutes(s) => tf("Invalid minutes in \"{value}\"", &[("value", s)]),
            Self::NotPositive => tl("Duration must be greater than zero").to_string(),
            Self::Unrecognised(s) => tf(
                "Unrecognised format \"{value}\". Try: 1h30, 90m, 1.5h",
                &[("value", s)],
            ),
        }
    }
}

/// Why a Log Time duration was rejected; the message is shown in the popup.
#[derive(Debug, PartialEq, thiserror::Error)]
pub enum DurationError {
    #[error("Invalid hours in \"{0}\"")]
    InvalidHours(String),
    #[error("Invalid minutes in \"{0}\"")]
    InvalidMinutes(String),
    #[error("Duration must be greater than zero")]
    NotPositive,
    #[error("Unrecognised format \"{0}\". Try: 1h30, 90m, 1.5h")]
    Unrecognised(String),
}

/// Parses a human-readable duration string into a number of hours (f32).
///
/// Accepted formats (case-insensitive):
/// - `"1h30"`, `"1h30m"` → 1.5
/// - `"90m"`, `"90"` (bare number treated as minutes) → 1.5
/// - `"1.5h"`, `"1,5h"` → 1.5
/// - `"2h"` → 2.0
///
/// Fails when the format is not recognised or when the result is zero / negative.
pub fn parse_duration_to_hours(input: &str) -> Result<f32, DurationError> {
    let s = input.trim().to_lowercase().replace(',', ".");
    let positive = |hours: f32| {
        if hours.is_finite() && hours > 0.0 {
            Ok(hours)
        } else {
            Err(DurationError::NotPositive)
        }
    };
    let invalid_minutes = |_| DurationError::InvalidMinutes(input.to_string());

    // Pattern: "1h30m" or "1h30" — hours and optional minutes
    if let Some(h_pos) = s.find('h') {
        let hours_part = &s[..h_pos];
        let minutes_part = s[h_pos + 1..].trim_end_matches('m');

        let hours: f32 = hours_part
            .parse()
            .map_err(|_| DurationError::InvalidHours(input.to_string()))?;
        let minutes: f32 = if minutes_part.is_empty() {
            0.0
        } else {
            minutes_part.parse().map_err(invalid_minutes)?
        };
        return positive(hours + minutes / 60.0);
    }

    // Pattern: "90m" — plain minutes
    if let Some(stripped) = s.strip_suffix('m') {
        let minutes: f32 = stripped.parse().map_err(invalid_minutes)?;
        return positive(minutes / 60.0);
    }

    // Pattern: bare number — treated as minutes
    if let Ok(minutes) = s.parse::<f32>() {
        return positive(minutes / 60.0);
    }

    Err(DurationError::Unrecognised(input.to_string()))
}

/// Builds `git clone -b <branch> git@<host>:<path>.git` from an MR web URL
/// (`https://gitlab.example.com/group/project/-/merge_requests/42`).
///
/// Handles `http://` as well as `https://`, and drops an explicit HTTP port: the
/// SSH port is unrelated (use an `~/.ssh/config` entry for non-standard ones).
pub fn git_clone_command(web_url: &str, source_branch: &str) -> String {
    let project_url = web_url.split("/-/").next().unwrap_or_default();
    let without_scheme = project_url
        .strip_prefix("https://")
        .or_else(|| project_url.strip_prefix("http://"))
        .unwrap_or(project_url);
    let (host, path) = without_scheme
        .split_once('/')
        .unwrap_or((without_scheme, ""));
    let host = host.split(':').next().unwrap_or(host);
    format!("git clone -b {source_branch} git@{host}:{path}.git")
}

/// Disables mouse capture and restores the terminal (raw mode, alternate screen).
pub fn restore_terminal() {
    let _ = crossterm::execute!(std::io::stdout(), crossterm::event::DisableMouseCapture);
    ratatui::restore();
}

/// Restores the terminal when dropped, so an early `?` return in the event loop
/// never leaves the shell in raw mode with mouse capture on.
pub struct TerminalGuard;

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        restore_terminal();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_reads_with_its_weekday_this_year_and_its_year_otherwise() {
        let d = |y, m, day| chrono::NaiveDate::from_ymd_opt(y, m, day).unwrap();
        let today = d(2026, 11, 26);
        // Another test may install a translator: the weekday in its language.
        let fri = crate::snooze::weekday_short(chrono::Weekday::Fri);
        assert_eq!(day_text_at(d(2026, 11, 27), today), format!("{fri} 27/11"));
        assert_eq!(day_text_at(d(2025, 12, 31), today), "31/12/2025");
        // Just over New Year, the day is enough.
        let january = d(2027, 1, 1);
        assert_eq!(
            day_text_at(d(2026, 11, 27), january),
            format!("{fri} 27/11")
        );
        assert_eq!(day_text_at(d(2026, 6, 1), january), "01/06/2026");
    }

    #[test]
    fn fuzzy_score_ranks_substrings_over_scattered_letters_and_handles_any_text() {
        let exact = fuzzy_score("cache", "Fix the cache").unwrap();
        let scattered = fuzzy_score("fxc", "Fix the cache").unwrap();
        assert!(exact > scattered, "{exact} vs {scattered}");
        assert!(fuzzy_score("déj", "Mise à jour du déjà-vu").is_some());
        assert!(fuzzy_score("mjv", "Mise à jour du déjà-vu").is_some());
        assert!(fuzzy_score("中文", "修复中文翻译").is_some());
        assert!(fuzzy_score("xyz", "Fix the cache").is_none());
        assert!(fuzzy_score("", "anything").is_none());
        assert!(fuzzy_score("a", "").is_none());
    }

    #[test]
    fn review_queue_keeps_open_unapproved_reviews_requested_from_me() {
        use gitlab_tracker_core::{GitlabMrState::*, MergeabilityStatus::*};
        let reviewers = ["Me (@me)".to_string(), "Bob (@bob)".to_string()];
        let none: [String; 0] = [];
        assert!(awaiting_review_by(
            Opened,
            NotApproved,
            &reviewers,
            &none,
            "me"
        ));
        assert!(awaiting_review_by(
            Opened,
            NotApproved,
            &reviewers,
            &["bob".into()],
            "me"
        ));
        assert!(!awaiting_review_by(
            Opened,
            Mergeable,
            &reviewers,
            &["me".into()],
            "me"
        ));
        assert!(!awaiting_review_by(Opened, Draft, &reviewers, &none, "me"));
        assert!(!awaiting_review_by(
            Merged,
            NotApproved,
            &reviewers,
            &none,
            "me"
        ));
        assert!(!awaiting_review_by(
            Opened,
            NotApproved,
            &reviewers[1..],
            &none,
            "me"
        ));

        let mut review = crate::models::ReviewActivity::default();
        review
            .review_requested_at
            .insert("me".into(), "2026-09-02T10:00:00+02:00".into());
        let since = |r, created| review_waiting_since(r, created, "me").map(|d| d.to_rfc3339());
        assert_eq!(
            since(Some(&review), Some("2026-09-01T00:00:00Z")).as_deref(),
            Some("2026-09-02T08:00:00+00:00")
        );
        // No request recorded for me: the MR creation.
        assert_eq!(
            since(None, Some("2026-09-01T00:00:00Z")).as_deref(),
            Some("2026-09-01T00:00:00+00:00")
        );
        assert_eq!(since(None, None), None);
    }

    #[test]
    fn git_clone_command_from_web_url() {
        let mr = "/-/merge_requests/42";
        assert_eq!(
            git_clone_command(&format!("https://gitlab.com/org/sub/project{mr}"), "feat/x"),
            "git clone -b feat/x git@gitlab.com:org/sub/project.git"
        );
        assert_eq!(
            git_clone_command(&format!("http://git.local:8080/team/app{mr}"), "main"),
            "git clone -b main git@git.local:team/app.git"
        );
    }

    #[test]
    fn non_finite_durations_are_rejected() {
        for input in ["nan", "inf", "infh", "1hnan", "NaNm"] {
            assert!(parse_duration_to_hours(input).is_err(), "{input} accepted");
        }
        assert_eq!(parse_duration_to_hours("1h30"), Ok(1.5));
        assert_eq!(parse_duration_to_hours("90m"), Ok(1.5));
        assert_eq!(
            parse_duration_to_hours("0"),
            Err(DurationError::NotPositive)
        );
        assert_eq!(
            parse_duration_to_hours("xh"),
            Err(DurationError::InvalidHours("xh".into()))
        );
        assert_eq!(
            parse_duration_to_hours("soon").unwrap_err().to_string(),
            "Unrecognised format \"soon\". Try: 1h30, 90m, 1.5h"
        );
    }

    #[test]
    fn multibyte_hex_colour_does_not_panic() {
        // 7 bytes but not 7 ASCII chars: slicing `[1..3]` used to panic.
        let _ = crate::config::parse_color("#aé€");
    }
}
