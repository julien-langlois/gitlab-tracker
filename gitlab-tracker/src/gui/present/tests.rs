use super::*;

async fn demo() -> App {
    crate::demo::demo_app(crate::config::AppConfig::default()).await
}

fn deck(app: &App, milestone: &str) -> Deck {
    deck_to(app, milestone, "production")
}

fn deck_to(app: &App, milestone: &str, last: &str) -> Deck {
    build(
        app,
        milestone,
        None,
        last,
        &|mr| {
            app.branch_presence(mr, last)
                .is_some_and(|p| !p.is_missing())
        },
        &|mr| mr.merged_at.as_deref().and_then(parse),
    )
}

#[tokio::test]
async fn a_slide_per_ticket_every_mr_of_which_is_in_production() {
    let app = demo().await;
    let d = deck(&app, "Security audit");
    assert_eq!(d.len(), d.slides.len() + 1);
    assert!(d.tickets >= 1);
    for s in &d.slides {
        for m in &s.mrs {
            let mr = app.mrs.iter().find(|x| x.id == m.id).expect("tracked");
            assert_eq!(mr.state, GitlabMrState::Merged, "!{}", m.id);
            assert_eq!(mr.milestone.as_deref(), Some("Security audit"));
            // The author is never among the reviewers.
            assert!(!m.reviewers.contains(&m.author));
        }
        match &s.ticket {
            Some(t) => assert_eq!(s.key, format!("#{}", t.id)),
            None => assert_eq!(s.mrs.len(), 1),
        }
    }
    // Ticket types first, the commonest first; the MRs without one last.
    let rank: Vec<&str> = d.by_type.iter().map(|(k, _)| k.as_str()).collect();
    if let Some(bare) = rank.iter().position(|k| k.is_empty()) {
        assert_eq!(bare, rank.len() - 1);
    }
    let total: usize = d.by_type.iter().map(|(_, n)| n).sum();
    assert_eq!(total, d.slides.len());
    // The slides follow the agenda.
    let kinds: Vec<String> = d
        .slides
        .iter()
        .map(|s| s.kind.clone().unwrap_or_default())
        .collect();
    let positions: Vec<usize> = kinds
        .iter()
        .map(|k| rank.iter().position(|r| r == k).unwrap())
        .collect();
    assert!(positions.windows(2).all(|w| w[0] <= w[1]), "{kinds:?}");
}

#[tokio::test]
async fn a_milestone_nothing_reached_has_only_its_opening_slide() {
    let app = demo().await;
    let d = deck(&app, "No such milestone");
    assert_eq!(d.len(), 1);
    assert!(d.by_type.is_empty());
    assert_eq!((d.tickets, d.merged, d.under_way), (0, 0, 0));
    assert_eq!(d.median_days, None);
}

#[test]
fn the_summary_is_the_descriptions_first_paragraph() {
    let text = "<!-- template\nfill me -->\n## What\n\nFinding #5: a 500 returned\nthe backtrace.\n\nMore.";
    assert_eq!(
        first_paragraph(text).as_deref(),
        Some("Finding #5: a 500 returned the backtrace.")
    );
    assert_eq!(first_paragraph("## Only a heading\n\n"), None);
    let long = "word ".repeat(200);
    let cut = first_paragraph(&long).unwrap();
    assert!(cut.ends_with('…') && cut.chars().count() <= 401);
}

#[test]
fn notes_are_kept_by_project_and_ticket_empty_ones_dropped() {
    let mut state = State::default();
    state
        .notes
        .insert(("p".into(), "#1".into()), "Show the export".into());
    state.notes.insert(("p".into(), "#2".into()), "  ".into());
    let saved = state.saved();
    assert_eq!(saved.len(), 1);
    let mut back = State::default();
    back.load(&saved);
    assert_eq!(
        back.notes
            .get(&("p".into(), "#1".into()))
            .map(String::as_str),
        Some("Show the export")
    );
}

#[tokio::test]
async fn a_milestone_not_in_production_yet_is_presented_from_an_earlier_branch() {
    let app = demo().await;
    let ordered: Vec<String> = app
        .branch_flow()
        .in_order()
        .iter()
        .map(|b| b.name.clone())
        .collect();
    assert!(ordered.len() > 1, "the demo has a flow");
    // The presentation starts where a ticket of it is complete.
    for m in crate::gui::milestones::milestones(&app) {
        let branch = furthest(&app, &m.title, &ordered);
        let d = deck_to(&app, &m.title, &branch);
        let anywhere = ordered
            .iter()
            .any(|b| deck_to(&app, &m.title, b).tickets > 0);
        assert_eq!(d.tickets > 0, anywhere, "{}", m.title);
    }
    // An earlier branch counts at least what the last one does.
    let last = ordered.last().unwrap();
    let first = &ordered[0];
    for title in ["Security audit", "v2.4.0"] {
        let there = deck_to(&app, title, last).slides.len();
        let before = deck_to(&app, title, first).slides.len();
        assert!(before >= there, "{title}: {before} < {there}");
    }
    // A milestone with no MR merged starts from the last branch.
    assert_eq!(furthest(&app, "No such milestone", &ordered), *last);
}
