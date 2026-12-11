use super::*;

fn day(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

fn place(text: &str) -> Place {
    Place::parse(text).unwrap()
}

#[test]
fn a_place_reads_a_country_and_a_region_it_has() {
    assert_eq!(
        place("fr/FR-57"),
        Place {
            country: "fr".into(),
            region: Some("FR-57".into())
        }
    );
    // Any case, the region spelled as the rules do.
    assert_eq!(place(" CH / CH-GE ").key(), "ch/ch-ge");
    assert_eq!(place("FR").key(), "fr");
    // A region the country does not have is left out; an unknown country is none.
    assert_eq!(place("fr/ch-ge").key(), "fr");
    assert_eq!(Place::parse("xx"), None);
    assert_eq!(Place::parse(""), None);
}

#[test]
fn the_team_place_is_the_system_s_unless_set() {
    assert_eq!(TeamPlace::parse(""), TeamPlace::System);
    assert_eq!(TeamPlace::parse("none"), TeamPlace::Off);
    assert_eq!(TeamPlace::parse("NONE"), TeamPlace::Off);
    assert_eq!(
        TeamPlace::parse("de/DE-BY"),
        TeamPlace::Place(place("de/DE-BY"))
    );
    // An unknown country: the system's, never an error.
    assert_eq!(TeamPlace::parse("atlantis"), TeamPlace::System);
    assert_eq!(TeamPlace::Off.resolve(), None);
}

#[test]
fn the_system_s_region_names_a_country() {
    assert_eq!(place_of_locale("fr_FR.UTF-8"), Some(place("fr")));
    assert_eq!(place_of_locale("de-CH"), Some(place("ch")));
    assert_eq!(place_of_locale("de_AT.UTF-8@euro"), Some(place("at")));
    assert_eq!(place_of_locale("sr-Latn-RS"), Some(place("sr")));
    assert_eq!(place_of_locale("nl_SR"), None);
    assert_eq!(place_of_locale("en_GB"), Some(place("gb-eng")));
    // No country, or one without known holidays.
    assert_eq!(place_of_locale("C.UTF-8"), None);
    assert_eq!(place_of_locale("en"), None);
    assert_eq!(place_of_locale("zh-Hans-CN"), None);
}

#[test]
fn france_and_alsace_moselle_differ_on_the_26th() {
    let from = day("2026-12-01");
    let to = day("2027-01-05");
    let days = |p: &str| -> Vec<NaiveDate> {
        holidays_of(&place(p), from, to, "fr")
            .into_iter()
            .map(|h| h.day)
            .collect()
    };
    assert_eq!(days("fr"), vec![day("2026-12-25"), day("2027-01-01")]);
    assert_eq!(
        days("fr/FR-57"),
        vec![day("2026-12-25"), day("2026-12-26"), day("2027-01-01")]
    );
    let names = holidays_of(&place("fr"), from, to, "fr");
    assert_eq!(names[0].name, "Noël");
}

#[test]
fn swiss_cantons_have_their_own_days() {
    let from = day("2026-01-01");
    let to = day("2026-12-31");
    let has = |p: &str, d: &str| {
        holidays_of(&place(p), from, to, "en")
            .iter()
            .any(|h| h.day == day(d))
    };
    // Geneva's Restoration of the Republic, Zurich's Labour Day.
    assert!(has("ch/ch-ge", "2026-12-31"));
    assert!(!has("ch/ch-zh", "2026-12-31"));
    assert!(has("ch/ch-zh", "2026-05-01"));
    assert!(!has("ch/ch-ge", "2026-05-01"));
}

#[test]
fn every_country_and_region_listed_is_known_to_the_rules() {
    let from = day("2026-01-01");
    let to = day("2027-12-31");
    for (code, name) in COUNTRIES {
        let p = place(code);
        assert!(
            !holidays_of(&p, from, to, "en").is_empty(),
            "{name} has no public holiday"
        );
    }
    for (country, region, _) in REGIONS {
        let p = place(&format!("{country}/{region}"));
        assert_eq!(p.region.as_deref(), Some(*region));
        for year in [2026, 2027] {
            let calendar = spatie_holidays::Holidays::for_country(country, year)
                .and_then(|h| h.region(region))
                .and_then(|h| h.get());
            assert!(calendar.is_ok(), "{country}/{region} in {year}");
        }
    }
}

#[test]
fn a_year_out_of_the_regional_table_falls_back_to_the_national_days() {
    // Spain's regional tables stop before 2030: the national days remain.
    let found = holidays_of(
        &place("es/es-ct"),
        day("2030-01-01"),
        day("2030-12-31"),
        "es",
    );
    assert!(found.iter().any(|h| h.day == day("2030-12-25")));
}

#[test]
fn names_read_in_the_window_s_language() {
    assert_eq!(locale_for("pt-br"), "pt");
    assert_eq!(locale_for("zh-hans"), "zh");
    assert_eq!(locale_for("fr"), "fr");
    assert_eq!(place("fr/FR-57").name(), "France · Moselle");
    assert_eq!(
        place("ch/ch-fr-c").name(),
        "Switzerland · Fribourg · catholic communes"
    );
    assert_eq!(place("gb-sct").short(), "GB-SCT");
    let names = countries_by_name();
    assert_eq!(names.len(), COUNTRIES.len());
    // Sorted as read, accents and case aside ("Émirats" among the E's).
    let folder = bevel_i18n::Folder::new("en");
    assert!(names
        .windows(2)
        .all(|w| folder.key(&w[0].1) <= folder.key(&w[1].1)));
    // CLDR's names; Serbia is `sr` in the rules, RS in ISO 3166.
    assert_eq!(country_name("sr"), "Serbia");
    assert_eq!(country_name("ch"), "Switzerland");
    assert_eq!(country_name("gb-sct"), "Scotland");
}

#[test]
fn each_person_counts_the_holidays_of_where_they_work() {
    let people = HashMap::from([("amine".to_string(), place("ma"))]);
    let c = Calendars::new(
        Some(place("fr")),
        people,
        day("2026-12-01"),
        day("2027-01-31"),
        "en",
    );
    // Fri 25/12: off in France, worked in Morocco; Mon 11/1: the reverse
    // (Proclamation of Independence Day).
    assert!(!c.working(None, day("2026-12-25")));
    assert!(!c.working(Some("ann"), day("2026-12-25")));
    assert!(c.working(Some("amine"), day("2026-12-25")));
    assert!(!c.working(Some("amine"), day("2027-01-11")));
    assert!(c.working(Some("ann"), day("2027-01-11")));
    assert_eq!(c.holiday(Some("ann"), day("2026-12-25")), Some("Noël"));
    // Weekends are never working days.
    assert!(!c.working(Some("amine"), day("2026-12-26")));
    // Mon 21/12 → Mon 4/1: ten weekdays, two of them French holidays.
    assert_eq!(
        c.working_days(None, day("2026-12-21"), day("2027-01-04")),
        8
    );
    assert_eq!(
        c.working_days(Some("amine"), day("2026-12-21"), day("2027-01-04")),
        9
    );
    assert_eq!(c.elsewhere("amine"), Some(&place("ma")));
    assert_eq!(c.elsewhere("ann"), None);
    assert_eq!(c.place_of("ann"), Some(&place("fr")));
    // No team place: weekends only.
    let none = Calendars::new(
        None,
        HashMap::new(),
        day("2026-12-01"),
        day("2026-12-31"),
        "en",
    );
    assert!(none.working(None, day("2026-12-25")));
    assert_eq!(none.team(), None);
}
