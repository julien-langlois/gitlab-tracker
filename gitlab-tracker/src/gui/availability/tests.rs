use super::*;

fn day(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

fn away(login: &str, first: &str, last: &str) -> Away {
    Away {
        login: login.into(),
        first: day(first),
        last: day(last),
        source: Source::Here,
    }
}

#[test]
fn an_absence_meets_the_days_it_overlaps_and_reads_back_as_stored() {
    let a = away("ann", "2026-12-14", "2026-12-18");
    assert!(a.meets(day("2026-12-10"), day("2026-12-14")));
    assert!(a.meets(day("2026-12-18"), day("2026-12-30")));
    assert!(!a.meets(day("2026-12-19"), day("2026-12-30")));
    assert_eq!(Away::from_stored(&a.to_stored()), Some(a));
    let broken = crate::state_db::Absence {
        login: "x".into(),
        first_day: "someday".into(),
        last_day: "2026-12-18".into(),
    };
    assert_eq!(Away::from_stored(&broken), None);
}

#[test]
fn working_days_leave_the_weekends_out() {
    // Thu 10/12/2026 → Mon 21/12/2026 (excluded): Thu, Fri, then Mon–Fri.
    assert_eq!(working_days(day("2026-12-10"), day("2026-12-21")), 7);
    assert!(!working(day("2026-12-12")));
    assert!(working(day("2026-12-14")));
}

/// The demo's project, with its absences around today: the calendar lists
/// its people, the reviews asked of someone away come up, and the dates count
/// the days left with the absences taken out.
#[tokio::test(flavor = "multi_thread")]
async fn the_demo_shows_who_is_away_and_what_waits_on_them() {
    let app = crate::demo::demo_app(crate::config::AppConfig::default()).await;
    let mut state = State::default();
    seed_demo(&mut state, &app);
    let absences = match state.absences.values().next() {
        Some(Fetch::Ready(list)) => list.clone(),
        _ => panic!("the demo's absences are ready"),
    };
    assert!(absences.len() >= 4);
    let now = Utc::now();
    let people = crate::gui::team::analyze(&app, now, 90, false).people;
    let overview = crate::demo::demo_project_overview(&app);
    let freezes = crate::gui::freeze::of(&app, Some(&overview));
    let model = model::model(&Input {
        app: &app,
        people: &people,
        knowledge: None,
        freezes: &freezes,
        absences: &absences,
        period: Period::FourWeeks,
        now,
    });
    assert_eq!(model.days.len(), 28);
    assert!(model
        .lines
        .iter()
        .all(|l| !gitlab_tracker_gitlab::is_bot(&l.login)));
    assert!(model.away_count >= 4, "{}", model.away_count);
    assert!(
        !model.reviews.is_empty(),
        "someone away has reviews waiting"
    );
    assert!(
        model.reviews.iter().all(|r| r.others.is_none()),
        "Code knowledge not read"
    );
    for d in &model.dues {
        assert!(d.away_days <= d.person_days);
        assert!(d.waiting <= d.open);
    }
    // Two weeks: half the days, the same people.
    let short = model::model(&Input {
        period: Period::TwoWeeks,
        app: &app,
        people: &people,
        knowledge: None,
        freezes: &freezes,
        absences: &absences,
        now,
    });
    assert_eq!(short.days.len(), 14);
    assert_eq!(short.lines.len(), model.lines.len());
}

#[tokio::test(flavor = "multi_thread")]
async fn someone_with_an_absence_but_no_mr_still_gets_a_line() {
    let mut app = crate::demo::demo_app(crate::config::AppConfig::default()).await;
    app.mrs.clear();
    let freezes = crate::gui::freeze::of(&app, None);
    let today = chrono::Local::now().date_naive();
    let absences = vec![Away {
        login: "newcomer".into(),
        first: today,
        last: today + Duration::days(2),
        source: Source::Here,
    }];
    let model = model::model(&Input {
        app: &app,
        people: &[],
        knowledge: None,
        freezes: &freezes,
        absences: &absences,
        period: Period::TwoWeeks,
        now: Utc::now(),
    });
    assert_eq!(model.lines.len(), 1);
    assert_eq!(model.lines[0].away.len(), 1);
    assert!(model.reviews.is_empty() && model.lonely.is_empty() && model.dues.is_empty());
}
