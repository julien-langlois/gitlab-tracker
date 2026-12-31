//! The window's translations, on `bevel-i18n`, behind [`crate::i18n`].
//!
//! The catalogs are `gitlab-tracker/i18n/<locale>.tsv`: one row per line,
//! `context \t English \t translation`, with `@plural` rows (`one|other` →
//! the language's forms) for counts. A string missing from a catalog shows in
//! English. The TUI and the core stay in English: their text goes through
//! [`crate::i18n`], which only translates once [`install`] ran.

use std::sync::{LazyLock, PoisonError, RwLock};

use bevel_i18n::{Embedded, I18n, Lang};

/// The embedded catalogs: (locale, shared catalog, the app's catalog).
static CATALOGS: &Embedded = &[
    ("de", "", include_str!("../../i18n/de.tsv")),
    ("es", "", include_str!("../../i18n/es.tsv")),
    ("fr", "", include_str!("../../i18n/fr.tsv")),
    ("pl", "", include_str!("../../i18n/pl.tsv")),
    ("pt-br", "", include_str!("../../i18n/pt-br.tsv")),
    ("uk", "", include_str!("../../i18n/uk.tsv")),
    ("zh-hans", "", include_str!("../../i18n/zh-hans.tsv")),
];

static I18N: LazyLock<I18n> = LazyLock::new(|| {
    let offered: Vec<&str> = CATALOGS.iter().map(|(code, _, _)| *code).collect();
    let (i18n, problems) = I18n::new(CATALOGS, &offered);
    for problem in problems {
        tracing::warn!("translation catalog: {problem}");
    }
    i18n
});

/// The language the window is drawn in. Global rather than per thread: the
/// notifications and messages are also written on the runtime's threads.
static CURRENT: RwLock<Lang> = RwLock::new(Lang::EN);

fn current() -> Lang {
    *CURRENT.read().unwrap_or_else(PoisonError::into_inner)
}

/// Routes [`crate::i18n`] through the catalogs.
pub fn install() {
    crate::i18n::install(crate::i18n::Translator {
        text: |source| I18N.t(current(), source),
        text_in: |context, source| I18N.tc(current(), context, source),
        count: |n, one, other| I18N.trn(current(), n, one, other),
    });
}

/// `source` in English, then in every catalog, with the language's code: for the
/// tests that check a text fits its place in all of them.
#[cfg(test)]
pub(in crate::gui) fn in_every_language(
    source: &'static str,
) -> impl Iterator<Item = (&'static str, &'static str)> {
    let translated = CATALOGS.iter().map(move |(code, _, _)| {
        let lang = I18N.from_code(code).expect("an embedded catalog");
        (*code, I18N.t(lang, source))
    });
    std::iter::once(("en", source)).chain(translated)
}

/// Draws the window in the language of the `language` setting: a code such as
/// `fr`, or `None` (or an unknown code) to follow the system.
pub fn set_language(language: Option<&str>) {
    let lang = language
        .and_then(|code| I18N.from_code(code))
        .unwrap_or_else(system_lang);
    *CURRENT.write().unwrap_or_else(PoisonError::into_inner) = lang;
}

/// The system's language; English under test, so that a test reads the same
/// on every machine (the language is global: a window built by one test would
/// translate the text another one checks).
fn system_lang() -> Lang {
    if cfg!(test) {
        Lang::EN
    } else {
        I18N.system_lang()
    }
}

/// The code of the language the window is drawn in (`en`, `fr`, `pt-br`).
pub fn current_code() -> &'static str {
    I18N.code(current())
}

/// The languages to choose from: (code, name in itself), English first.
pub fn languages() -> Vec<(&'static str, &'static str)> {
    I18N.languages()
        .into_iter()
        .map(|lang| (I18N.code(lang), I18N.name(lang)))
        .collect()
}

/// The name of the language the system asks for, as [`languages`] writes it.
pub fn system_language_name() -> &'static str {
    I18N.name(system_lang())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogs_have_no_bad_rows() {
        assert_eq!(I18N.check_all(), Vec::<String>::new());
    }

    /// Every catalog holds the same rows: a string added to one is added to
    /// all.
    #[test]
    fn catalogs_have_the_same_keys() {
        let keys = |text: &str| -> std::collections::BTreeSet<String> {
            text.lines()
                .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
                .filter_map(|l| {
                    let mut parts = l.splitn(3, '\t');
                    Some(format!("{}\t{}", parts.next()?, parts.next()?))
                })
                .collect()
        };
        let (first, _, text) = CATALOGS[0];
        let reference = keys(text);
        for (code, _, text) in &CATALOGS[1..] {
            let other = keys(text);
            let missing: Vec<_> = reference.difference(&other).collect();
            let extra: Vec<_> = other.difference(&reference).collect();
            assert!(
                missing.is_empty() && extra.is_empty(),
                "{code} against {first}: missing {missing:?}, extra {extra:?}"
            );
        }
    }

    #[test]
    fn every_language_has_a_name() {
        for (code, name) in languages() {
            assert_ne!(code, name, "{code} needs an `@id language.name` row");
        }
    }

    /// Polish and Ukrainian count in three forms, and decline the month of a
    /// date but not the one over a calendar.
    #[test]
    fn slavic_plurals_and_months() {
        let text = |code: &str, n: u64| {
            let lang = I18N.from_code(code).expect("an embedded catalog");
            I18N.trn(lang, n, "{n} day", "{n} days")
                .replace("{n}", &n.to_string())
        };
        let forms = |code| [1, 3, 5, 12, 21, 22].map(|n| text(code, n));
        assert_eq!(
            forms("pl"),
            ["1 dzień", "3 dni", "5 dni", "12 dni", "21 dni", "22 dni"]
        );
        assert_eq!(
            forms("uk"),
            ["1 день", "3 дні", "5 днів", "12 днів", "21 день", "22 дні"]
        );
        let month = |code: &str, context: &str| {
            let lang = I18N.from_code(code).expect("an embedded catalog");
            I18N.tc(lang, context, "November")
        };
        assert_eq!(month("pl", "date"), "listopada");
        assert_eq!(month("pl", "month"), "listopad");
        assert_eq!(month("uk", "date"), "листопада");
        assert_eq!(month("uk", "month"), "листопад");
    }
}
