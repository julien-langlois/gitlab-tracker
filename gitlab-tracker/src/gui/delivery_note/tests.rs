use super::*;

async fn demo() -> App {
    crate::demo::demo_app(crate::config::AppConfig::default()).await
}

fn note(app: &App, since: Option<DateTime<Utc>>, settings: &Settings) -> Note {
    build(
        app,
        "staging",
        Some("staging".into()),
        since,
        Utc::now(),
        settings,
    )
}

#[tokio::test]
async fn the_note_lists_by_ticket_what_reached_the_branch() {
    let app = demo().await;
    let settings = Settings::default();
    let all = note(&app, None, &settings);
    assert!(!all.is_empty());
    // Every MR named is on the branch, once.
    let entries: Vec<&Entry> = all
        .groups
        .iter()
        .flat_map(|g| &g.entries)
        .chain(&all.partial)
        .collect();
    let mut ids: Vec<&str> = entries
        .iter()
        .flat_map(|e| e.mrs.iter().map(|m| m.id.as_str()))
        .collect();
    for id in &ids {
        let mr = app.mrs.iter().find(|m| m.id == *id).expect("a tracked MR");
        assert!(on(&app, mr, "staging"), "!{id} is not on staging");
    }
    let n = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), n, "an MR listed twice");
    // A ticket shows once, with all its MRs there.
    let tickets: Vec<&str> = entries
        .iter()
        .filter_map(|e| e.ticket.as_ref().map(|t| t.id.as_str()))
        .collect();
    let mut unique = tickets.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), tickets.len(), "{tickets:?}");
    // Within a group, the tickets come before the MRs without one.
    for g in &all.groups {
        let first_bare = g.entries.iter().position(|e| e.ticket.is_none());
        let last_ticket = g.entries.iter().rposition(|e| e.ticket.is_some());
        if let (Some(bare), Some(ticket)) = (first_bare, last_ticket) {
            assert!(ticket < bare, "{}", g.title);
        }
    }
    // Complete tickets lack nothing; the partial ones say what they lack.
    for g in &all.groups {
        assert!(g.entries.iter().all(|e| e.missing.is_empty()));
    }
    assert!(all.partial.iter().all(|e| !e.missing.is_empty()));
}

#[tokio::test]
async fn partial_tickets_are_set_apart_only_when_asked() {
    let app = demo().await;
    let apart = note(&app, None, &Settings::default());
    let mixed = note(
        &app,
        None,
        &Settings {
            partial: false,
            ..Settings::default()
        },
    );
    assert!(mixed.partial.is_empty());
    assert_eq!(apart.counts(), mixed.counts());
}

#[tokio::test]
async fn the_period_bounds_the_note() {
    let app = demo().await;
    let settings = Settings::default();
    let empty = note(&app, Some(Utc::now()), &settings);
    assert!(empty.is_empty());
    let text = markdown(&empty, &settings);
    assert!(text.contains("Nothing reached the branch"), "{text}");
    let all = note(&app, None, &settings).counts();
    let week = note(
        &app,
        Some(Utc::now() - chrono::Duration::days(7)),
        &settings,
    )
    .counts();
    assert!(week.1 <= all.1);
}

#[tokio::test]
async fn the_note_groups_by_ticket_type_with_the_bare_mrs_last() {
    let app = demo().await;
    let settings = Settings {
        grouping: Grouping::TicketType,
        partial: false,
        ..Settings::default()
    };
    let note = note(&app, None, &settings);
    let titles: Vec<&str> = note.groups.iter().map(|g| g.title.as_str()).collect();
    if let Some(i) = titles.iter().position(|t| *t == "Without a ticket") {
        assert_eq!(i, titles.len() - 1, "{titles:?}");
        assert!(note.groups[i].entries.iter().all(|e| e.ticket.is_none()));
    }
    for g in note.groups.iter().filter(|g| g.title != "Without a ticket") {
        assert!(g.entries.iter().all(|e| e.ticket.is_some()), "{}", g.title);
    }
}

fn sample() -> Note {
    let ticket = LinkedTicket {
        schema_version: gitlab_tracker_core::LINKED_TICKET_SCHEMA_VERSION,
        id: "4310".into(),
        subject: "CSV *export*".into(),
        status: "Delivered".into(),
        url: "https://tracker/issues/4310".into(),
        author: None,
        assignee: None,
        time_estimate: None,
        time_spent: Some(5400),
        time_remaining: None,
        tracker_type: None,
        priority: None,
        version: None,
        start_date: None,
        done_ratio: None,
    };
    let mr = |id: &str| MrRef {
        id: id.into(),
        title: format!("feat: {id}"),
        url: format!("https://gitlab/p/-/merge_requests/{id}"),
    };
    Note {
        project: "Orbit API".into(),
        branch: "staging".into(),
        environment: Some("recette".into()),
        since: None,
        until: Utc::now(),
        groups: vec![Group {
            title: "v2.4.0".into(),
            entries: vec![
                Entry {
                    ticket: Some(ticket.clone()),
                    mrs: vec![mr("208")],
                    missing: Vec::new(),
                },
                Entry {
                    ticket: None,
                    mrs: vec![mr("219")],
                    missing: Vec::new(),
                },
            ],
        }],
        partial: vec![Entry {
            ticket: Some(LinkedTicket {
                id: "4188".into(),
                ..ticket
            }),
            mrs: vec![mr("205")],
            missing: vec![mr("214")],
        }],
    }
}

#[test]
fn the_markdown_links_escapes_and_says_what_is_missing() {
    let note = sample();
    let text = markdown(&note, &Settings::default());
    assert!(text.starts_with("# Delivery to recette — "), "{text}");
    assert!(text.contains("## v2.4.0"), "{text}");
    assert!(
        text.contains("- [#4310](https://tracker/issues/4310) CSV \\*export\\* — *Delivered*"),
        "{text}"
    );
    assert!(
        text.contains("  - [!208](https://gitlab/p/-/merge_requests/208) feat: 208"),
        "{text}"
    );
    // An MR without a ticket is its own line, without MRs under it.
    assert!(text.contains("- [!219](https://gitlab/p/-/merge_requests/219) feat: 219\n"));
    assert!(text.contains("## Delivered in part · 1"), "{text}");
    assert!(text.contains("1 of 2 MRs there; not yet: !214"), "{text}");
    // No time unless asked.
    assert!(!text.contains("1.5 h"));
    let plain = markdown(
        &note,
        &Settings {
            links: false,
            time: true,
            mrs: false,
            ..Settings::default()
        },
    );
    assert!(!plain.contains("](http"), "{plain}");
    assert!(
        plain.contains("#4310 CSV \\*export\\* — *Delivered* · 1.5 h"),
        "{plain}"
    );
    assert!(!plain.contains("!208"), "{plain}");
}

#[test]
fn the_delivered_moments_round_trip() {
    let mut state = State::default();
    state
        .delivered
        .insert(("42".into(), "staging".into()), 1_764_000_000);
    let saved = state.saved();
    let mut back = State::default();
    back.load(&saved);
    assert_eq!(
        back.delivered_at("42", "staging").map(|t| t.timestamp()),
        Some(1_764_000_000)
    );
    assert!(back.delivered_at("42", "production").is_none());
}
