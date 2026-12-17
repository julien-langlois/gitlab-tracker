use regex::Regex;

/// Compiles the configured ticket patterns once. Invalid patterns are logged
/// and skipped so a single typo does not disable detection entirely.
pub fn compile_patterns(patterns: &[String]) -> Vec<Regex> {
    patterns
        .iter()
        .filter_map(|pattern| match Regex::new(pattern) {
            Ok(re) => Some(re),
            Err(e) => {
                tracing::warn!(pattern = %pattern, error = %e, "Invalid ticket detection regex — skipped");
                None
            }
        })
        .collect()
}

/// Attempts to extract a Redmine ticket ID from the MR title and/or description.
///
/// Patterns are evaluated in order; the first match wins. The title is always
/// checked before the description so a reference in the title takes priority.
///
/// Each pattern must contain exactly one capture group that matches the raw
/// ticket ID string (numeric for Redmine, but kept as `String` for genericity).
///
/// An id made only of zeros (`#0000`, a placeholder left in a title) names no
/// ticket: it is skipped and the next reference, if any, is taken.
///
/// Returns `None` when no pattern matches either source.
pub fn detect_ticket_id(title: &str, description: &str, patterns: &[Regex]) -> Option<String> {
    [title, description].into_iter().find_map(|source| {
        patterns.iter().find_map(|re| {
            re.captures_iter(source)
                .filter_map(|caps| caps.get(1))
                .map(|m| m.as_str())
                .find(|id| !id.trim_start_matches('0').is_empty())
                .map(str::to_string)
        })
    })
}

/// Every reference the patterns find, title first, each id once, in the order
/// [`detect_ticket_id`] tries them: the first one is the id it returns.
pub fn find_ticket_references(
    title: &str,
    description: &str,
    patterns: &[Regex],
) -> Vec<gitlab_tracker_core::TicketReference> {
    let mut found: Vec<gitlab_tracker_core::TicketReference> = Vec::new();
    for (source, in_title) in [(title, true), (description, false)] {
        for re in patterns {
            for m in re.captures_iter(source).filter_map(|caps| caps.get(1)) {
                let id = m.as_str();
                if id.trim_start_matches('0').is_empty() || found.iter().any(|r| r.id == id) {
                    continue;
                }
                found.push(gitlab_tracker_core::TicketReference {
                    id: id.to_string(),
                    in_title,
                    excerpt: excerpt(source, m.start(), m.end()),
                });
            }
        }
    }
    found
}

/// Words shown on each side of a reference in its excerpt.
const EXCERPT_CHARS: usize = 28;

/// The line around `start..end` in `text`, cut to [`EXCERPT_CHARS`] characters
/// on each side (an ellipsis marks a cut).
fn excerpt(text: &str, start: usize, end: usize) -> String {
    let line_start = text[..start].rfind('\n').map_or(0, |i| i + 1);
    let line_end = text[end..].find('\n').map_or(text.len(), |i| end + i);
    // The `#` (or `refs `) before the id belongs to the reference.
    let before: Vec<char> = text[line_start..start].chars().collect();
    let after: Vec<char> = text[end..line_end].chars().collect();
    let cut_before = before.len() > EXCERPT_CHARS;
    let cut_after = after.len() > EXCERPT_CHARS;
    let before: String = before[before.len().saturating_sub(EXCERPT_CHARS)..]
        .iter()
        .collect();
    let after: String = after[..after.len().min(EXCERPT_CHARS)].iter().collect();
    format!(
        "{}{}{}{}{}",
        if cut_before { "…" } else { "" },
        before.trim_start(),
        &text[start..end],
        after.trim_end(),
        if cut_after { "…" } else { "" },
    )
}

/// The issue number in `input`: `4012`, `#4012`, or a link starting with
/// `issue_url` (this Redmine's `…/issues/`), anchor or query allowed after it.
pub fn parse_issue_ref(input: &str, issue_url: &str) -> Option<String> {
    let input = input.trim();
    let id = match input.strip_prefix(issue_url) {
        Some(rest) => rest.split(['#', '?', '/']).next().unwrap_or_default(),
        None => input.strip_prefix('#').unwrap_or(input),
    };
    let valid = !id.is_empty()
        && id.chars().all(|c| c.is_ascii_digit())
        && !id.trim_start_matches('0').is_empty();
    valid.then(|| id.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hash_pattern() -> Vec<Regex> {
        compile_patterns(&[r"#(\d+)".to_string()])
    }

    #[test]
    fn detects_plain_hash_in_title() {
        assert_eq!(
            detect_ticket_id("fix: closes #1234", "", &hash_pattern()),
            Some("1234".to_string())
        );
    }

    #[test]
    fn prefers_title_over_description() {
        assert_eq!(
            detect_ticket_id("#10 my fix", "refs #20", &hash_pattern()),
            Some("10".to_string())
        );
    }

    #[test]
    fn falls_back_to_description() {
        assert_eq!(
            detect_ticket_id("my boring MR", "refs #42", &hash_pattern()),
            Some("42".to_string())
        );
    }

    #[test]
    fn returns_none_when_no_match() {
        assert_eq!(
            detect_ticket_id("my boring MR", "no ticket here", &hash_pattern()),
            None
        );
    }

    #[test]
    fn a_placeholder_made_of_zeros_is_no_ticket() {
        let patterns = hash_pattern();
        assert_eq!(
            detect_ticket_id("Issue #0000000: Fix loader", "", &patterns),
            None
        );
        assert_eq!(
            detect_ticket_id("Resolve #0000 \"Homepage\"", "", &patterns),
            None
        );
        // The next reference is taken, in the title then the description.
        assert_eq!(
            detect_ticket_id("#0000 then #0042", "", &patterns),
            Some("0042".to_string())
        );
        assert_eq!(
            detect_ticket_id("Resolve #0000", "refs #17", &patterns),
            Some("17".to_string())
        );
    }

    #[test]
    fn skips_invalid_regex_gracefully() {
        let bad_patterns = vec!["[invalid".to_string(), r"#(\d+)".to_string()];
        // Should still return a match from the valid second pattern.
        assert_eq!(
            detect_ticket_id("#99", "", &compile_patterns(&bad_patterns)),
            Some("99".to_string())
        );
    }

    #[test]
    fn every_reference_is_found_with_the_words_around_it() {
        let found = find_ticket_references(
            "fix(db): Release connections",
            "The worker crashes with Address::__construct(): Argument #1 ($address) must be of type string.\n\nRefs #3987, see #1 again",
            &hash_pattern(),
        );
        let ids: Vec<_> = found.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["1", "3987"], "each id once, in the order found");
        assert!(!found[0].in_title);
        assert_eq!(
            found[0].excerpt,
            "…s::__construct(): Argument #1 ($address) must be of type…"
        );
        assert_eq!(found[1].excerpt, "Refs #3987, see #1 again");
        // The first one is the detected ticket.
        assert_eq!(
            detect_ticket_id(
                "fix(db): Release connections",
                "Argument #1, refs #3987",
                &hash_pattern()
            ),
            Some(found[0].id.clone())
        );
    }

    #[test]
    fn the_title_comes_first_and_placeholders_are_left_out() {
        let found = find_ticket_references("#0000 Issue #42: crash", "Refs #7", &hash_pattern());
        let ids: Vec<_> = found.iter().map(|r| (r.id.as_str(), r.in_title)).collect();
        assert_eq!(ids, [("42", true), ("7", false)]);
    }

    #[test]
    fn an_issue_is_typed_as_its_number_or_pasted_as_its_link() {
        let url = "https://redmine.test/issues/";
        let parse = |input: &str| parse_issue_ref(input, url);
        assert_eq!(parse("4012").as_deref(), Some("4012"));
        assert_eq!(parse("#4012").as_deref(), Some("4012"));
        assert_eq!(
            parse(" https://redmine.test/issues/4012 ").as_deref(),
            Some("4012")
        );
        assert_eq!(
            parse("https://redmine.test/issues/4012#note-3").as_deref(),
            Some("4012")
        );
        assert_eq!(
            parse("https://redmine.test/issues/4012?tab=history").as_deref(),
            Some("4012")
        );
        assert_eq!(parse("PROJ-42"), None);
        assert_eq!(parse("0"), None);
        assert_eq!(parse("https://other.test/issues/4012"), None);
    }
}
