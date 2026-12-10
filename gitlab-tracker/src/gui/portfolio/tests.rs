use super::*;

/// The demo's project: its row reads the red staging, the late release, the
/// blocked MRs, and the first and last tracked branches.
#[tokio::test(flavor = "multi_thread")]
async fn a_row_reads_what_the_tab_holds() {
    let app = crate::demo::demo_app(crate::config::AppConfig::default()).await;
    let overview = crate::demo::demo_project_overview(&app);
    let now = Utc::now();
    let row = model::row(
        Input {
            tab: 0,
            app: &app,
            overview: Some(&overview),
            for_me: 3,
            delivered: None,
        },
        now,
    );
    assert_eq!(row.level, Level::Red, "{:?}", row.flags);
    assert!(row.flags.windows(2).all(|w| w[0].level <= w[1].level));
    assert!(
        row.flags.iter().any(|f| f.text.contains("staging")),
        "{:?}",
        row.flags
    );
    assert_eq!(row.for_me, 3);
    assert!(row.open > 0 && row.blocked > 0);
    assert_eq!(row.weekly.len(), WEEKS);
    let (first, _) = row.branch.clone().expect("a first tracked branch");
    let production = row.production.clone().expect("a production branch");
    assert_ne!(first, production.branch);
    assert!(row.events.windows(2).all(|w| w[0].start <= w[1].start));
    assert!(row
        .events
        .iter()
        .all(|e| e.start >= now.date_naive() && e.end >= e.start));
    // Without the overview yet: no pipeline, no deployment, still a row.
    let bare = model::row(
        Input {
            tab: 1,
            app: &app,
            overview: None,
            for_me: 0,
            delivered: None,
        },
        now,
    );
    assert_eq!(bare.branch.map(|b| b.1), Some(BranchState::Unknown));
    assert!(bare.production.is_some_and(|p| p.version.is_none()));
}

fn row(tab: usize, level: Level, flags: usize, for_me: usize, first: Option<i64>) -> Row {
    let today = Utc::now().date_naive();
    Row {
        tab,
        name: format!("p{tab}"),
        place: String::new(),
        flags: (0..flags)
            .map(|_| Flag {
                level,
                text: "x".into(),
            })
            .collect(),
        level,
        branch: None,
        open: 0,
        blocked: 0,
        for_me,
        release: None,
        production: None,
        delivered: None,
        weekly: vec![0; WEEKS],
        events: first
            .map(|d| {
                vec![Event {
                    start: today + Duration::days(d),
                    end: today + Duration::days(d),
                    kind: EventKind::Freeze,
                    text: String::new(),
                }]
            })
            .unwrap_or_default(),
    }
}

#[test]
fn the_projects_sort_worst_first_by_date_or_as_the_tabs() {
    let mut rows = vec![
        row(0, Level::Calm, 0, 5, None),
        row(1, Level::Amber, 1, 0, Some(9)),
        row(2, Level::Red, 1, 0, Some(3)),
        row(3, Level::Amber, 2, 0, None),
        row(4, Level::Quiet, 0, 0, Some(1)),
    ];
    sort(&mut rows, Order::Attention);
    let tabs: Vec<usize> = rows.iter().map(|r| r.tab).collect();
    assert_eq!(tabs, vec![2, 3, 1, 0, 4]);
    sort(&mut rows, Order::NextDate);
    let tabs: Vec<usize> = rows.iter().map(|r| r.tab).collect();
    assert_eq!(tabs, vec![4, 2, 1, 0, 3]);
    sort(&mut rows, Order::Tabs);
    let tabs: Vec<usize> = rows.iter().map(|r| r.tab).collect();
    assert_eq!(tabs, vec![0, 1, 2, 3, 4]);
}

#[test]
fn the_markdown_copy_has_a_line_per_project() {
    let rows = vec![
        row(0, Level::Calm, 0, 0, None),
        row(1, Level::Red, 1, 0, None),
    ];
    let text = markdown(&rows);
    assert_eq!(text.lines().count(), 4);
    assert!(text.contains("| p0 |") && text.contains("| p1 |"));
}

#[test]
fn the_portfolio_opens_only_with_two_projects() {
    use super::super::persona::for_tabs;
    assert_eq!(for_tabs("portfolio", 1), "cockpit");
    assert_eq!(for_tabs("portfolio", 2), "portfolio");
    assert_eq!(for_tabs("today", 0), "today");
}
