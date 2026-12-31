use super::*;
use gitlab_tracker_core::{LinkedTicket, TrackerError, TrackerProvider};

/// Takes every `#n` of the title as a reference; knows ticket 3987, keeps 49
/// out of the key's reach, has no other.
struct Tracker;

#[async_trait::async_trait]
impl TrackerProvider for Tracker {
    fn name(&self) -> &'static str {
        "Redmine"
    }
    fn detect_ticket_id(&self, title: &str, _: &str) -> Option<String> {
        self.find_ticket_references(title, "")
            .first()
            .map(|r| r.id.clone())
    }
    fn find_ticket_references(&self, title: &str, _: &str) -> Vec<TicketReference> {
        title
            .split('#')
            .skip(1)
            .map(|rest| TicketReference {
                id: rest.chars().take_while(char::is_ascii_digit).collect(),
                in_title: true,
                excerpt: String::new(),
            })
            .collect()
    }
    async fn fetch_ticket(&self, id: &str) -> Result<LinkedTicket, TrackerError> {
        match id {
            "3987" => Ok(serde_json::from_value(serde_json::json!({
                "schema_version": gitlab_tracker_core::LINKED_TICKET_SCHEMA_VERSION,
                "id": id, "subject": "Pool", "status": "Assigned", "url": "u"
            }))
            .unwrap()),
            "49" => Err(TrackerError::NoAccess(id.into())),
            _ => Err(TrackerError::NotFound(id.into())),
        }
    }
    fn ticket_url(&self, id: &str) -> String {
        id.into()
    }
}

/// MR 1 names only tickets the tracker lacks, MR 2 a missing one then a real
/// one, MR 3 one out of reach, MR 4 a real one.
fn app() -> App {
    let mut app = crate::app::tests::test_app();
    app.tracker = Some(Arc::new(Tracker));
    for (id, title) in [
        ("1", "Argument #1 failed, see #2"),
        ("2", "Finding #7 for #3987"),
        ("3", "Lounge access #49"),
        ("4", "Refs #3987"),
    ] {
        app.mrs
            .push(TrackedMr::placeholder(id.into(), title.into(), None));
    }
    app
}

async fn settle(
    app: &mut App,
    tx: &UnboundedSender<AppEvent>,
    rx: &mut tokio::sync::mpsc::UnboundedReceiver<AppEvent>,
) -> bool {
    let mut saved = false;
    while let Ok(Some(event)) =
        tokio::time::timeout(std::time::Duration::from_millis(200), rx.recv()).await
    {
        saved |= app.apply_event(event, Arc::new(Semaphore::new(1)), tx, &mut HashMap::new());
    }
    app.flush_pending_sort();
    saved
}

fn miss(ticket: &str, no_access: bool, checked_at: &str) -> TicketMiss {
    TicketMiss {
        ticket: ticket.into(),
        no_access,
        checked_at: checked_at.into(),
    }
}

fn ids(troubles: &[(&TrackedMr, &TicketTrouble)]) -> Vec<String> {
    troubles.iter().map(|(mr, _)| mr.id.clone()).collect()
}

#[tokio::test]
async fn the_mrs_whose_tickets_the_tracker_cannot_give_are_to_check() {
    let mut app = app();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    for id in ["1", "2", "3", "4"] {
        app.sync_linked_ticket(id, false, false, &tx);
    }
    assert!(settle(&mut app, &tx, &mut rx).await, "the misses are saved");

    assert_eq!(ids(&app.ticket_troubles_of(false)), ["1", "3"]);
    let first = &app.ticket_troubles["1"];
    assert_eq!((first.ticket.as_str(), first.no_access), ("1", false));
    assert!(app.ticket_troubles["3"].no_access, "a 403 says no access");
    // MR 2 fell back on its real ticket: set right by itself.
    assert_eq!(ids(&app.ticket_troubles_of(true)), ["2"]);
    assert_eq!(app.ticket_troubles["2"].stand_in.as_deref(), Some("3987"));
    assert!(app.ticket_to_check("1") && !app.ticket_to_check("2"));

    // The view lists them.
    let view = app
        .filter_defs
        .iter()
        .position(|d| d.id == TICKETS_TO_CHECK)
        .expect("registered");
    assert_eq!(app.filter_count(view, false), 2);

    // A choice by hand takes the MR off the list.
    app.set_ticket_pick("1", TicketPick::NoTicket, &tx);
    app.flush_pending_sort();
    assert_eq!(ids(&app.ticket_troubles_of(false)), ["3"]);
}

#[tokio::test]
async fn misses_are_saved_restored_and_asked_again_after_a_day() {
    let mut app = app();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    app.sync_linked_ticket("3", false, false, &tx);
    settle(&mut app, &tx, &mut rx).await;
    let saved = app.ticket_misses().expect("a tracker");
    assert_eq!(saved.tracker, "Redmine");
    assert_eq!(
        saved
            .misses
            .iter()
            .map(|m| (m.ticket.as_str(), m.no_access))
            .collect::<Vec<_>>(),
        [("49", true)]
    );

    // At the next start: an answer under a day old holds, an older one is dropped.
    let now = Utc::now();
    let fresh = (now - chrono::TimeDelta::hours(2)).to_rfc3339();
    let stale = (now - chrono::TimeDelta::hours(30)).to_rfc3339();
    let mut next = self::app();
    next.restore_ticket_misses(
        vec![
            miss("49", true, &fresh),
            miss("1", false, &stale),
            miss("2", false, &fresh),
        ],
        now,
    );
    next.flush_pending_sort();
    assert!(next
        .ticket_lookup("49")
        .is_some_and(TicketLookup::unreadable));
    assert!(next.ticket_lookup("1").is_none(), "asked again");
    assert_eq!(ids(&next.ticket_troubles_of(false)), ["3"]);

    // A day after the answer the tracker is asked again, and still has no #49 to give.
    next.expire_ticket_misses(now + chrono::TimeDelta::hours(21), &tx);
    assert!(next.ticket_lookup("49").is_some(), "not a day old yet");
    next.expire_ticket_misses(now + chrono::TimeDelta::hours(23), &tx);
    assert!(next.ticket_lookup("49").is_none(), "forgotten, asked again");
    assert!(settle(&mut next, &tx, &mut rx).await);
    assert!(next
        .ticket_lookup("49")
        .is_some_and(TicketLookup::unreadable));
    // #2 expired too: MR 1, which names it, was read again and is back.
    assert_eq!(ids(&next.ticket_troubles_of(false)), ["1", "3"]);
}

#[tokio::test]
async fn a_ticket_the_tracker_gives_again_is_no_miss() {
    let mut app = app();
    app.restore_ticket_misses(
        vec![miss("3987", false, &Utc::now().to_rfc3339())],
        Utc::now(),
    );
    let ticket = Tracker.fetch_ticket("3987").await.map(Box::new);
    app.on_ticket_looked_up("3987", ticket);
    assert!(app.ticket_misses().expect("a tracker").misses.is_empty());
}

#[test]
fn without_a_tracker_nothing_is_to_check_or_saved() {
    let mut app = app();
    app.tracker = None;
    app.restore_ticket_misses(vec![miss("1", false, &Utc::now().to_rfc3339())], Utc::now());
    app.flush_pending_sort();
    assert!(app.ticket_troubles.is_empty());
    assert!(app.ticket_misses().is_none());
}
