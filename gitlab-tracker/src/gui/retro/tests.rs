use super::*;
use gitlab_tracker_gitlab::models::MilestoneEvent;

fn at(days_ago: i64) -> String {
    (Utc::now() - Duration::days(days_ago)).to_rfc3339()
}

fn event(days_ago: i64, milestone: &str, added: bool) -> MilestoneEvent {
    MilestoneEvent {
        at: at(days_ago),
        milestone: Some(milestone.into()),
        added,
        by: None,
    }
}

#[test]
fn an_mr_is_in_a_milestone_from_its_last_change_on_and_without_history_from_its_opening() {
    let mut mr = TrackedMr::placeholder("1".into(), "One".into(), Some("v2".into()));
    mr.created_at = Some(at(10));
    // No history: its milestone now, from its opening.
    assert!(!in_at(&mr, "v2", Utc::now() - Duration::days(11)));
    assert!(in_at(&mr, "v2", Utc::now() - Duration::days(9)));
    // Set on v1, then moved to v2: in v1 between the two only.
    mr.milestone_events = Some(vec![event(8, "v1", true), event(4, "v2", true)]);
    assert!(in_at(&mr, "v1", Utc::now() - Duration::days(6)));
    assert!(!in_at(&mr, "v1", Utc::now() - Duration::days(2)));
    assert!(in_at(&mr, "v2", Utc::now() - Duration::days(2)));
    // Taken off: in none.
    mr.milestone_events = Some(vec![event(8, "v2", true), event(1, "v2", false)]);
    assert!(!in_at(&mr, "v2", Utc::now()));
}

#[tokio::test]
async fn the_demo_retro_opens_on_the_finished_milestone_with_its_revert_compared_with_the_one_before(
) {
    let app = crate::demo::demo_app(crate::config::AppConfig::default()).await;
    let today = chrono::Local::now().date_naive();
    let choices = choices(&app, today);
    let pick = default_pick(&choices).expect("a milestone");
    assert_eq!(pick.title, "v2.3.0");
    assert!(pick.ended && pick.done);
    let before = default_compare(&choices, pick).expect("one before");
    assert_eq!(before.title, "v2.2.0");
    assert!(
        before.ended,
        "GitLab lists only the active ones: v2.2.0 is closed"
    );

    let against = Some((before.title.as_str(), figures(&app, &before.title)));
    let model = model(&app, pick, against);
    assert_eq!((model.scope, model.merged, model.still_open), (9, 9, 0));
    assert_eq!(model.undone.len(), 1, "the LRU cache was reverted");
    assert!(model.back.iter().any(|b| b.mark == Mark::Bad));
    assert!(model.facts.iter().any(|f| f.mark == Mark::Bad));
    // The day by day climbs to its 9 MRs, all merged at the end.
    let last = model.days.last().expect("days");
    assert_eq!((last.scope, last.merged), (9, 9));
    assert!(model.days.windows(2).all(|w| w[0].merged <= w[1].merged));
    // Each MR once among the longest waits.
    let mut ids: Vec<&str> = model.waits.iter().map(|w| w.id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), model.waits.len());
    // The Markdown copy holds the figures and the facts.
    let team = [Note {
        id: 1,
        kind: Kind::Change,
        text: "Merge approved MRs the same day".into(),
    }];
    let text = markdown::markdown(&model, &compared(&model, against), &team);
    assert!(text.starts_with("## Retro · v2.3.0"), "{text}");
    assert!(text.contains(&tl("Worth discussing").to_string()));
    assert!(text.contains("reverted by !"), "{text}");
    assert!(
        text.ends_with("**Change**\n\n- Merge approved MRs the same day\n"),
        "{text}"
    );
}

#[test]
fn medians_take_the_middle_or_the_mean_of_the_two_middles() {
    assert_eq!(model::median_of(vec![]), None);
    assert_eq!(model::median_of(vec![3.0, 1.0, 2.0]), Some(2.0));
    assert_eq!(model::median_of(vec![4.0, 1.0, 2.0, 3.0]), Some(2.5));
}
