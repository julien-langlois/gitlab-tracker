//! The window's color themes: which one is in use, which ones there are.
//!
//! A theme has an identity (the tracker's dark or light one, or a well-known
//! scheme from `bevel-schemes`: Nord, Dracula…) and an appearance, dark or light ([`bevel_theme::Mode`]). Code that
//! only needs to know whether the window is dark reads the appearance; colors
//! come from the active [`Theme`], never from `Theme::dark()`/`Theme::light()`.
//! The person picks a [`ThemeChoice`]: a theme, or the system's appearance.

use std::sync::OnceLock;

use bevel_schemes::Scheme;
use bevel_theme::{Mode, Theme};

/// One of the window's themes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ThemeId {
    /// GitLab Tracker Dark, the default.
    #[default]
    TrackerDark,
    /// GitLab Tracker Light.
    TrackerLight,
    /// A well-known scheme, by its `bevel-schemes` slug (always one of
    /// `bevel_schemes::ALL`: made by [`ThemeId::from_key`] or [`ThemeId::schemes`]).
    Scheme(&'static str),
}

impl ThemeId {
    #[cfg(test)]
    /// The tracker's own themes.
    pub const TRACKER: [ThemeId; 2] = [ThemeId::TrackerDark, ThemeId::TrackerLight];

    #[cfg(test)]
    /// Every theme, in the order they are offered: the tracker's, then the
    /// schemes, dark ones first.
    pub fn all() -> impl Iterator<Item = ThemeId> {
        Self::TRACKER.into_iter().chain(Self::schemes())
    }

    /// The well-known schemes, dark ones first.
    pub fn schemes() -> impl Iterator<Item = ThemeId> {
        bevel_schemes::ALL.iter().map(|s| ThemeId::Scheme(s.slug))
    }

    /// The scheme it is made from, if it is one.
    pub fn scheme(self) -> Option<&'static Scheme> {
        match self {
            ThemeId::Scheme(slug) => bevel_schemes::by_slug(slug),
            _ => None,
        }
    }

    /// The name it is saved under in the window's preferences: never changed
    /// once shipped (a scheme's slug, which `bevel-schemes` never changes).
    pub fn key(self) -> &'static str {
        match self {
            ThemeId::TrackerDark => "tracker-dark",
            ThemeId::TrackerLight => "tracker-light",
            ThemeId::Scheme(slug) => slug,
        }
    }

    /// The theme saved as `key` (`None`: unknown, e.g. from a newer version).
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "tracker-dark" => Some(ThemeId::TrackerDark),
            "tracker-light" => Some(ThemeId::TrackerLight),
            slug => bevel_schemes::by_slug(slug).map(|s| ThemeId::Scheme(s.slug)),
        }
    }

    /// Its name as offered: the tracker's are translated, a scheme's is its own.
    pub fn name(self) -> &'static str {
        match self {
            ThemeId::TrackerDark => crate::i18n::tl("GitLab Tracker Dark"),
            ThemeId::TrackerLight => crate::i18n::tl("GitLab Tracker Light"),
            ThemeId::Scheme(_) => self.scheme().map_or("", |s| s.name),
        }
    }

    /// The default theme of an appearance.
    pub fn for_mode(mode: Mode) -> Self {
        match mode {
            Mode::Dark => ThemeId::TrackerDark,
            Mode::Light => ThemeId::TrackerLight,
        }
    }

    /// Its colors, sizes and fonts.
    pub fn theme(self) -> Theme {
        match self {
            ThemeId::TrackerDark => Theme::dark(),
            ThemeId::TrackerLight => Theme::light(),
            // Made once per scheme: the cards preview every one of them each frame.
            ThemeId::Scheme(slug) => {
                static MADE: OnceLock<Vec<Theme>> = OnceLock::new();
                let made = MADE
                    .get_or_init(|| bevel_schemes::ALL.iter().map(Theme::from_scheme).collect());
                bevel_schemes::ALL
                    .iter()
                    .position(|s| s.slug == slug)
                    .map_or_else(Theme::dark, |i| made[i])
            }
        }
    }

    /// Whether it is dark or light.
    pub fn mode(self) -> Mode {
        self.theme().mode
    }

    /// The theme the title bar's sun/moon button switches to: the other
    /// appearance of the same family (Catppuccin Mocha ↔ Latte), else the
    /// tracker's theme of the other appearance.
    pub fn counterpart(self) -> Self {
        match self {
            ThemeId::TrackerDark => ThemeId::TrackerLight,
            ThemeId::TrackerLight => ThemeId::TrackerDark,
            ThemeId::Scheme(_) => match self.scheme().and_then(Scheme::counterpart) {
                Some(other) => ThemeId::Scheme(other.slug),
                None => match self.mode() {
                    Mode::Dark => ThemeId::TrackerLight,
                    Mode::Light => ThemeId::TrackerDark,
                },
            },
        }
    }
}

/// What the window's theme follows: one theme, or the system's appearance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeChoice {
    /// Always this theme.
    Fixed(ThemeId),
    /// The default theme of the desktop's appearance, dark or light, as it
    /// changes; dark while the desktop doesn't say.
    System,
}

impl Default for ThemeChoice {
    fn default() -> Self {
        ThemeChoice::Fixed(ThemeId::default())
    }
}

impl ThemeChoice {
    /// The key it is saved under: a theme's, or `system`.
    pub fn key(self) -> &'static str {
        match self {
            ThemeChoice::Fixed(id) => id.key(),
            ThemeChoice::System => "system",
        }
    }

    /// The choice saved as `key` (`None`: unknown).
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "system" => Some(ThemeChoice::System),
            key => ThemeId::from_key(key).map(ThemeChoice::Fixed),
        }
    }

    /// The theme to show, given the system's appearance when it is known.
    pub fn resolve(self, system: Option<Mode>) -> ThemeId {
        match self {
            ThemeChoice::Fixed(id) => id,
            ThemeChoice::System => ThemeId::for_mode(system.unwrap_or(Mode::Dark)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_is_saved_and_read_back_under_its_own_key() {
        assert_eq!(ThemeId::all().count(), 12);
        for id in ThemeId::all() {
            assert_eq!(ThemeId::from_key(id.key()), Some(id));
            assert!(!id.name().is_empty());
        }
        assert_eq!(ThemeId::from_key("a-theme-from-a-newer-version"), None);
    }

    #[test]
    fn following_the_system_shows_its_appearance_and_dark_while_unknown() {
        let system = ThemeChoice::System;
        assert_eq!(system.resolve(Some(Mode::Light)), ThemeId::TrackerLight);
        assert_eq!(system.resolve(Some(Mode::Dark)), ThemeId::TrackerDark);
        assert_eq!(system.resolve(None), ThemeId::TrackerDark);
        let fixed = ThemeChoice::Fixed(ThemeId::TrackerLight);
        assert_eq!(fixed.resolve(Some(Mode::Dark)), ThemeId::TrackerLight);
        for choice in [system, fixed, ThemeChoice::default()] {
            assert_eq!(ThemeChoice::from_key(choice.key()), Some(choice));
        }
    }

    #[test]
    fn the_counterpart_has_the_other_appearance_and_leads_back() {
        for id in ThemeId::all() {
            assert_ne!(id.counterpart().mode(), id.mode(), "{id:?}");
            assert_eq!(ThemeId::for_mode(id.mode()).mode(), id.mode());
        }
        for id in ThemeId::TRACKER {
            assert_eq!(id.counterpart().counterpart(), id);
        }
        let mocha = ThemeId::from_key("catppuccin-mocha");
        let latte = ThemeId::from_key("catppuccin-latte");
        assert_eq!(mocha.map(ThemeId::counterpart), latte);
        assert_eq!(latte.map(ThemeId::counterpart), mocha);
        // Nord has no light variant: the tracker's light theme.
        assert_eq!(
            ThemeId::from_key("nord").map(ThemeId::counterpart),
            Some(ThemeId::TrackerLight)
        );
    }

    #[test]
    fn a_scheme_s_theme_has_its_variant_and_its_ground() {
        for id in ThemeId::schemes() {
            let scheme = id.scheme().expect("a scheme");
            let dark = scheme.variant == bevel_schemes::Variant::Dark;
            assert_eq!(id.mode() == Mode::Dark, dark, "{id:?}");
            let bg = scheme.background();
            assert_eq!(
                id.theme().palette.content,
                egui::Color32::from_rgb(bg.r, bg.g, bg.b)
            );
        }
    }
}
