use super::*;

#[test]
fn milestone_changes_read_as_set_changed_and_removed() {
    let event = |at: &str, milestone: Option<&str>, added| MilestoneEvent {
        at: at.into(),
        milestone: milestone.map(str::to_string),
        added,
        by: Some("Bob (@bob)".into()),
    };
    let events = [
        event("1", Some("1.4"), true),
        event("2", Some("1.5"), true),
        // A change recorded as a remove then an add at the same moment.
        event("3", Some("1.5"), false),
        event("3", Some("1.6"), true),
        event("4", Some("1.6"), false),
        // Deleted since: still told.
        event("5", None, true),
    ];
    let changes: Vec<_> = milestone_changes(&events)
        .into_iter()
        .map(|(at, change, _)| (at, change))
        .collect();
    assert_eq!(
        changes,
        [
            ("1", MilestoneChange::Set("1.4")),
            ("2", MilestoneChange::Changed("1.4", "1.5")),
            ("3", MilestoneChange::Changed("1.5", "1.6")),
            ("4", MilestoneChange::Removed("1.6")),
            ("5", MilestoneChange::Set("?")),
        ]
    );
}

#[tokio::test]
async fn the_checks_put_what_blocks_first() {
    let app = crate::demo::demo_app(crate::config::AppConfig::default()).await;
    let mr = app
        .mrs
        .iter()
        .find(|m| m.mergeability == MergeabilityStatus::Conflict)
        .expect("the demo has an MR in conflict");
    let data = crate::demo::demo_page_data(mr);
    let list = checks(
        mr,
        data.overview.as_ref(),
        data.rules.as_deref(),
        data.threads.as_deref().ok(),
        data.conflicts.as_deref(),
    );
    assert_eq!(list.first().map(|c| c.verdict), Some(Verdict::Blocks));
    assert!(list.iter().any(|c| c.what.contains("Conflicts")));
    // Sorted: nothing met before something that blocks or warns.
    let order: Vec<u8> = list
        .iter()
        .map(|c| match c.verdict {
            Verdict::Blocks => 0,
            Verdict::Warns => 1,
            Verdict::Met => 2,
        })
        .collect();
    assert!(order.windows(2).all(|w| w[0] <= w[1]));
}

/// The wait for the first review reads the same here and in the lifecycle
/// strip under it: this MR's, and the median it is held to.
#[tokio::test]
async fn the_comparison_and_the_lifecycle_give_the_same_medians() {
    let app = crate::demo::demo_app(crate::config::AppConfig::default()).await;
    let now = chrono::Utc::now();
    let mut seen = 0;
    for mr in &app.mrs {
        let reviewed = mr
            .review
            .as_ref()
            .is_some_and(|r| r.first_review_at.is_some());
        let lines = compare::lines(&app, mr, now);
        let Some(line) = lines
            .iter()
            .find(|l| l.measure == compare::Measure::FirstReview)
            .filter(|_| reviewed)
        else {
            continue;
        };
        let step = crate::next_step::of(&app, mr, None);
        let stages = crate::gui::next::lifecycle(&app, mr, &step);
        let stage = stages
            .iter()
            .find(|s| s.label == tl("First review"))
            .expect("a first review stage");
        assert_eq!(stage.took, Some(line.mine), "!{}", mr.id);
        assert_eq!(stage.usual, line.usual, "!{}", mr.id);
        seen += 1;
    }
    assert!(seen > 5, "{seen}");
}

/// An MR merged without a review never waited for one: it is not counted as
/// still waiting today, for itself or in the others' median.
#[tokio::test]
async fn a_merge_without_a_review_is_no_wait() {
    let mut app = crate::demo::demo_app(crate::config::AppConfig::default()).await;
    let now = chrono::Utc::now();
    let wait = |app: &App, id: &str| {
        let mr = app.mrs.iter().find(|m| m.id == id).expect("the MR");
        compare::lines(app, mr, now)
            .into_iter()
            .find(|l| l.measure == compare::Measure::FirstReview)
    };
    let merged: Vec<String> = app
        .mrs
        .iter()
        .filter(|m| m.state == GitlabMrState::Merged)
        .filter(|m| wait(&app, &m.id).is_some())
        .map(|m| m.id.clone())
        .collect();
    let [mine, other, ..] = merged.as_slice() else {
        panic!("the demo has reviewed merges");
    };
    let before = wait(&app, mine).expect("a wait").sample;
    let mr = app.mrs.iter_mut().find(|m| &m.id == other).expect("the MR");
    if let Some(review) = mr.review.as_mut() {
        review.first_review_at = None;
    }
    assert_eq!(wait(&app, mine).expect("a wait").sample, before - 1);
    assert!(wait(&app, other).is_none());
}

/// Up for review → merge shows for an MR that was a draft, and leaves its
/// development out of the cycle time.
#[tokio::test]
async fn a_draft_s_merge_is_also_timed_from_its_review() {
    use compare::Measure;
    let app = crate::demo::demo_app(crate::config::AppConfig::default()).await;
    let now = chrono::Utc::now();
    let mut seen = 0;
    for mr in &app.mrs {
        let lines = compare::lines(&app, mr, now);
        let of = |m: Measure| lines.iter().find(|l| l.measure == m);
        if let Some(ready) = of(Measure::ReadyToMerge) {
            assert!(mr.review.as_ref().is_some_and(|r| r.was_draft));
            assert!(ready.mine < of(Measure::Cycle).expect("a cycle time").mine);
            seen += 1;
        }
        // An open MR has an age, not a cycle time.
        if mr.state == GitlabMrState::Opened {
            assert!(of(Measure::Cycle).is_none());
        }
    }
    assert!(seen > 0, "the demo shows one");
}

#[test]
fn the_tiles_go_four_then_two_then_one_in_a_row() {
    assert_eq!(tiles_in_a_row(4, 1500.0), 4);
    assert_eq!(tiles_in_a_row(4, 1200.0), 2);
    assert_eq!(tiles_in_a_row(3, 1200.0), 3);
    assert_eq!(tiles_in_a_row(4, 700.0), 1);
}

/// The page's cards all end where the page does: one wider than its room
/// widens those under it, and their right edge is cut.
#[tokio::test(flavor = "multi_thread")]
async fn no_card_is_wider_than_the_page() {
    let launch = crate::gui::render_tests::demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = crate::gui::render_tests::harness(launch);
        harness.run_steps(10);
        let mr = harness.state().app.mrs[0].clone();
        let ctx = harness.ctx.clone();
        let g = harness.state_mut();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1400.0, 900.0),
            )),
            ..Default::default()
        };
        let mut drawn = Vec::new();
        let mut out = ctx.run_ui(input, |ui| {
            let room = ui.max_rect().right();
            drawn.clear();
            lifecycle(g, ui, &mr);
            drawn.push(("lifecycle", ui.min_rect().right() - room));
            super::discussion::description(g, ui, &mr);
            drawn.push(("description", ui.min_rect().right() - room));
        });
        out.textures_delta.clear();
        assert_eq!(drawn.len(), 2);
        for (card, over) in drawn {
            assert!(over < 0.5, "{card} spills by {over} points");
        }
    });
}
