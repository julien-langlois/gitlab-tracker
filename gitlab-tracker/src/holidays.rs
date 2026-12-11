//! Public holidays, by country and region: the Availability page leaves them
//! out of the working days, like the weekends. A team has one place (the
//! project's `public_holidays`, else the system's region), and a person working
//! from elsewhere (offshore, nearshore) has their own. Computed from rules on
//! this machine (`spatie-holidays`): no network call.

use std::collections::{BTreeMap, HashMap};

use chrono::{Datelike, NaiveDate};

use crate::i18n::{tc, tl};

mod names;

pub use names::{COUNTRIES, REGIONS};

/// Where public holidays are read from: a country (`fr`, `ch`, `gb-sct`) and,
/// where it has regional holidays, a region (`FR-57`, `ch-ge`, `DE-BY`), in
/// the codes of `spatie-holidays`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Place {
    pub country: String,
    pub region: Option<String>,
}

impl Place {
    /// `fr`, or `fr/FR-57`: a known country, and a region it has (an unknown
    /// region is left out). `None` for an unknown country.
    pub fn parse(text: &str) -> Option<Place> {
        let text = text.trim();
        let (country, region) = match text.split_once('/') {
            Some((c, r)) => (c.trim().to_ascii_lowercase(), Some(r.trim())),
            None => (text.to_ascii_lowercase(), None),
        };
        if !COUNTRIES.iter().any(|(code, _)| *code == country) {
            return None;
        }
        let region = region
            .and_then(|r| regions(&country).find(|(code, _)| code.eq_ignore_ascii_case(r)))
            .map(|(code, _)| code.to_string());
        Some(Place { country, region })
    }

    /// The text [`Place::parse`] reads back: `fr`, `fr/FR-57`.
    pub fn key(&self) -> String {
        match &self.region {
            Some(region) => format!("{}/{region}", self.country),
            None => self.country.clone(),
        }
    }

    /// "France", "Switzerland · Genève", in the window's language.
    pub fn name(&self) -> String {
        let country = country_name(&self.country);
        match self
            .region
            .as_deref()
            .and_then(|r| region_name(&self.country, r))
        {
            Some(region) => format!("{country} · {region}"),
            None => country,
        }
    }

    /// The country's code as people write it: `FR`, `CH`, `GB-SCT`.
    pub fn short(&self) -> String {
        self.country.to_ascii_uppercase()
    }
}

/// The team's place, as `public_holidays` in `projects.toml` says: absent,
/// the system's region; `none`, no public holiday (weekends only).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub enum TeamPlace {
    #[default]
    System,
    Off,
    Place(Place),
}

impl TeamPlace {
    /// The setting's text: empty (absent), `none`, or a place.
    pub fn parse(text: &str) -> TeamPlace {
        let text = text.trim();
        if text.is_empty() {
            TeamPlace::System
        } else if text.eq_ignore_ascii_case("none") {
            TeamPlace::Off
        } else {
            match Place::parse(text) {
                Some(place) => TeamPlace::Place(place),
                None => {
                    tracing::warn!(
                        setting = text,
                        "public_holidays: unknown country, the system's region is used"
                    );
                    TeamPlace::System
                }
            }
        }
    }

    /// The place it stands for: the system's region read now for `System`.
    pub fn resolve(&self) -> Option<Place> {
        match self {
            TeamPlace::System => system_place(),
            TeamPlace::Off => None,
            TeamPlace::Place(place) => Some(place.clone()),
        }
    }
}

/// The country of the system's region (`fr-FR`, `de_CH.UTF-8` → its
/// country), when it is one with public holidays known; never a region.
pub fn system_place() -> Option<Place> {
    bevel_i18n::Region::system_territory().and_then(place_of_territory)
}

/// The country a locale tag names (`fr-FR`, `de_CH.UTF-8@euro`,
/// `zh-Hans-CN`); `None` without one (`C`, `en`) or for a country without
/// known holidays.
#[cfg(test)]
pub fn place_of_locale(tag: &str) -> Option<Place> {
    place_of_territory(&bevel_i18n::Region::territory_of(tag)?)
}

/// The place of a country's ISO 3166 code (`FR`, `GB`); `None` for a country
/// without known holidays.
fn place_of_territory(territory: &str) -> Option<Place> {
    let country = match territory.to_ascii_lowercase().as_str() {
        // The United Kingdom's holidays are its nations'.
        "gb" | "uk" => "gb-eng".to_string(),
        // Serbia is `sr` in the rules; `sr` (Suriname) has none.
        "rs" => "sr".to_string(),
        "sr" => return None,
        other => other.to_string(),
    };
    Place::parse(&country)
}

/// A country's name in the window's language; its code when unknown.
pub fn country_name(code: &str) -> String {
    let Some((_, english)) = COUNTRIES.iter().find(|(c, _)| *c == code) else {
        return code.to_ascii_uppercase();
    };
    // The United Kingdom's nations have no ISO 3166-1 code: translated in the
    // catalogs. Serbia is `sr` in the rules.
    if code.starts_with("gb-") {
        return tc("country", english).to_string();
    }
    let iso = if code == "sr" { "rs" } else { code };
    bevel_i18n::territory_name(crate::gui::i18n::current_code(), iso)
        .unwrap_or(english)
        .to_string()
}

/// The regions with their own holidays of a country: (code, name).
pub fn regions(country: &str) -> impl Iterator<Item = (&'static str, &'static str)> + '_ {
    REGIONS
        .iter()
        .filter(move |(c, _, _)| *c == country)
        .map(|(_, code, name)| (*code, *name))
}

/// A region's name: a place's own name, the same in every language.
pub fn region_name(country: &str, region: &str) -> Option<String> {
    regions(country)
        .find(|(code, _)| *code == region)
        .map(|(_, name)| match name {
            // The two calendars of Fribourg's communes.
            "Fribourg (catholic)" => format!("Fribourg · {}", tl("catholic communes")),
            "Fribourg (reformed)" => format!("Fribourg · {}", tl("reformed communes")),
            _ => name.to_string(),
        })
}

/// The countries, sorted by their name in the window's language: (code, name).
pub fn countries_by_name() -> Vec<(&'static str, String)> {
    let mut list: Vec<(&'static str, String)> = COUNTRIES
        .iter()
        .map(|(code, _)| (*code, country_name(code)))
        .collect();
    let folder = bevel_i18n::Folder::new(crate::gui::i18n::current_code());
    list.sort_by_cached_key(|(_, name)| folder.key(name));
    list
}

/// A public holiday.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Holiday {
    pub day: NaiveDate,
    pub name: String,
}

/// The public holidays of `place` from `from` to `to` (both included), their
/// names in `locale` where translated (else the country's own). A year the
/// rules do not cover falls back to the country's national holidays, then to
/// none, with a warning: never an error.
pub fn holidays_of(place: &Place, from: NaiveDate, to: NaiveDate, locale: &str) -> Vec<Holiday> {
    let mut found = Vec::new();
    for year in from.year()..=to.year() {
        for holiday in year_of(place, year, locale) {
            if holiday.day >= from && holiday.day <= to {
                found.push(holiday);
            }
        }
    }
    found.sort_by_key(|h| h.day);
    found.dedup_by_key(|h| h.day);
    found
}

fn year_of(place: &Place, year: i32, locale: &str) -> Vec<Holiday> {
    let read = |region: Option<&str>| {
        let mut calendar = spatie_holidays::Holidays::for_country(&place.country, year)?;
        if let Some(region) = region {
            calendar = calendar.region(region)?;
        }
        calendar.locale(locale).get()
    };
    let list = match read(place.region.as_deref()) {
        Ok(list) => list,
        Err(e) if place.region.is_some() => {
            tracing::warn!(place = %place.key(), year, error = %e, "regional holidays not known: the national ones are used");
            read(None).unwrap_or_else(|e| {
                tracing::warn!(place = %place.key(), year, error = %e, "public holidays not known");
                Vec::new()
            })
        }
        Err(e) => {
            tracing::warn!(place = %place.key(), year, error = %e, "public holidays not known");
            Vec::new()
        }
    };
    list.into_iter()
        .map(|h| Holiday {
            day: h.date,
            name: h.name,
        })
        .collect()
}

/// The language `spatie-holidays` translates holiday names into, for the
/// window's (`pt-br` → `pt`).
pub fn locale_for(window: &str) -> &str {
    window.split('-').next().unwrap_or("en")
}

/// The public holidays of a team and of the people working from elsewhere,
/// over a stretch of days.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Calendars {
    team: Option<Place>,
    people: HashMap<String, Place>,
    days: HashMap<Place, BTreeMap<NaiveDate, String>>,
}

impl Calendars {
    /// The holidays of `team` and of each of `people` (login → place), from
    /// `from` to `to`.
    pub fn new(
        team: Option<Place>,
        people: HashMap<String, Place>,
        from: NaiveDate,
        to: NaiveDate,
        locale: &str,
    ) -> Calendars {
        let mut days = HashMap::new();
        for place in team.iter().chain(people.values()) {
            if !days.contains_key(place) {
                let list = holidays_of(place, from, to, locale)
                    .into_iter()
                    .map(|h| (h.day, h.name))
                    .collect();
                days.insert(place.clone(), list);
            }
        }
        Calendars { team, people, days }
    }

    /// The team's place.
    pub fn team(&self) -> Option<&Place> {
        self.team.as_ref()
    }

    /// Where `login` works from: their own place, else the team's.
    pub fn place_of(&self, login: &str) -> Option<&Place> {
        self.people.get(login).or(self.team.as_ref())
    }

    /// Whether `login` works from elsewhere than the team.
    pub fn elsewhere(&self, login: &str) -> Option<&Place> {
        self.people
            .get(login)
            .filter(|p| Some(*p) != self.team.as_ref())
    }

    /// The public holiday `login` has on `day` (`None`: the team's).
    pub fn holiday(&self, login: Option<&str>, day: NaiveDate) -> Option<&str> {
        let place = match login {
            Some(login) => self.place_of(login),
            None => self.team.as_ref(),
        }?;
        self.days.get(place)?.get(&day).map(String::as_str)
    }

    /// Whether `day` is a working day for `login` (`None`: the team): Monday
    /// to Friday, not a public holiday.
    pub fn working(&self, login: Option<&str>, day: NaiveDate) -> bool {
        day.weekday().number_from_monday() <= 5 && self.holiday(login, day).is_none()
    }

    /// The working days of `login` in `from..to` (`to` excluded).
    pub fn working_days(&self, login: Option<&str>, from: NaiveDate, to: NaiveDate) -> i64 {
        from.iter_days()
            .take_while(|d| *d < to)
            .filter(|d| self.working(login, *d))
            .count() as i64
    }
}

#[cfg(test)]
mod tests;
