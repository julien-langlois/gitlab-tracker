use super::*;
use gitlab_tracker_core::{TicketReference, TrackerProvider};

/// Detects the first `#n` of the title; knows ticket 3987 only.
struct Tracker(&'static str);

#[async_trait::async_trait]
impl TrackerProvider for Tracker {
    fn name(&self) -> &'static str {
        self.0
    }
    fn detect_ticket_id(&self, title: &str, _: &str) -> Option<String> {
        let (_, rest) = title.split_once('#')?;
        Some(rest.chars().take_while(char::is_ascii_digit).collect())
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
            "3987" => {}
            // A ticket in a project the key may not see.
            "403" => return Err(TrackerError::NoAccess(id.into())),
            _ => return Err(TrackerError::NotFound(id.into())),
        }
        Ok(serde_json::from_value(serde_json::json!({
            "schema_version": gitlab_tracker_core::LINKED_TICKET_SCHEMA_VERSION,
            "id": id, "subject": "Connection pool exhausted", "status": "Assigned", "url": "u"
        }))
        .unwrap())
    }
    fn ticket_url(&self, id: &str) -> String {
        id.into()
    }
}

/// An app on `tracker` with MR 195, whose title names `#1`.
fn app(tracker: &'static str) -> App {
    let mut app = crate::app::tests::test_app();
    app.tracker = Some(Arc::new(Tracker(tracker)));
    app.mrs.push(TrackedMr::placeholder(
        "195".into(),
        "Argument #1 failed".into(),
        None,
    ));
    app
}

/// Applies the events the background reads send, until none is left.
async fn settle(app: &mut App, tx: &UnboundedSender<AppEvent>, rx: &mut UnboundedReceiver) {
    while let Ok(Some(event)) =
        tokio::time::timeout(std::time::Duration::from_millis(200), rx.recv()).await
    {
        app.apply_event(event, Arc::new(Semaphore::new(1)), tx, &mut HashMap::new());
    }
}
type UnboundedReceiver = tokio::sync::mpsc::UnboundedReceiver<AppEvent>;

#[tokio::test]
async fn the_ticket_picked_wins_over_the_one_the_mr_names() {
    let mut app = app("Redmine");
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    assert_eq!(app.ticket_ref(&app.mrs[0]).as_deref(), Some("1"));

    let saved = app.set_ticket_pick("195", TicketPick::Ticket("3987".into()), &tx);
    let choice = saved.flatten().expect("a choice to keep");
    assert_eq!(
        (choice.tracker.as_str(), choice.ticket.as_deref()),
        ("Redmine", Some("3987"))
    );
    settle(&mut app, &tx, &mut rx).await;
    let linked = app.mrs[0].linked_ticket.clone().expect("linked");
    assert_eq!(linked.id, "3987");

    // A read of the detected ticket that comes back late is ignored.
    let mut stale = linked.clone();
    stale.id = "1".into();
    app.apply_event(
        AppEvent::TrackerTicketLoaded {
            mr_id: "195".into(),
            ticket: Box::new(stale),
        },
        Arc::new(Semaphore::new(1)),
        &tx,
        &mut HashMap::new(),
    );
    assert_eq!(app.mrs[0].linked_ticket.as_ref().unwrap().id, "3987");

    // The title may change: the choice stays.
    app.mrs[0].data.title = "Argument #2 failed".into();
    assert_eq!(app.ticket_ref(&app.mrs[0]).as_deref(), Some("3987"));
}

#[tokio::test]
async fn no_ticket_unlinks_the_mr_and_back_to_detection_reads_it_again() {
    let mut app = app("Redmine");
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    app.mrs[0].linked_ticket = Some(Tracker("x").fetch_ticket("3987").await.unwrap());

    let saved = app.set_ticket_pick("195", TicketPick::NoTicket, &tx);
    assert_eq!(saved.flatten().map(|c| c.ticket), Some(None));
    assert!(app.mrs[0].linked_ticket.is_none());
    assert_eq!(app.ticket_ref(&app.mrs[0]), None);
    assert!(rx.try_recv().is_err(), "nothing asked of the tracker");

    // Back to the detected ticket: the choice goes, #1 is read (and is missing).
    let saved = app.set_ticket_pick("195", TicketPick::Detected, &tx);
    assert_eq!(saved, Some(None), "the stored choice is forgotten");
    assert!(app.ticket_choice("195").is_none());
    settle(&mut app, &tx, &mut rx).await;
    assert!(matches!(
        app.ticket_lookup("1"),
        Some(TicketLookup::Missing)
    ));
    assert!(app.mrs[0].linked_ticket.is_none());
}

#[tokio::test]
async fn a_choice_made_on_another_tracker_is_ignored() {
    let mut app = app("Jira");
    app.ticket_choices.insert(
        "195".into(),
        TicketChoice {
            tracker: "Redmine".into(),
            ticket: Some("3987".into()),
            chosen_at: "2026-12-17T10:00:00Z".into(),
        },
    );
    assert!(app.ticket_choice("195").is_none());
    assert_eq!(app.ticket_ref(&app.mrs[0]).as_deref(), Some("1"));
}

#[tokio::test]
async fn the_picker_asks_the_tracker_once_per_ticket() {
    let mut app = app("Redmine");
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    // A ticket an MR is linked to is known at once.
    let mut other = TrackedMr::placeholder("196".into(), "Other".into(), None);
    other.linked_ticket = Some(Tracker("x").fetch_ticket("3987").await.unwrap());
    app.mrs.push(other);

    app.look_up_tickets(vec!["03987".into(), "1".into()], &tx);
    assert!(matches!(
        app.ticket_lookup("3987"),
        Some(TicketLookup::Found(_))
    ));
    assert!(matches!(
        app.ticket_lookup("1"),
        Some(TicketLookup::Loading)
    ));
    // Asked again while in flight: not sent twice.
    app.look_up_tickets(vec!["1".into()], &tx);
    settle(&mut app, &tx, &mut rx).await;
    assert!(matches!(
        app.ticket_lookup("1"),
        Some(TicketLookup::Missing)
    ));
}

#[tokio::test]
async fn without_a_tracker_nothing_is_picked() {
    let mut app = crate::app::tests::test_app();
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    app.mrs
        .push(TrackedMr::placeholder("195".into(), "#1".into(), None));
    assert_eq!(app.set_ticket_pick("195", TicketPick::NoTicket, &tx), None);
    assert!(app.ticket_choices.is_empty());
}

/// The MR names `#1`, which the tracker lacks, then `#3987`: once the tracker
/// says so, the MR is linked to `#3987`, by itself. An MR whose every number is
/// missing settles on the first, without asking again and again.
#[tokio::test]
async fn a_ticket_the_tracker_lacks_gives_way_to_the_next_reference() {
    let mut app = app("Redmine");
    app.mrs[0].title = "Argument #1 failed, see #3987".into();
    app.mrs
        .push(TrackedMr::placeholder("196".into(), "Only #2".into(), None));
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    assert_eq!(app.detected_ticket(&app.mrs[0]).as_deref(), Some("1"));

    app.sync_linked_ticket("195", false, false, &tx);
    app.sync_linked_ticket("196", false, false, &tx);
    settle(&mut app, &tx, &mut rx).await;

    assert!(matches!(
        app.ticket_lookup("1"),
        Some(TicketLookup::Missing)
    ));
    assert_eq!(app.ticket_ref(&app.mrs[0]).as_deref(), Some("3987"));
    let linked = app.mrs[0].linked_ticket.as_ref().map(|t| t.id.as_str());
    assert_eq!(linked, Some("3987"));
    // Nothing better: the first, still unlinked, and not asked again.
    assert_eq!(app.ticket_ref(&app.mrs[1]).as_deref(), Some("2"));
    assert!(app.mrs[1].linked_ticket.is_none());
    app.sync_linked_ticket("196", true, false, &tx);
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(200), rx.recv())
            .await
            .is_err(),
        "a missing ticket is not read again"
    );
}

/// A 403 on one ticket is that ticket out of the key's reach, not the key
/// refused: no "replace the key" banner, and the MR moves on to its next one.
#[tokio::test]
async fn a_ticket_out_of_reach_gives_way_and_does_not_blame_the_key() {
    let mut app = app("Redmine");
    app.mrs[0].title = "Private #403, then #3987".into();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    app.sync_linked_ticket("195", false, false, &tx);
    settle(&mut app, &tx, &mut rx).await;
    assert!(matches!(
        app.ticket_lookup("403"),
        Some(TicketLookup::NoAccess)
    ));
    assert!(!app.tracker_key_refused, "the key is fine");
    let linked = app.mrs[0].linked_ticket.as_ref().map(|t| t.id.as_str());
    assert_eq!(linked, Some("3987"));
}
