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
fn weekdays_are_monday_to_friday() {
    assert!(!weekday(day("2026-12-12")));
    assert!(!weekday(day("2026-12-13")));
    assert!(weekday(day("2026-12-14")));
    assert!(weekday(day("2026-12-18")));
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
        places: &Places::default(),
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
        places: &Places::default(),
        now,
    });
    assert_eq!(short.days.len(), 14);
    assert_eq!(short.lines.len(), model.lines.len());

    // With the team in France and one of them in Morocco: each counts the
    // days they work, and a date's card names the team's holidays it skips.
    let ma = crate::holidays::Place::parse("ma").unwrap();
    let nearshore = model.lines[0].login.clone();
    let places = Places {
        team: crate::holidays::Place::parse("fr"),
        people: vec![(nearshore.clone(), ma.clone())],
        locale: "en".into(),
    };
    let with = model::model(&Input {
        period: Period::FourWeeks,
        app: &app,
        people: &people,
        knowledge: None,
        freezes: &freezes,
        absences: &absences,
        places: &places,
        now,
    });
    assert_eq!(with.lines[0].elsewhere, Some(ma));
    assert!(with.lines[1..].iter().all(|l| l.elsewhere.is_none()));
    for (d, plain) in with.dues.iter().zip(&model.dues) {
        let today = now.with_timezone(&chrono::Local).date_naive();
        let expected: i64 = with
            .lines
            .iter()
            .map(|l| with.calendars.working_days(Some(&l.login), today, d.day))
            .sum();
        assert_eq!(d.person_days, expected);
        assert!(d.person_days <= plain.person_days);
        assert_eq!(d.working_days + d.holidays.len() as i64, plain.working_days);
        assert!(d
            .holidays
            .iter()
            .all(|(day, _)| weekday(*day) && with.calendars.holiday(None, *day).is_some()));
    }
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
        places: &Places::default(),
        now: Utc::now(),
    });
    assert_eq!(model.lines.len(), 1);
    assert_eq!(model.lines[0].away.len(), 1);
    assert!(model.reviews.is_empty() && model.lonely.is_empty() && model.dues.is_empty());
}

#[test]
fn a_status_says_away_when_busy_on_holiday_or_in_words_and_only_until_it_clears() {
    use gitlab_tracker_gitlab::gitlab::UserStatus;
    let today = day("2026-12-10");
    let words = crate::config::DEFAULT_AWAY_WORDS;
    let status = |emoji: Option<&str>,
                  availability: Option<&str>,
                  message: Option<&str>,
                  clears: Option<&str>| UserStatus {
        emoji: emoji.map(String::from),
        availability: availability.map(String::from),
        message: message.map(String::from),
        clear_status_at: clears.map(String::from),
    };
    // Nothing set, or a mood: not away.
    assert_eq!(
        away_of_status("a", &UserStatus::default(), words, today),
        None
    );
    assert_eq!(
        away_of_status(
            "a",
            &status(
                Some("coffee"),
                Some("not_set"),
                Some("Deep in invoices"),
                None
            ),
            words,
            today
        ),
        None
    );
    // Busy, a palm tree, or "OOO" in the message (any case): away, today only
    // without a clear date.
    // "Busy" alone is kept apart: the other pages leave it out.
    for (s, source) in [
        (status(None, Some("busy"), None, None), Source::Busy),
        (
            status(Some("palm_tree"), Some("busy"), None, None),
            Source::Gitlab,
        ),
        (
            status(None, None, Some("ooo until Monday"), None),
            Source::Gitlab,
        ),
    ] {
        let away = away_of_status("a", &s, words, today).expect("away");
        assert_eq!((away.first, away.last, away.source), (today, today, source));
    }
    // Words of the project's own.
    assert!(away_of_status("a", &status(None, None, Some("En RTT"), None), "rtt", today).is_some());
    // Until the day before it clears at midnight; a past date is today.
    let midnight = (day("2026-12-14").and_hms_opt(0, 0, 0).unwrap())
        .and_local_timezone(chrono::Local)
        .unwrap()
        .to_rfc3339();
    let away = away_of_status(
        "a",
        &status(None, Some("busy"), None, Some(&midnight)),
        words,
        today,
    )
    .unwrap();
    assert_eq!(away.last, day("2026-12-13"));
    let away = away_of_status(
        "a",
        &status(None, Some("busy"), None, Some("2026-01-01T10:00:00Z")),
        words,
        today,
    )
    .unwrap();
    assert_eq!(away.last, today);
}

#[test]
fn a_holiday_name_in_a_script_the_fonts_lack_is_shortened_or_named_plainly() {
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        let ctx = ui.ctx();
        assert_eq!(drawable_name(ctx, "Christmas Day"), "Christmas Day");
        assert_eq!(
            drawable_name(ctx, "Amazigh New Year (ⵉⴹ ⵏ ⵢⵉⵏⵏⴰⵢⵔ)"),
            "Amazigh New Year"
        );
        assert_eq!(drawable_name(ctx, "ⵉⴹ ⵏ ⵢⵉⵏⵏⴰⵢⵔ"), "Public holiday");
    });
    output.textures_delta.clear();
}

#[test]
fn hidden_weekends_leave_the_columns_but_never_take_a_date_with_them() {
    // Monday 14 to Sunday 27 December 2026.
    let days: Vec<NaiveDate> = day("2026-12-14").iter_days().take(14).collect();
    let all = timeline::Columns::new(&days, false, 700.0);
    assert_eq!(all.days, days);
    assert_eq!(all.span(day("2026-12-19"), day("2026-12-20")), Some((5, 7)));

    let week = timeline::Columns::new(&days, true, 700.0);
    assert_eq!(week.days.len(), 10);
    assert!(week.days.iter().all(|d| weekday(*d)));
    // Friday to Monday: two columns side by side.
    assert_eq!(
        week.span(day("2026-12-18"), day("2026-12-21")),
        Some((4, 6))
    );
    // From before the period to after it: the whole of it.
    assert_eq!(
        week.span(day("2026-12-01"), day("2027-01-31")),
        Some((0, 10))
    );
    // An absence on the weekend only goes; a milestone due then shows on
    // the Friday before.
    let (sat, sun) = (day("2026-12-19"), day("2026-12-20"));
    assert_eq!(week.span(sat, sun), None);
    assert_eq!(week.span_or_before(sun, sun), (4, 5));

    // A period that starts on a Saturday: its date on the first column.
    let days: Vec<NaiveDate> = sat.iter_days().take(14).collect();
    let week = timeline::Columns::new(&days, true, 700.0);
    assert_eq!(week.span_or_before(sun, sun), (0, 1));
    // Weekend days only: they stay.
    assert_eq!(
        timeline::Columns::new(&[sat, sun], true, 700.0).days,
        [sat, sun]
    );
}

/// The page's button hides the weekends, then offers them back.
#[tokio::test(flavor = "multi_thread")]
async fn the_button_hides_the_weekends_and_shows_them_again() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::{by, Queryable as _};
    let launch = crate::gui::render_tests::demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = crate::gui::render_tests::harness(launch);
        harness.run_steps(10);
        harness
            .state_mut()
            .open_page(crate::gui::Page::Availability);
        harness.run_steps(6);
        assert!(!harness.state().availability.hide_weekends);
        for (label, hidden) in [(tl("Hide weekends"), true), (tl("Show weekends"), false)] {
            harness.get(by().role(Role::Button).label(label)).click();
            harness.run_steps(4);
            assert_eq!(harness.state().availability.hide_weekends, hidden);
        }
    });
}

mod elsewhere {
    use super::*;
    use crate::next_step::{Actor, NextStep};

    /// Nobody has a public holiday: only the weekends and the absences count.
    fn absences(list: &[Away], today: &str) -> Absences {
        Absences::new(list, &Places::default(), day(today))
    }

    fn step(actor: Actor, people: &[&str], mine: bool) -> NextStep {
        NextStep {
            off: 0.0,
            actor,
            people: people.iter().map(|p| p.to_string()).collect(),
            mine,
            todos: Vec::new(),
            since: None,
            then: Vec::new(),
            reached: None,
            closed: false,
        }
    }

    const ANN: &str = "Ann Lee (@ann)";
    const BOB: &str = "Bob Ray (@bob)";

    #[test]
    fn an_absence_is_warned_about_five_working_days_ahead() {
        // Monday the 14th to the next Monday: five working days.
        let list = [away("ann", "2026-12-21", "2026-12-25")];
        let reviewer = step(Actor::Reviewers, &[ANN], false);
        let on = |today: &str| absences(&list, today).notice(&reviewer, None);
        let notice = on("2026-12-14").expect("five working days left");
        assert!(notice.others);
        assert_eq!(notice.lines.len(), 1);
        assert!(notice.detail.is_some());
        // The Friday before: six days, nothing yet, but shown by the name.
        assert_eq!(on("2026-12-11"), None);
        assert!(absences(&list, "2026-12-11").near(ANN).is_some());
        // Over: nothing.
        assert_eq!(on("2026-12-26"), None);
    }

    #[test]
    fn absences_around_a_weekend_are_one_and_the_return_skips_it() {
        let list = [
            away("ann", "2026-12-16", "2026-12-18"),
            away("ann", "2026-12-21", "2026-12-22"),
        ];
        let next = absences(&list, "2026-12-14").near("ann").unwrap();
        assert_eq!(
            (next.first, next.last, next.back),
            (day("2026-12-16"), day("2026-12-22"), day("2026-12-23"))
        );
        assert_eq!((next.left, next.now), (2, false));
        // Away on a Friday: back on the Monday.
        let next = absences(&list[..1], "2026-12-17").near("ann").unwrap();
        assert!(next.now && next.too_late());
        assert_eq!(next.back, day("2026-12-21"));
        // A weekend alone is no absence.
        let weekend = [away("ann", "2026-12-19", "2026-12-20")];
        assert_eq!(absences(&weekend, "2026-12-14").near("ann"), None);
    }

    #[test]
    fn busy_alone_warns_of_nothing() {
        let mut busy = away("ann", "2026-12-14", "2026-12-16");
        busy.source = Source::Busy;
        let absences = absences(&[busy], "2026-12-14");
        assert_eq!(absences.near(ANN), None);
        assert_eq!(
            absences.notice(&step(Actor::Reviewers, &[ANN], false), None),
            None
        );
    }

    #[test]
    fn the_notice_is_about_who_the_mr_waits_on() {
        let list = [away("ann", "2026-12-14", "2026-12-15")];
        let absences = absences(&list, "2026-12-14");
        let of = |actor, people: &[&str], mine, me| absences.notice(&step(actor, people, mine), me);
        // The author away: nobody else to offer.
        let author = of(Actor::Author, &[ANN], false, None).unwrap();
        assert!(!author.others && author.detail.is_some());
        // Another reviewer is there: the MR can move.
        let both = of(Actor::Reviewers, &[ANN, BOB], false, None).unwrap();
        assert_eq!((both.lines.len(), both.detail), (1, None));
        // On me, only my own absence counts.
        assert_eq!(of(Actor::Reviewers, &[ANN, BOB], true, Some("bob")), None);
        assert!(of(Actor::Reviewers, &[ANN, BOB], true, Some("ann")).is_some());
        // It waits on nobody's work.
        assert_eq!(of(Actor::Deploy, &[ANN], false, None), None);
    }

    #[test]
    fn the_days_until_a_due_date_take_the_absence_out() {
        let list = [away("ann", "2026-12-16", "2026-12-18")];
        let absences = absences(&list, "2026-12-14");
        assert_eq!(absences.team_days_until(day("2026-12-23")), Some(7));
        assert_eq!(absences.days_until(ANN, day("2026-12-23")), Some(4));
        // The date is here: nothing left to count.
        assert_eq!(absences.team_days_until(day("2026-12-14")), None);
        // Away after the date, or never: nothing to say.
        assert_eq!(absences.days_until(ANN, day("2026-12-16")), None);
        assert_eq!(absences.days_until(BOB, day("2026-12-23")), None);
    }

    /// The whole page with the setting on, then off: the way to the other
    /// reviewers comes with an absence, and goes with the setting.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_mr_page_warns_only_with_the_setting_on() {
        use egui_kittest::kittest::Queryable;
        let launch = crate::gui::render_tests::demo_launch().await;
        tokio::task::block_in_place(|| {
            let mut harness = crate::gui::render_tests::harness(launch);
            harness.run_steps(10);
            // Reads the project's absences: there to add to.
            harness
                .state_mut()
                .open_page(crate::gui::Page::Availability);
            harness.run_steps(6);
            let today = chrono::Local::now().date_naive();
            let (id, people) = {
                let app = &harness.state().app;
                let me = app.config.gitlab_username.as_deref();
                app.mrs
                    .iter()
                    .filter(|mr| mr.state == gitlab_tracker_core::GitlabMrState::Opened)
                    .map(|mr| (mr.id.clone(), crate::next_step::of(app, mr, me)))
                    .find(|(_, s)| s.actor == Actor::Reviewers && !s.mine)
                    .map(|(id, s)| (id, s.people))
                    .expect("a demo MR waits on a reviewer")
            };
            // Every reviewer away for two weeks, whatever the day of the test.
            for p in &people {
                let login = crate::gui::widgets::split_person(p).1.unwrap().to_string();
                add(
                    harness.state_mut(),
                    Away {
                        login,
                        first: today,
                        last: today + Duration::days(14),
                        source: Source::Here,
                    },
                );
            }
            harness.state_mut().open_mr(&id);
            harness.run_steps(4);
            harness.state_mut().open_page(crate::gui::Page::Mr);
            harness.run_steps(10);
            let button = crate::i18n::tl("See who could review");
            assert!(harness.query_by_label(button).is_some());
            harness.state_mut().app.config.use_absences = false;
            harness.run_steps(3);
            assert!(harness.query_by_label(button).is_none());
        });
    }
}

mod days_off {
    use super::*;

    fn midnight(text: &str) -> DateTime<Utc> {
        day(text)
            .and_time(chrono::NaiveTime::MIN)
            .and_local_timezone(chrono::Local)
            .earliest()
            .unwrap()
            .with_timezone(&Utc)
    }

    #[test]
    fn the_waits_leave_out_absences_and_public_holidays() {
        let busy = Away {
            source: Source::Busy,
            ..away("bob", "2026-12-21", "2026-12-24")
        };
        let all = [away("ann", "2026-12-19", "2026-12-22"), busy];
        let places = Places {
            team: Place::parse("fr"),
            ..Places::default()
        };
        let people = ["ann".to_string(), "bob".to_string()];
        let off = waits::days_off(&all, &places, &people, day("2026-12-28"));
        let (from, to) = (midnight("2026-12-18"), midnight("2026-12-28"));
        // Ann's four days, weekend included, and Christmas.
        assert_eq!(off.off(&["ann"], from, to), 5.0);
        // "Busy" alone is no absence: Christmas only.
        assert_eq!(off.off(&["bob"], from, to), 1.0);
        assert_eq!(off.away_until("ann"), None, "back since the 23rd");
    }

    #[test]
    fn away_until_the_last_working_day_of_absences_in_a_row() {
        let all = [
            away("ann", "2026-12-14", "2026-12-16"),
            away("ann", "2026-12-17", "2026-12-20"),
        ];
        let people = ["ann".to_string()];
        let off = waits::days_off(&all, &Places::default(), &people, day("2026-12-15"));
        assert_eq!(off.away_until("Ann Lee (@ann)"), Some(day("2026-12-18")));
    }

    /// The demo has a case on each page: an MR of mine waits on someone away
    /// in the other tab (Today), and merged MRs waited while none of their
    /// reviewers was there (Delivery, the Retro).
    #[tokio::test(flavor = "multi_thread")]
    async fn the_demo_takes_the_absences_out_of_the_waits() {
        use egui_kittest::kittest::Queryable as _;
        let launch = crate::gui::render_tests::demo_launch().await;
        tokio::task::block_in_place(|| {
            let mut harness = crate::gui::render_tests::harness(launch);
            harness.run_steps(10);
            let g = harness.state_mut();
            assert_ne!(*g.app.days_off, crate::days_off::DaysOff::default());
            let items = crate::gui::today::collect(g);
            let waiting = items.0.iter().find(|i| i.elsewhere && i.reminder.is_some());
            let waiting = waiting.expect("an MR of mine waits on someone away");
            assert!(waiting.away.is_some() && waiting.off > 0.0 && !waiting.late);
            let paths = g.app.mrs.iter().filter_map(|m| {
                let path = crate::gui::delivery::path_of(&g.app, m, "main")?;
                (path.merged.is_some() && m.milestone.as_deref() == Some("v2.3.0"))
                    .then_some(path.nobody)
            });
            assert!(paths.filter(|off| *off >= 0.5).count() >= 1);
            g.open_page(crate::gui::Page::Today);
            harness.run_steps(6);
            let button = crate::i18n::tl("See who could review");
            assert!(harness.query_by_label(button).is_some());
            // The setting off: every wait counts whole again.
            harness.state_mut().app.config.use_absences = false;
            std::thread::sleep(std::time::Duration::from_millis(2100));
            harness.run_steps(3);
            let app = &harness.state().app;
            assert_eq!(*app.days_off, crate::days_off::DaysOff::default());
        });
    }
}
