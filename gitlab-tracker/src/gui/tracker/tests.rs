use super::*;
use crate::gui::tracker::drift::Drifting;
use crate::gui::tracker::summary::{Facts, Inputs, Urgency};

fn ticket(id: &str, status: &str, kind: Option<&str>, spent: u32, estimate: u32) -> LinkedTicket {
    LinkedTicket {
        schema_version: gitlab_tracker_core::LINKED_TICKET_SCHEMA_VERSION,
        id: id.into(),
        subject: format!("Ticket {id}"),
        status: status.into(),
        url: format!("https://tracker.example/issues/{id}"),
        author: None,
        assignee: Some("Julien Langlois".into()),
        time_estimate: (estimate > 0).then_some(estimate * 3600),
        time_spent: Some(spent * 3600),
        time_remaining: None,
        tracker_type: kind.map(str::to_string),
        priority: None,
        version: None,
        start_date: None,
        done_ratio: None,
    }
}

fn mr(index: usize, stage: Option<usize>, milestone: Option<&str>, due: Option<&str>) -> RowMr {
    RowMr {
        index,
        id: (100 + index).to_string(),
        title: format!("MR {index}"),
        stage,
        milestone: milestone.map(str::to_string),
        due: due.map(str::to_string),
    }
}

fn row(ticket: LinkedTicket, mrs: Vec<RowMr>) -> Row {
    Row { ticket, mrs }
}

/// Three tickets: one in v1 (due on the 20th) and shipped, one in v1 and v2
/// still in review, one with no milestone.
fn rows() -> Vec<Row> {
    vec![
        row(
            ticket("1", "Closed", Some("Bug"), 3, 4),
            vec![mr(0, Some(4), Some("v1"), Some("2026-12-20"))],
        ),
        row(
            ticket("2", "In Progress", Some("Feature"), 10, 8),
            vec![
                mr(1, Some(1), Some("v1"), Some("2026-12-20")),
                mr(2, Some(0), Some("v2"), None),
            ],
        ),
        row(
            ticket("3", "New", None, 0, 2),
            vec![mr(3, Some(1), None, None)],
        ),
    ]
}

fn statuses() -> Vec<gitlab_tracker_core::TicketTransitionTarget> {
    ["New", "In Progress", "Closed"]
        .iter()
        .map(|label| gitlab_tracker_core::TicketTransitionTarget {
            id: (*label).into(),
            label: (*label).into(),
            closed: *label == "Closed",
        })
        .collect()
}

fn facts(rows: &[Row], scope: &Scope, today: &str, closed: &[GitLabMilestone]) -> Facts {
    let (milestones, _) = milestones_of(rows);
    let statuses = statuses();
    Facts::new(Inputs {
        rows,
        scope,
        milestones: &milestones,
        closed,
        statuses: Some(&statuses),
        drifting: &[] as &[Drifting],
        production: "production",
        last_stage: 4,
        orphans: 2,
        today: chrono::NaiveDate::parse_from_str(today, "%Y-%m-%d").unwrap(),
    })
}

use crate::models::GitLabMilestone;

#[test]
fn a_scope_keeps_the_tickets_with_an_mr_in_its_milestone() {
    let rows = rows();
    let ids = |scope: Scope| -> Vec<String> {
        rows.iter()
            .filter(|r| scope.holds(r))
            .map(|r| r.ticket.id.clone())
            .collect()
    };
    assert_eq!(ids(Scope::All), ["1", "2", "3"]);
    assert_eq!(ids(Scope::Milestone("v1".into())), ["1", "2"]);
    // A ticket split over two milestones shows in both.
    assert_eq!(ids(Scope::Milestone("v2".into())), ["2"]);
    assert_eq!(ids(Scope::NoMilestone), ["3"]);
}

#[test]
fn milestones_come_by_due_date_those_without_one_last() {
    let (milestones, unplanned) = milestones_of(&rows());
    assert_eq!(
        milestones,
        [
            ("v1".to_string(), Some("2026-12-20".to_string())),
            ("v2".to_string(), None)
        ]
    );
    assert!(unplanned);
}

#[test]
fn the_summary_adds_up_the_tickets_in_scope() {
    let rows = rows();
    let all = facts(&rows, &Scope::All, "2026-12-09", &[]);
    assert_eq!((all.tickets, all.mrs, all.orphans, all.over), (3, 4, 2, 1));
    assert_eq!((all.spent, all.estimate), (13 * 3600, 14 * 3600));
    // The tracker's statuses in its order, those without a ticket left out.
    assert_eq!(
        all.statuses,
        [
            ("New".to_string(), 1),
            ("In Progress".to_string(), 1),
            ("Closed".to_string(), 1)
        ]
    );
    // Only #1 has its every MR on production.
    assert_eq!(all.shipped, Some(1));
    assert_eq!(all.in_step, Some(3));
    let kinds: Vec<&str> = all.types.iter().map(|t| t.0.as_str()).collect();
    assert_eq!(kinds, ["Feature", "Bug", "No type"]);
}

#[test]
fn past_four_ticket_types_the_rest_are_added_up() {
    let rows: Vec<Row> = (0..6)
        .map(|i| {
            row(
                ticket(&i.to_string(), "New", Some(&format!("T{i}")), 6 - i, 0),
                vec![mr(i as usize, Some(1), None, None)],
            )
        })
        .collect();
    let f = facts(&rows, &Scope::All, "2026-12-09", &[]);
    let kinds: Vec<(&str, u32)> = f.types.iter().map(|t| (t.0.as_str(), t.1 / 3600)).collect();
    assert_eq!(
        kinds,
        [("T0", 6), ("T1", 5), ("T2", 4), ("Other", 3 + 2 + 1)]
    );
}

#[test]
fn the_due_date_is_gitlabs_and_says_how_close_it_is() {
    let rows = rows();
    let v1 = Scope::Milestone("v1".into());
    let due = |scope: &Scope, today: &str, closed: &[GitLabMilestone]| {
        facts(&rows, scope, today, closed).due
    };
    let (text, urgency) = due(&v1, "2026-12-09", &[]).expect("v1 has a due date");
    assert!(text.contains("in 11 days"), "{text}");
    assert_eq!(urgency, Urgency::Soon);
    assert_eq!(due(&v1, "2026-11-01", &[]).unwrap().1, Urgency::Later);
    let (late, urgency) = due(&v1, "2026-12-22", &[]).unwrap();
    assert!(late.contains("2 days overdue"), "{late}");
    assert_eq!(urgency, Urgency::Overdue);
    // Every ticket: the next milestone with a date.
    let (next, _) = due(&Scope::All, "2026-12-09", &[]).unwrap();
    assert!(next.starts_with("next: v1"), "{next}");
    // None once past, nor for a milestone without a date or closed on GitLab.
    assert!(due(&Scope::All, "2026-12-21", &[]).is_none());
    assert!(due(&Scope::Milestone("v2".into()), "2026-12-09", &[]).is_none());
    let closed = GitLabMilestone {
        title: "v1".into(),
        due_date: Some("2026-12-20".into()),
        description: None,
        state: Some("closed".into()),
        start_date: None,
    };
    assert!(due(&v1, "2026-12-09", &[closed]).is_none());
    assert!(due(&Scope::NoMilestone, "2026-12-09", &[]).is_none());
}

#[tokio::test]
async fn a_ticket_linked_from_several_mrs_is_one_row() {
    let app = crate::demo::demo_app(crate::config::AppConfig::default()).await;
    let rows = rows_by_ticket(app.mrs.iter().enumerate(), |_| None);
    let mut ids: Vec<&str> = rows.iter().map(|r| r.ticket.id.as_str()).collect();
    let total = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), total, "a ticket shows once");
    // The demo's #4302 is split over a stack of three MRs.
    let split = rows.iter().find(|r| r.ticket.id == "4302").expect("#4302");
    assert_eq!(split.mrs.len(), 3);
    let linked = app.mrs.iter().filter(|m| m.linked_ticket.is_some()).count();
    assert_eq!(rows.iter().map(|r| r.mrs.len()).sum::<usize>(), linked);
}

#[tokio::test]
async fn each_mr_sits_on_the_step_it_reached() {
    let app = crate::demo::demo_app(crate::config::AppConfig::default()).await;
    let (_, branches) = crate::gui::milestones::flow_of(&app);
    let stages = journey::Stages::new(&branches);
    let last = stages.count() - 1;
    let rows = rows_by_ticket(app.mrs.iter().enumerate(), |mr| stages.of(&app, mr));
    let steps = |id: &str| -> Vec<Option<usize>> {
        let row = rows.iter().find(|r| r.ticket.id == id).expect(id);
        row.mrs.iter().map(|m| m.stage).collect()
    };
    // #4302: a draft and two in review.
    let mut split = steps("4302");
    split.sort();
    assert_eq!(split, [Some(0), Some(1), Some(1)]);
    // #4102: on production for weeks.
    assert_eq!(steps("4102"), [Some(last)]);
    // #4310: merged, not on production yet.
    let csv = steps("4310")[0].expect("merged");
    assert!((2..last).contains(&csv), "{csv} of {last}");
}

#[test]
fn every_step_has_a_column_even_without_tracked_branches() {
    // Draft, in review, merged.
    assert_eq!(journey::Stages::new(&[]).count(), 3);
    let flow = ["main".to_string(), "staging".into(), "production".into()];
    assert_eq!(journey::Stages::new(&flow).count(), 5);
}
