use super::*;
use gitlab_tracker_gitlab::models::{MrThread, Pipeline, PipelineState, ReviewActivity};
use std::path::PathBuf;

const URL: &str = "https://gitlab.example";

fn mr(id: &str) -> MrRow {
    MrRow {
        id: id.into(),
        flagged: false,
        snooze: None,
        linked_ticket: None,
        found_branches: Some(HashSet::new()),
        mergeability: MergeabilityStatus::Unknown,
        data: MrData {
            title: format!("MR {id}"),
            author: "ana".into(),
            web_url: format!("https://g/{id}"),
            source_branch: "feature".into(),
            target_branch: "develop".into(),
            created_at: Some("2026-11-16T08:00:00Z".into()),
            ..MrData::default()
        },
    }
}

async fn db() -> (StateDb, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "gt-state-db-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    (StateDb::open(&dir.join(DB_FILE)).await.unwrap(), dir)
}

#[tokio::test]
async fn a_database_from_a_newer_version_is_left_untouched() {
    let (db, dir) = db().await;
    let newer = MIGRATIONS.len() + 1;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "PRAGMA user_version = {newer}"
    )))
    .execute(&db.pool)
    .await
    .unwrap();
    drop(db);
    let err = StateDb::open(&dir.join(DB_FILE))
        .await
        .err()
        .expect("refused");
    assert!(
        matches!(err, StoreError::NewerSchema { found, .. } if found == newer as i64),
        "{err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

async fn kinds(db: &StateDb, id: &str) -> Vec<(&'static str, Option<String>)> {
    db.events_of(URL, "1", id)
        .await
        .unwrap()
        .into_iter()
        .map(|e| (e.kind, e.subject.or(e.actor)))
        .collect()
}

#[tokio::test]
async fn each_save_appends_what_changed_and_nothing_when_nothing_did() {
    let (db, dir) = db().await;
    let state = ProjectState::default();
    let mut a = mr("1");
    db.save(URL, "1", std::slice::from_ref(&a), &state, "d1")
        .await
        .unwrap();
    assert_eq!(
        kinds(&db, "1").await,
        [("tracked", None), ("opened", Some("ana".into()))]
    );

    // Nothing new: no row, no event.
    assert_eq!(
        db.save(URL, "1", std::slice::from_ref(&a), &state, "d2")
            .await
            .unwrap(),
        0
    );

    // The next day: reviewed, approved, a pipeline, a thread, a label; then merged.
    a.data.labels = vec!["bug".into()];
    a.data.approved_by = vec!["bob".into()];
    a.data.review = Some(ReviewActivity {
        approvals: [("bob".to_string(), "2026-11-17T09:00:00Z".to_string())].into(),
        ..ReviewActivity::default()
    });
    a.data.pipelines = vec![Pipeline {
        id: 7,
        status: PipelineState::Running,
        ..Pipeline::default()
    }];
    a.data.threads = vec![MrThread {
        note_id: 70,
        author: "bob".into(),
        excerpt: "why?".into(),
        created_at: "2026-11-17T08:00:00Z".into(),
        last_note_at: "2026-11-17T08:00:00Z".into(),
        notes: 1,
        resolved: false,
    }];
    a.mergeability = MergeabilityStatus::Mergeable;
    db.save(URL, "1", std::slice::from_ref(&a), &state, "d3")
        .await
        .unwrap();
    let events = db.events_of(URL, "1", "1").await.unwrap();
    let approved = events.iter().find(|e| e.kind == "approved").unwrap();
    assert_eq!(approved.at.as_deref(), Some("2026-11-17T09:00:00Z"));
    assert_eq!(
        kinds(&db, "1").await[2..],
        [
            ("label_added", Some("bug".into())),
            ("approved", Some("bob".into())),
            ("pipeline", Some("7".into())),
            ("thread_opened", Some("70".into())),
            ("mergeability", None),
        ]
    );

    a.data.state = GitlabMrState::Merged;
    a.data.merged_by = Some("bob".into());
    a.data.pipelines[0].status = PipelineState::Success;
    a.data.threads[0].resolved = true;
    a.data.pipelines.clear(); // GitLab's list moves on: the table keeps it
    a.found_branches = Some(["develop".to_string()].into());
    db.save(URL, "1", std::slice::from_ref(&a), &state, "d4")
        .await
        .unwrap();
    assert_eq!(
        kinds(&db, "1").await[7..],
        [
            ("merged", Some("bob".into())),
            ("thread_resolved", Some("70".into())),
            ("branch_reached", Some("develop".into())),
        ]
    );
    let pipelines: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM mr_pipelines")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(pipelines, 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_loading_placeholder_keeps_what_was_read_and_removal_keeps_the_history() {
    let (db, dir) = db().await;
    let state = ProjectState::default();
    let mut a = mr("1");
    a.found_branches = Some(["develop".to_string()].into());
    a.data.approved_by = vec!["bob".into()];
    db.save(URL, "1", &[a.clone(), mr("2")], &state, "d1")
        .await
        .unwrap();

    // Restarting: read again, shown as a placeholder, its status loading.
    let placeholder = MrRow {
        found_branches: None,
        data: gitlab_tracker_gitlab::models::TrackedMr::placeholder(
            "1".into(),
            "MR 1".into(),
            None,
        )
        .data,
        ..a.clone()
    };
    assert_eq!(
        db.save(URL, "1", &[placeholder, mr("2")], &state, "d2")
            .await
            .unwrap(),
        0
    );
    let (mrs, _) = db.load(URL, "1").await.unwrap().unwrap();
    assert_eq!(mrs[0].data.approved_by, ["bob"]);
    assert!(mrs[0].found_branches.contains("develop"));

    // Removed from the dashboard: not loaded, its row and history kept;
    // added back, it comes back with them.
    db.save(URL, "1", &[mr("2")], &state, "d3").await.unwrap();
    let (mrs, _) = db.load(URL, "1").await.unwrap().unwrap();
    assert_eq!(mrs.len(), 1);
    assert_eq!(kinds(&db, "1").await.last().unwrap().0, "untracked");
    db.save(URL, "1", &[mr("2"), a], &state, "d4")
        .await
        .unwrap();
    let (mrs, _) = db.load(URL, "1").await.unwrap().unwrap();
    let ids: Vec<&str> = mrs.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["2", "1"]);
    assert_eq!(kinds(&db, "1").await.last().unwrap().0, "tracked");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn projects_are_kept_apart() {
    let (db, dir) = db().await;
    let one = ProjectState {
        discovery_started_at: Some("2026-01-01".into()),
        dismissed_mr_ids: ["9".to_string()].into(),
        // By MR: its branches, none for one known on none (kept: not new).
        last_known_branches: [
            ("1".to_string(), ["main".to_string()].into()),
            ("4".to_string(), HashSet::new()),
        ]
        .into(),
    };
    db.save(URL, "1", &[mr("1")], &one, "d1").await.unwrap();
    db.save(URL, "2", &[mr("5")], &ProjectState::default(), "d1")
        .await
        .unwrap();
    let (mrs, state) = db.load(URL, "1").await.unwrap().unwrap();
    assert_eq!((mrs.len(), mrs[0].id.as_str()), (1, "1"));
    assert_eq!(state, one);
    assert!(db.load(URL, "3").await.unwrap().is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn forgetting_a_project_deletes_its_rows_and_leaves_the_others() {
    let (db, dir) = db().await;
    let now = "2026-11-20T10:00:00Z";
    for project in ["1", "2"] {
        db.save(URL, project, &[mr("7")], &ProjectState::default(), now)
            .await
            .unwrap();
    }
    assert!(db.forget_project(URL, "1").await.unwrap());
    assert!(!db.has_project(URL, "1").await.unwrap());
    assert!(db.load(URL, "1").await.unwrap().is_none());
    assert!(db.has_project(URL, "2").await.unwrap());
    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM mrs")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(rows, 1, "only the other project's MR is left");
    let events: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM mr_events WHERE project NOT IN (SELECT id FROM projects)",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(events, 0, "its history went with it");
    // Saved again afterwards: a new project, from nothing.
    assert!(!db.forget_project(URL, "1").await.unwrap());
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn holiday_places_are_kept_by_project_one_per_person_and_go_with_it() {
    let (db, dir) = db().await;
    assert!(db.load_holiday_places(URL, "1").await.unwrap().is_empty());
    db.set_holiday_place(URL, "1", "zoe", "ma").await.unwrap();
    db.set_holiday_place(URL, "1", "bob", "ch/ch-ge")
        .await
        .unwrap();
    // Set again: the new place replaces the old.
    db.set_holiday_place(URL, "1", "zoe", "tn").await.unwrap();
    db.set_holiday_place(URL, "2", "cid", "in").await.unwrap();
    assert_eq!(
        db.load_holiday_places(URL, "1").await.unwrap(),
        vec![
            ("bob".to_string(), "ch/ch-ge".to_string()),
            ("zoe".to_string(), "tn".to_string())
        ]
    );
    assert!(db.remove_holiday_place(URL, "1", "bob").await.unwrap());
    assert!(!db.remove_holiday_place(URL, "1", "bob").await.unwrap());
    assert!(!db.remove_holiday_place(URL, "3", "bob").await.unwrap());
    assert!(db.forget_project(URL, "1").await.unwrap());
    assert!(db.load_holiday_places(URL, "1").await.unwrap().is_empty());
    assert_eq!(db.load_holiday_places(URL, "2").await.unwrap().len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn absences_are_kept_by_project_replaced_by_first_day_and_go_with_it() {
    let (db, dir) = db().await;
    let away = |login: &str, first: &str, last: &str| Absence {
        login: login.into(),
        first_day: first.into(),
        last_day: last.into(),
    };
    assert!(db.load_absences(URL, "1").await.unwrap().is_empty());
    db.add_absence(URL, "1", &away("bob", "2026-12-14", "2026-12-18"))
        .await
        .unwrap();
    db.add_absence(URL, "1", &away("ann", "2026-12-11", "2026-12-11"))
        .await
        .unwrap();
    // The same person from the same day: the new end replaces the old.
    db.add_absence(URL, "1", &away("bob", "2026-12-14", "2026-12-21"))
        .await
        .unwrap();
    db.add_absence(URL, "2", &away("cid", "2026-12-14", "2026-12-14"))
        .await
        .unwrap();
    assert_eq!(
        db.load_absences(URL, "1").await.unwrap(),
        vec![
            away("ann", "2026-12-11", "2026-12-11"),
            away("bob", "2026-12-14", "2026-12-21")
        ]
    );
    assert!(db
        .remove_absence(URL, "1", "ann", "2026-12-11")
        .await
        .unwrap());
    assert!(!db
        .remove_absence(URL, "1", "ann", "2026-12-11")
        .await
        .unwrap());
    assert_eq!(db.load_absences(URL, "1").await.unwrap().len(), 1);
    assert!(db.forget_project(URL, "1").await.unwrap());
    assert!(db.load_absences(URL, "1").await.unwrap().is_empty());
    assert_eq!(db.load_absences(URL, "2").await.unwrap().len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn retro_notes_are_kept_by_milestone_in_order_edited_removed_and_go_with_the_project() {
    let (db, dir) = db().await;
    assert!(db
        .load_retro_notes(URL, "1", "v2")
        .await
        .unwrap()
        .is_empty());
    let keep = db
        .add_retro_note(URL, "1", "v2", "keep", "Pairing on reviews")
        .await
        .unwrap();
    let change = db
        .add_retro_note(URL, "1", "v2", "change", "Merge the same day")
        .await
        .unwrap();
    db.add_retro_note(URL, "1", "v1", "try", "Another milestone")
        .await
        .unwrap();
    // Only the known kinds.
    assert!(db
        .add_retro_note(URL, "1", "v2", "blame", "No")
        .await
        .is_err());
    assert!(db
        .edit_retro_note(URL, "1", change, "Merge approved MRs the same day")
        .await
        .unwrap());
    let notes = db.load_retro_notes(URL, "1", "v2").await.unwrap();
    let read: Vec<(i64, &str, &str)> = notes
        .iter()
        .map(|n| (n.id, n.kind.as_str(), n.text.as_str()))
        .collect();
    assert_eq!(
        read,
        [
            (keep, "keep", "Pairing on reviews"),
            (change, "change", "Merge approved MRs the same day")
        ]
    );
    assert!(db.remove_retro_note(URL, "1", keep).await.unwrap());
    assert!(!db.remove_retro_note(URL, "1", keep).await.unwrap());
    // Another project's note is not this one's to touch.
    assert!(!db.edit_retro_note(URL, "2", change, "x").await.unwrap());
    assert!(db.forget_project(URL, "1").await.unwrap());
    assert!(db
        .load_retro_notes(URL, "1", "v2")
        .await
        .unwrap()
        .is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_ticket_choice_is_kept_replaced_forgotten_and_goes_with_the_project() {
    let (db, dir) = db().await;
    assert!(db.load_ticket_choices(URL, "1").await.unwrap().is_empty());
    let choice = |ticket: Option<&str>| TicketChoice {
        tracker: "Redmine".into(),
        ticket: ticket.map(str::to_string),
        chosen_at: "2026-12-17T10:00:00Z".into(),
    };
    db.set_ticket_choice(URL, "1", "195", Some(&choice(Some("3987"))))
        .await
        .unwrap();
    db.set_ticket_choice(URL, "1", "188", Some(&choice(None)))
        .await
        .unwrap();
    // A second choice replaces the first.
    db.set_ticket_choice(URL, "1", "195", Some(&choice(Some("4012"))))
        .await
        .unwrap();
    let choices = db.load_ticket_choices(URL, "1").await.unwrap();
    assert_eq!(choices.len(), 2);
    assert_eq!(choices["195"], choice(Some("4012")));
    assert_eq!(choices["188"].ticket, None, "no ticket is a choice too");
    assert!(db.load_ticket_choices(URL, "2").await.unwrap().is_empty());

    // Back to the detected ticket.
    db.set_ticket_choice(URL, "1", "188", None).await.unwrap();
    let choices = db.load_ticket_choices(URL, "1").await.unwrap();
    assert_eq!(choices.keys().collect::<Vec<_>>(), ["195"]);

    assert!(db.forget_project(URL, "1").await.unwrap());
    assert!(db.load_ticket_choices(URL, "1").await.unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn ticket_misses_are_replaced_by_tracker_and_go_with_the_project() {
    let (db, dir) = db().await;
    assert!(db
        .load_ticket_misses(URL, "1", "Redmine")
        .await
        .unwrap()
        .is_empty());
    let miss = |ticket: &str, no_access: bool| TicketMiss {
        ticket: ticket.into(),
        no_access,
        checked_at: "2026-12-18T09:00:00Z".into(),
    };
    db.save_ticket_misses(URL, "1", "Redmine", &[miss("3", false), miss("49", true)])
        .await
        .unwrap();
    db.save_ticket_misses(URL, "1", "Jira", &[miss("7", false)])
        .await
        .unwrap();
    assert_eq!(
        db.load_ticket_misses(URL, "1", "Redmine").await.unwrap(),
        [miss("3", false), miss("49", true)]
    );
    // A save replaces the tracker's misses, not another tracker's.
    db.save_ticket_misses(URL, "1", "Redmine", &[miss("49", true)])
        .await
        .unwrap();
    assert_eq!(
        db.load_ticket_misses(URL, "1", "Redmine").await.unwrap(),
        [miss("49", true)]
    );
    assert_eq!(
        db.load_ticket_misses(URL, "1", "Jira").await.unwrap().len(),
        1
    );
    assert!(db
        .load_ticket_misses(URL, "2", "Redmine")
        .await
        .unwrap()
        .is_empty());

    assert!(db.forget_project(URL, "1").await.unwrap());
    assert!(db
        .load_ticket_misses(URL, "1", "Jira")
        .await
        .unwrap()
        .is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn an_mr_s_last_visit_is_kept_replaced_and_goes_with_the_project() {
    let (db, dir) = db().await;
    assert!(db.load_visits(URL, "1").await.unwrap().is_empty());
    let visit = |at: &str, head: Option<&str>| Visit {
        at: at.into(),
        seen_until: "2026-12-17T09:00:00Z".into(),
        head: head.map(str::to_string),
    };
    for (id, seen) in [
        ("7", visit("2026-12-17T10:00:00Z", Some("a"))),
        ("8", visit("2026-12-17T11:00:00Z", None)),
        ("7", visit("2026-12-18T10:00:00Z", Some("b"))),
        // Written late: the later visit stays.
        ("7", visit("2026-12-16T10:00:00Z", Some("old"))),
    ] {
        db.save_visit(URL, "1", id, &seen).await.unwrap();
    }
    let visits = db.load_visits(URL, "1").await.unwrap();
    assert_eq!(visits.len(), 2);
    assert_eq!(visits["7"], visit("2026-12-18T10:00:00Z", Some("b")));
    assert!(db.load_visits(URL, "2").await.unwrap().is_empty());
    assert!(db.forget_project(URL, "1").await.unwrap());
    assert!(db.load_visits(URL, "1").await.unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}
