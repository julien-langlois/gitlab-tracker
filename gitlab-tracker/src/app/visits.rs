//! What is new on an MR since it was last opened, told from the MR's own dates:
//! nothing more is asked of GitLab.

use super::*;
use crate::models::PipelineState;
use chrono::{DateTime, Utc};

pub use crate::state_db::Visit;

/// What happened on an MR since a visit, by others than the user.
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct News {
    /// Commits pushed; `Some(0)`: rewritten (rebased), their number unknown.
    pub commits: Option<usize>,
    pub threads: usize,
    /// Threads already there that got a reply.
    pub replies: usize,
    pub approvals: usize,
    /// The latest pipeline, ended since.
    pub pipeline: Option<PipelineState>,
    pub merged: bool,
}

#[cfg_attr(not(feature = "gui"), allow(dead_code))]
fn moment(at: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(at)
        .ok()
        .map(|at| at.with_timezone(&Utc))
}

/// The branch's head: GitLab lists the commits the latest first. (`sha` is the
/// merge's, none while the MR is open.)
fn head(mr: &TrackedMr) -> Option<&String> {
    mr.commits.first().map(|c| &c.sha)
}

/// When the pipeline ended, for one that has.
fn ended(mr: &TrackedMr) -> Option<(PipelineState, &str)> {
    let last = mr.pipelines.first()?;
    let over = matches!(last.status, PipelineState::Success | PipelineState::Failed);
    let at = last.updated_at.as_deref().or(last.created_at.as_deref())?;
    over.then_some((last.status, at))
}

/// The latest thing known of `mr`. What a later read brings is after it, even
/// when it happened before the visit, and whatever this computer's clock says.
fn known_until(mr: &TrackedMr) -> Option<DateTime<Utc>> {
    let review = mr.review.iter().flat_map(|r| {
        let approvals = r.approvals.values().map(String::as_str);
        approvals.chain(r.last_activity_by.values().map(String::as_str))
    });
    let threads = mr.threads.iter().map(|t| t.last_note_at.as_str());
    threads
        .chain(review)
        .chain(ended(mr).map(|(_, at)| at))
        .chain(mr.merged_at.as_deref())
        .filter_map(moment)
        .max()
}

#[cfg_attr(not(feature = "gui"), allow(dead_code))]
impl News {
    /// What is new on `mr` since `visit` for `me`; `None`: nothing.
    pub fn of(mr: &TrackedMr, visit: &Visit, me: Option<&str>) -> Option<Self> {
        let visited = moment(&visit.seen_until)?;
        let mine = |login: &str| me.is_some_and(|me| me.eq_ignore_ascii_case(login));
        let by_me =
            |name: &str| me.is_some_and(|me| crate::utils::matches_gitlab_username(name, me));
        // Having commented or approved since, they saw what came before.
        let was_there = mr.review.as_ref().and_then(|r| {
            let (_, at) = r.last_activity_by.iter().find(|(login, _)| mine(login))?;
            moment(at)
        });
        let talked = was_there.map_or(visited, |at| at.max(visited));
        let after = |since: DateTime<Utc>, at: &str| moment(at).is_some_and(|at| at > since);
        let mut news = News::default();
        for thread in &mr.threads {
            if after(talked, &thread.created_at) {
                news.threads += usize::from(!mine(&thread.author));
            } else if after(talked, &thread.last_note_at) {
                news.replies += 1;
            }
        }
        if let Some(review) = &mr.review {
            let given = review.approvals.iter();
            news.approvals = given
                .filter(|(login, at)| after(talked, at) && !mine(login))
                .count();
        }
        // The author knows what they pushed.
        if let (false, Some(before), Some(now)) = (by_me(&mr.author), &visit.head, head(mr)) {
            if before != now {
                let place = mr.commits.iter().position(|c| c.sha == *before);
                news.commits = Some(place.unwrap_or(0));
            }
        }
        news.pipeline = ended(mr)
            .filter(|(_, at)| after(visited, at))
            .map(|(state, _)| state);
        news.merged = mr.merged_at.as_deref().is_some_and(|at| after(visited, at))
            && !mr.merged_by.as_deref().is_some_and(by_me);
        (news != News::default()).then_some(news)
    }
}

impl App {
    /// `!id` is open in front of the user now: what came before is no longer
    /// new. On GitLab (`live`) that is everything; on its page, what was read.
    /// Returns what to keep; `None` for an MR not tracked or not read yet.
    pub fn visit(&mut self, id: &str, live: bool) -> Option<Visit> {
        let mr = self.mrs.iter().find(|mr| mr.id == id)?;
        if mr.web_url.is_empty() {
            return None;
        }
        let last = self.visits.get(id);
        let now = Utc::now();
        let seen = if live {
            // On GitLab's clock, as its dates are.
            Some(self.sentinel.server_now(now))
        } else {
            known_until(mr).max(last.and_then(|v| moment(&v.seen_until)))
        };
        let text = |at: DateTime<Utc>| at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let visit = Visit {
            at: text(now),
            // Nothing happened yet: anything will be new.
            seen_until: text(seen.unwrap_or_default()),
            // The commits could not be read: the last head known stays.
            head: head(mr).cloned().or(last.and_then(|v| v.head.clone())),
        };
        self.visits.insert(id.to_string(), visit.clone());
        Some(visit)
    }

    /// What is new on `mr` since it was last opened; `None` too when it never was.
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    pub fn news(&self, mr: &TrackedMr) -> Option<News> {
        let visit = self.visits.get(&mr.id)?;
        News::of(mr, visit, self.config.gitlab_username.as_deref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{MrCommit, MrThread, ReviewActivity};

    fn thread(author: &str, created: &str, last: &str) -> MrThread {
        MrThread {
            note_id: 1,
            author: author.into(),
            excerpt: String::new(),
            created_at: created.into(),
            last_note_at: last.into(),
            notes: 2,
            resolved: false,
        }
    }

    fn mr(commits: &[&str]) -> TrackedMr {
        let mut mr = TrackedMr::placeholder("7".into(), "feat: seven".into(), None);
        mr.data.author = "Ann (@ann)".into();
        mr.data.web_url = "https://gitlab.test/7".into();
        mr.data.commits = commits
            .iter()
            .map(|sha| MrCommit {
                sha: (*sha).into(),
                fingerprint: crate::models::CommitFingerprint {
                    author_email: String::new(),
                    authored_at: 0,
                    title: String::new(),
                },
                author_name: String::new(),
            })
            .collect();
        mr
    }

    fn visit(head: &str) -> Visit {
        Visit {
            at: VISIT.into(),
            seen_until: VISIT.into(),
            head: Some(head.into()),
        }
    }

    const BEFORE: &str = "2026-12-01T10:00:00Z";
    const VISIT: &str = "2026-12-02T10:00:00Z";
    // Another zone: compared as moments, not as text.
    const AFTER: &str = "2026-12-02T12:30:00+01:00";

    #[test]
    fn what_others_did_since_the_visit_is_new() {
        // An open MR has no `sha`: the head is its latest commit.
        let mut mr = mr(&["c", "b", "a"]);
        mr.data.threads = vec![
            thread("bob", AFTER, AFTER),
            thread("me", AFTER, AFTER),
            thread("bob", BEFORE, AFTER),
            thread("bob", BEFORE, BEFORE),
        ];
        let mut review = ReviewActivity::default();
        review.approvals.insert("bob".into(), AFTER.into());
        review.approvals.insert("me".into(), AFTER.into());
        review.approvals.insert("zoe".into(), BEFORE.into());
        mr.data.review = Some(review);
        let news = News::of(&mr, &visit("a"), Some("Me")).expect("news");
        let expected = News {
            commits: Some(2),
            threads: 1,
            replies: 1,
            approvals: 1,
            ..News::default()
        };
        assert_eq!(news, expected);
        // Rebased: how many is not known.
        let rebased = News::of(&mr, &visit("z"), Some("me")).expect("news");
        assert_eq!(rebased.commits, Some(0));
        // On my own MR, my push is no news.
        let own = News::of(&mr, &visit("a"), Some("ann")).expect("news");
        assert_eq!(own.commits, None);
        // The commits could not be read.
        mr.data.commits.clear();
        let unread = News::of(&mr, &visit("a"), Some("me")).expect("news");
        assert_eq!(unread.commits, None);
    }

    #[test]
    fn my_replies_are_no_news_nor_what_i_answered() {
        let mut mr = mr(&["a"]);
        mr.data.threads = vec![
            thread("bob", BEFORE, "2026-12-02T11:01:00Z"),
            thread("bob", BEFORE, "2026-12-02T11:02:00Z"),
        ];
        // Two replies, then the approval.
        let mut review = ReviewActivity::default();
        let approved = "2026-12-02T11:10:00Z";
        review.last_activity_by.insert("me".into(), approved.into());
        mr.data.review = Some(review);
        assert_eq!(News::of(&mr, &visit("a"), Some("me")), None);
        mr.data.threads[0].last_note_at = "2026-12-02T11:20:00Z".into();
        let news = News::of(&mr, &visit("a"), Some("me")).expect("news");
        assert_eq!(news.replies, 1);
    }

    #[test]
    fn what_was_not_read_yet_at_the_visit_is_still_new() {
        let mut app = crate::app::tests::test_app();
        let mut mr = mr(&["a"]);
        mr.data.threads = vec![thread("bob", BEFORE, BEFORE)];
        app.mrs = vec![mr];
        app.visit("7", false).expect("recorded");
        assert_eq!(app.news(&app.mrs[0]), None);
        // Long before the visit by the clock, read after it.
        app.mrs[0].data.threads.push(thread("bob", VISIT, VISIT));
        assert_eq!(app.news(&app.mrs[0]).expect("news").threads, 1);
        // On GitLab, everything was in view.
        app.visit("7", true).expect("recorded");
        assert_eq!(app.news(&app.mrs[0]), None);
        // Not read yet: no visit.
        app.mrs[0].data.web_url.clear();
        assert!(app.visit("7", false).is_none());
    }
}
