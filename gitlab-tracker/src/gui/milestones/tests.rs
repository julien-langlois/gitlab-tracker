use super::*;

#[tokio::test]
async fn the_demo_milestones_have_their_mrs() {
    let app = crate::demo::demo_app(crate::config::AppConfig::default()).await;
    let list = milestones(&app);
    let v240 = list.iter().find(|m| m.title == "v2.4.0").expect("v2.4.0");
    assert!(!v240.items.is_empty());
    // The MR on every branch is delivered.
    let delivered: Vec<&str> = v240
        .items
        .iter()
        .filter(|i| i.stand == Stand::Delivered)
        .map(|i| i.id.as_str())
        .collect();
    let eta = crate::demo::iid("eta-timezone");
    assert!(delivered.contains(&eta.as_str()), "{delivered:?}");
    // The closed MR is left out.
    let closed = crate::demo::iid("juniper-prototype");
    assert!(list.iter().all(|m| m.items.iter().all(|i| i.id != closed)));
    // The security audit is past its date with an MR still open.
    let audit = list.iter().find(|m| m.title == "Security audit").unwrap();
    assert!(audit.items.iter().any(|i| i.stand != Stand::Delivered));
}

/// A pace with the whole team there, every week.
fn whole(weekly: &[u32]) -> Pace {
    Pace {
        weekly: weekly.to_vec(),
        strength: None,
    }
}

#[test]
fn projection_follows_the_pace() {
    let now = board::parse_time("2026-11-05T12:00:00Z").unwrap();
    let m = Milestone {
        title: "v1".into(),
        due: None,
        description: None,
        items: Vec::new(),
    };
    // Nothing left: done today.
    assert_eq!(
        projection(&m, &whole(&[0; WEEKS]), now),
        Some(now.date_naive())
    );
}

fn item(id: &str, stand: Stand) -> Item {
    Item {
        id: id.into(),
        title: String::new(),
        author: String::new(),
        stand,
        step: NextStep {
            off: 0.0,
            actor: Actor::Reviewers,
            people: Vec::new(),
            mine: false,
            todos: Vec::new(),
            since: None,
            then: Vec::new(),
            reached: None,
            closed: false,
        },
        created: None,
        delivered: None,
        branches: Vec::new(),
        ticket: None,
    }
}

#[test]
fn the_weeks_before_the_first_merge_are_left_out() {
    let now = board::parse_time("2026-11-05T12:00:00Z").unwrap();
    let mut app = crate::app::tests::test_app();
    let merged = |id: &str, days: i64| {
        let mut mr = TrackedMr::placeholder(id.into(), id.into(), None);
        mr.data.state = GitlabMrState::Merged;
        mr.data.merged_at = Some((now - Duration::days(days)).to_rfc3339());
        mr
    };
    // Tracked for three weeks: merges 2 and 16 days ago, none in between.
    app.mrs = vec![merged("1", 2), merged("2", 16), merged("3", 16)];
    // Three weeks, oldest first, the quiet week kept as a real zero.
    assert_eq!(weekly_merges(&app, None, now), vec![2, 0, 1]);
    // The project's merges, when read, win over the tracked MRs'.
    let overview = crate::gitlab_detail::ProjectOverview {
        merges: crate::gitlab_detail::MergeHistory {
            merged: [3, 10, 10, 40]
                .iter()
                .enumerate()
                .map(|(iid, d)| (iid as u64, (now - Duration::days(*d)).to_rfc3339()))
                .collect(),
            read_at: Some(now.to_rfc3339()),
        },
        ..Default::default()
    };
    assert_eq!(
        weekly_merges(&app, Some(&overview), now),
        vec![1, 0, 0, 0, 2, 1]
    );
    app.mrs.clear();
    assert!(weekly_merges(&app, None, now).is_empty());
}

#[test]
fn the_forecast_draws_from_the_recent_weeks() {
    let now = board::parse_time("2026-11-05T12:00:00Z").unwrap();
    let today = now.date_naive();
    let m = Milestone {
        title: "v1".into(),
        due: Some(today + Duration::days(14)),
        description: None,
        items: (0..6)
            .map(|i| item(&i.to_string(), Stand::InReview))
            .collect(),
    };
    // Three a week, every week: six left take two weeks, in every run.
    let f = forecast(&m, &whole(&[3; WEEKS]), now);
    assert_eq!(f.p50, Some(today + Duration::days(14)));
    assert_eq!(f.p85, f.p50);
    assert_eq!(f.chance, Some(1.0));
    // Nothing delivered lately: no forecast.
    assert_eq!(forecast(&m, &whole(&[0; WEEKS]), now), Forecast::default());
    // Uneven weeks: the 85 % date is no earlier than the median, the same
    // on every call (seeded).
    // Two weeks of history: too short to draw from.
    assert_eq!(forecast(&m, &whole(&[2, 4]), now), Forecast::default());
    let uneven = [0, 1, 4, 0, 2, 6, 1, 3];
    let f = forecast(&m, &whole(&uneven), now);
    assert!(f.p50.unwrap() <= f.p85.unwrap());
    assert!(f.chance.unwrap() < 1.0);
    assert_eq!(f, forecast(&m, &whole(&uneven), now));
}

#[test]
fn a_milestone_past_its_date_has_dates_but_no_chance() {
    let now = board::parse_time("2026-11-26T12:00:00Z").unwrap();
    let today = now.date_naive();
    let m = Milestone {
        title: "Security audit".into(),
        due: Some(today - Duration::days(7)),
        description: None,
        items: vec![item("203", Stand::ToMerge)],
    };
    let f = forecast(&m, &whole(&[3; WEEKS]), now);
    assert!(f.p85.is_some());
    assert_eq!(
        f.chance, None,
        "a 0 % chance of a date already past says nothing"
    );
}

#[test]
fn a_name_is_a_version_with_or_without_its_v() {
    assert_eq!(version_key("v2.4.0").as_deref(), Some("2.4.0"));
    assert_eq!(version_key("2.4.0").as_deref(), Some("2.4.0"));
    assert_eq!(version_key("Release 2.4.0").as_deref(), Some("2.4.0"));
    assert_eq!(version_key(" V3.0.0-rc.1 ").as_deref(), Some("3.0.0-rc.1"));
    assert_eq!(version_key("Security audit"), None);
    assert_eq!(version_key("v-next"), None);
    assert_eq!(version_key(""), None);
}

#[tokio::test]
async fn the_next_version_finds_its_milestone() {
    let app = crate::demo::demo_app(crate::config::AppConfig::default()).await;
    let found = super::super::releases::milestone_of(&app, "v2.4.0");
    let (title, delivered, all) = found.expect("the demo's v2.4.0 milestone");
    assert_eq!(title, "v2.4.0");
    assert!(delivered < all);
    assert_eq!(super::super::releases::milestone_of(&app, "v9.9.9"), None);
}

/// Two people, three MRs a week: one away moves the date, and a past week
/// half the team was away counts for the pace it shows.
#[test]
fn the_forecast_counts_the_days_the_team_is_there() {
    use crate::gui::availability::{Away, Places, Source, Strength};
    let now = board::parse_time("2026-11-05T12:00:00Z").unwrap();
    let today = now.date_naive();
    let m = Milestone {
        title: "v1".into(),
        due: Some(today + Duration::days(14)),
        description: None,
        items: (0..8)
            .map(|i| item(&i.to_string(), Stand::InReview))
            .collect(),
    };
    let people = ["ann", "bob"].map(|p| (p.to_string(), p.to_string()));
    let away = |first: i64, last: i64, source| Away {
        login: "ann".into(),
        first: today + Duration::days(first),
        last: today + Duration::days(last),
        source,
    };
    let pace = |weekly: &[u32], list: &[Away]| Pace {
        weekly: weekly.to_vec(),
        strength: Some(std::rc::Rc::new(Strength::new(
            list,
            &Places::default(),
            &people,
            today,
            WEEKS,
        ))),
    };
    let day = |n: i64| Some(today + Duration::days(n));
    // Nobody away: the same as without.
    let four = [4; WEEKS];
    assert_eq!(
        forecast(&m, &pace(&four, &[]), now),
        forecast(&m, &whole(&four), now)
    );
    assert_eq!(forecast(&m, &pace(&four, &[]), now).p85, day(14));
    // Ann away the next two weeks: two MRs a week, then four.
    let coming = pace(&four, &[away(0, 13, Source::Here)]);
    let f = forecast(&m, &coming, now);
    assert_eq!((f.p85, f.chance), (day(21), Some(0.0)));
    let off = coming
        .strength
        .as_ref()
        .unwrap()
        .off_until(today + Duration::days(14));
    assert!((off - 0.5).abs() < 1e-9);
    // Busy alone: at work.
    let busy = pace(&four, &[away(0, 13, Source::Busy)]);
    assert_eq!(forecast(&m, &busy, now).p85, day(14));
    // Ann away the last week, which saw half the merges: the same pace.
    let past = pace(&[4, 4, 4, 2], &[away(-7, -1, Source::Here)]);
    assert_eq!(forecast(&m, &past, now).p85, day(14));
    // A week with nobody there is no slow week: left out.
    let mut all = vec![away(-7, -1, Source::Here)];
    all.push(Away {
        login: "bob".into(),
        ..all[0].clone()
    });
    assert_eq!(forecast(&m, &pace(&[4, 4, 4, 0], &all), now).p85, day(14));
}

/// The card under the forecast: the weeks until the later of the 85 % date and
/// the due date, each with who is away and the public holidays, once each.
#[test]
fn the_weeks_say_who_is_away_until_the_milestone_is_done() {
    use crate::gui::availability::{Away, Places, Source, Strength};
    let day = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
    // A Wednesday.
    let now = board::parse_time("2026-12-16T12:00:00Z").unwrap();
    let away = |login: &str, first: &str, last: &str, source| Away {
        login: login.into(),
        first: day(first),
        last: day(last),
        source,
    };
    let people = [("ann", "Ann Lee"), ("bob", "Bob Ray")]
        .map(|(login, name)| (login.to_string(), name.to_string()));
    let all = [
        away("ann", "2026-12-21", "2026-12-27", Source::Here),
        away("bob", "2026-12-15", "2026-12-15", Source::Calendar),
        away("bob", "2026-12-28", "2026-12-28", Source::Busy),
    ];
    let places = Places {
        team: crate::holidays::Place::parse("fr"),
        // New Year's Day too, under another name: still one holiday.
        people: vec![("bob".into(), crate::holidays::Place::parse("be").unwrap())],
        ..Places::default()
    };
    let strength = Strength::new(&all, &places, &people, now.date_naive(), WEEKS);
    let week = &strength.weeks[0];
    assert_eq!(
        (week.first, week.last),
        (day("2026-12-14"), day("2026-12-18"))
    );
    assert_eq!((week.there, week.total), (9, 10));
    assert_eq!(week.away, [("Bob Ray".to_string(), 1)]);
    // Christmas is a holiday for both, not a fifth day away for Ann.
    let week = &strength.weeks[1];
    assert_eq!(week.there, 4);
    assert_eq!(week.away, [("Ann Lee".to_string(), 4)]);
    assert_eq!(week.holidays.iter().map(|h| h.1).collect::<Vec<_>>(), [2]);
    // Busy alone: at work; New Year's Day.
    assert_eq!(strength.weeks[2].there, 8);
    assert!(strength.weeks[2].away.is_empty());
    assert_eq!(strength.weeks[2].holidays.len(), 1);
    assert_eq!(strength.weeks[2].holidays[0].1, 2);

    let mut m = Milestone {
        title: "v1".into(),
        due: Some(day("2026-12-31")),
        description: None,
        items: vec![item("1", Stand::InReview)],
    };
    let pace = Pace {
        weekly: vec![4; WEEKS],
        strength: Some(std::rc::Rc::new(strength.clone())),
    };
    let shown = |m: &Milestone, pace: &Pace| team_weeks::until(&strength.weeks, m, pace, now).len();
    assert_eq!(shown(&m, &pace), 3, "up to the due date");
    m.due = None;
    assert_eq!(shown(&m, &pace), 1, "up to the 85 % date");
    let unknown = Pace {
        weekly: vec![0; WEEKS],
        ..pace
    };
    assert_eq!(shown(&m, &unknown), 0, "no date to go to");
}
