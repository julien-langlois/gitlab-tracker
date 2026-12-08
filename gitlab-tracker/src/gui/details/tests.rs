use super::*;

#[test]
fn patches_count_their_lines_not_their_headers() {
    let diff = "--- a/x\n+++ b/x\n@@ -1,2 +1,2 @@\n-old\n+new\n+more\n same";
    assert_eq!(count(diff), (2, 1));
}

#[test]
fn failures_stand_out() {
    assert!(is_failure("error[E0308]: mismatched types"));
    assert!(is_failure("test result: FAILED. 1 passed; 2 failed"));
    assert!(!is_failure("Compiling gitlab-tracker v0.1.0"));
}

mod snippet_tests {
    use super::snippet;

    #[test]
    fn a_thread_finds_its_line_in_the_patch() {
        let diff = "@@ -10,3 +10,4 @@ fn a()\n ctx\n-old\n+new\n+more\n tail";
        // New lines: 10 ctx, 11 new, 12 more, 13 tail.
        assert_eq!(snippet(diff, 12, 2), ["-old", "+new", "+more"]);
        assert_eq!(snippet(diff, 10, 3), ["@@ -10,3 +10,4 @@ fn a()", " ctx"]);
        assert!(snippet(diff, 40, 2).is_empty());
    }
}

mod split_tests {
    use super::*;

    /// Whether a click at `x` from the left, mid-height, reaches a file's row.
    fn row_clicked_at(x: f32) -> bool {
        let theme = Theme::dark();
        let ctx = egui::Context::default();
        ctx.global_style_mut(|style| theme.apply_to_style(style));
        let file = FileDiff {
            old_path: "src/db/pool.rs".into(),
            new_path: "src/db/pool.rs".into(),
            new_file: false,
            renamed_file: false,
            deleted_file: false,
            diff: "@@ -1 +1 @@\n-a\n+b\n".into(),
        };
        let mut row = egui::Rect::NOTHING;
        let mut clicked = false;
        let at = std::cell::Cell::new(egui::Pos2::ZERO);
        for frame in 0..4 {
            let pos = at.get();
            let events = match frame {
                1 => vec![egui::Event::PointerMoved(pos)],
                2 => vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                }],
                3 => vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                _ => vec![],
            };
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(280.0, 200.0),
                )),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let top = ui.cursor().min;
                clicked |= file_row(ui, &theme, &file, false, 1, true, true);
                row = egui::Rect::from_min_max(top, egui::pos2(top.x + 280.0, ui.cursor().min.y));
            });
            output.textures_delta.clear();
            at.set(egui::pos2(row.left() + x, row.center().y));
        }
        clicked
    }

    #[test]
    fn a_click_on_a_files_name_selects_it() {
        // On the name, on the counts, and on the blank between them.
        for x in [60.0, 255.0, 160.0] {
            assert!(row_clicked_at(x), "click at {x} missed");
        }
    }

    #[test]
    fn split_rows_face_removed_lines_with_added_ones() {
        let diff = "@@ -10,3 +10,4 @@ fn f\n a\n-b\n+B\n+C\n c\n";
        let rows: Vec<_> = split_rows(diff)
            .into_iter()
            .map(|row| match row {
                SplitRow::Hunk(_) => None,
                SplitRow::Lines(old, new) => Some((old, new)),
            })
            .collect();
        assert_eq!(
            rows,
            vec![
                None,
                Some((Some((10, "a")), Some((10, "a")))),
                Some((Some((11, "b")), Some((11, "B")))),
                Some((None, Some((12, "C")))),
                Some((Some((12, "c")), Some((13, "c")))),
            ]
        );
    }
}

#[test]
fn a_long_session_keeps_the_details_of_the_mrs_opened_last_only() {
    let mut app = crate::app::tests::test_app();
    // Read-only: canned details, no network.
    app.read_only = true;
    let ctx = egui::Context::default();
    let mrs: Vec<crate::models::TrackedMr> = (1..=KEPT_MRS + 5)
        .map(|i| crate::models::TrackedMr::placeholder(i.to_string(), format!("MR {i}"), None))
        .collect();
    let mut details = Details::default();
    for mr in &mrs {
        details.page(&app, mr, &ctx);
    }
    assert_eq!(details.diffs.len(), KEPT_MRS);
    assert_eq!(details.pages.len(), KEPT_MRS);
    // The first ones went, the last one is there.
    assert!(!details.diffs.contains_key(&"1".to_string()));
    let last = mrs.last().map(|mr| mr.id.clone()).unwrap_or_default();
    assert!(details.diffs.contains_key(&last));
    // The MR shown stays while others are opened: it is used on every frame.
    let shown = &mrs[KEPT_MRS];
    for other in &mrs[..KEPT_MRS] {
        details.page(&app, shown, &ctx);
        details.page(&app, other, &ctx);
    }
    assert!(details.diffs.contains_key(&shown.id));
}

#[test]
fn the_page_and_its_diff_are_read_again_once_the_mr_moved() {
    let mut app = crate::app::tests::test_app();
    // Read-only: canned details, no network.
    app.read_only = true;
    let ctx = egui::Context::default();
    let mut mr = crate::models::TrackedMr::placeholder("1".into(), "MR".into(), None);
    mr.updated_at = Some("2026-12-01T10:00:00Z".into());
    app.mrs.push(mr.clone());
    let mut details = Details::default();
    let version = |d: &mut Details| d.pages.get_mut(&"1".to_string()).map(|e| e.version.clone());
    assert!(details.page(&app, &mr, &ctx).is_some());
    let first = version(&mut details);

    // Threads read again (a comment, an approval): the MR itself did not change.
    mr.review_read_at = Some("2026-12-01T11:00:00Z".into());
    assert!(details.page(&app, &mr, &ctx).is_some());
    assert_ne!(version(&mut details), first, "the page is read again");

    // A push: the diff is read again too.
    mr.updated_at = Some("2026-12-01T12:00:00Z".into());
    app.mrs[0] = mr.clone();
    details.page(&app, &mr, &ctx);
    assert_eq!(
        details.diff_versions.get("1").map(String::as_str),
        Some("2026-12-01T12:00:00Z")
    );
}

#[test]
fn a_read_that_dies_without_answering_fails_instead_of_loading_forever() {
    let (done, rx) = std::sync::mpsc::channel::<Result<u8, ReadFailure>>();
    let mut fetch = Fetch::Loading(rx);
    fetch.poll();
    assert!(matches!(fetch, Fetch::Loading(_)));
    drop(done);
    fetch.poll();
    assert!(matches!(fetch, Fetch::Failed(_)));
}

#[test]
fn a_failed_read_shows_its_typed_error_and_tells_a_refusal_apart() {
    use crate::gitlab::DetailError;
    let refused = DetailError::Http(reqwest::StatusCode::FORBIDDEN);
    assert!(refused.is_forbidden());
    assert!(!DetailError::Http(reqwest::StatusCode::NOT_FOUND).is_forbidden());
    assert!(!DetailError::Missing("no data").is_forbidden());

    let (done, rx) = std::sync::mpsc::channel::<Result<u8, ReadFailure>>();
    let mut fetch = Fetch::Loading(rx);
    done.send(Err(Box::new(refused))).unwrap();
    fetch.poll();
    match fetch {
        Fetch::Failed(message) => assert_eq!(message, "GitLab answered 403 Forbidden"),
        _ => panic!("the read failed"),
    }
}

#[test]
fn an_open_page_is_read_again_once_older_than_the_refresh_interval() {
    let mut app = crate::app::tests::test_app();
    // Read-only: canned details, no network.
    app.read_only = true;
    app.refresh_interval_secs = 300;
    let ctx = egui::Context::default();
    let mr = crate::models::TrackedMr::placeholder("1".into(), "MR".into(), None);
    let mut details = Details::default();
    details.page_data(&app, &mr, &ctx);
    let age = |d: &mut Details| {
        d.pages
            .get_mut(&"1".to_string())
            .map(|e| e.asked_at.elapsed())
            .unwrap_or_default()
    };
    let set_age = |d: &mut Details, secs: u64| {
        if let Some(entry) = d.pages.get_mut(&"1".to_string()) {
            entry.asked_at = std::time::Instant::now() - std::time::Duration::from_secs(secs);
        }
    };

    // Younger than the interval: kept (a deployment may wait that long).
    set_age(&mut details, 200);
    details.page_data(&app, &mr, &ctx);
    assert!(age(&mut details) >= std::time::Duration::from_secs(200));

    // Older: read again, the MR itself unchanged.
    set_age(&mut details, 301);
    details.page_data(&app, &mr, &ctx);
    assert!(age(&mut details) < std::time::Duration::from_secs(5));
}

#[test]
fn a_page_whose_threads_failed_is_read_again_on_retry() {
    let mut app = crate::app::tests::test_app();
    app.read_only = true;
    let ctx = egui::Context::default();
    let mr = crate::models::TrackedMr::placeholder("1".into(), "MR".into(), None);
    let mut details = Details::default();
    details.page_data(&app, &mr, &ctx);
    if let Some(entry) = details.pages.get_mut(&"1".to_string()) {
        entry.asked_at = std::time::Instant::now() - std::time::Duration::from_secs(10);
        if let Some(shown) = &mut entry.shown {
            shown.threads = Err(std::sync::Arc::new(crate::gitlab::DetailError::Http(
                reqwest::StatusCode::BAD_GATEWAY,
            )));
        }
    }

    details.reload_page("1");
    let data = details.page_data(&app, &mr, &ctx);
    assert!(
        data.is_some_and(|d| d.threads.is_ok()),
        "the threads are back"
    );
}

#[test]
fn a_failed_job_log_waits_for_retry_then_is_read_again() {
    let mut app = crate::app::tests::test_app();
    app.read_only = true;
    let ctx = egui::Context::default();
    let mut details = Details::default();
    details.logs.insert(
        (7, "failed".into()),
        Fetch::Failed("GitLab answered 502 Bad Gateway".into()),
    );

    // Each frame asks: a failed read is not hammered.
    details.ensure_log(&app, 7, "failed", &ctx);
    assert!(matches!(details.job_log(7, "failed"), LogView::Failed(_)));

    details.retry_log(&app, 7, "failed", &ctx);
    assert!(matches!(details.job_log(7, "failed"), LogView::Ready(_)));
}
