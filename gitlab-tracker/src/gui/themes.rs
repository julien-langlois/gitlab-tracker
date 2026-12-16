//! The window's color themes: which one is in use, which ones there are.
//!
//! A theme has an identity (the tracker's dark or light one, later named
//! schemes) and an appearance, dark or light ([`bevel_theme::Mode`]). Code that
//! only needs to know whether the window is dark reads the appearance; colors
//! come from the active [`Theme`], never from `Theme::dark()`/`Theme::light()`.
//! The person picks a [`ThemeChoice`]: a theme, or the system's appearance.

use bevel_theme::{Mode, Theme};

/// One of the window's themes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ThemeId {
    /// GitLab Tracker Dark, the default.
    #[default]
    TrackerDark,
    /// GitLab Tracker Light.
    TrackerLight,
}

impl ThemeId {
    /// Every theme, in the order they are offered.
    #[cfg(test)]
    pub const ALL: [ThemeId; 2] = [ThemeId::TrackerDark, ThemeId::TrackerLight];

    /// The name it is saved under in the window's preferences: never changed
    /// once shipped.
    pub fn key(self) -> &'static str {
        match self {
            ThemeId::TrackerDark => "tracker-dark",
            ThemeId::TrackerLight => "tracker-light",
        }
    }

    /// The theme saved as `key` (`None`: unknown, e.g. from a newer version).
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "tracker-dark" => Some(ThemeId::TrackerDark),
            "tracker-light" => Some(ThemeId::TrackerLight),
            _ => None,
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
        }
    }

    /// Whether it is dark or light.
    pub fn mode(self) -> Mode {
        self.theme().mode
    }

    /// The theme the title bar's sun/moon button switches to: the other
    /// appearance of the same family.
    pub fn counterpart(self) -> Self {
        match self {
            ThemeId::TrackerDark => ThemeId::TrackerLight,
            ThemeId::TrackerLight => ThemeId::TrackerDark,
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
        for id in ThemeId::ALL {
            assert_eq!(ThemeId::from_key(id.key()), Some(id));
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
        for id in ThemeId::ALL {
            assert_ne!(id.counterpart().mode(), id.mode());
            assert_eq!(id.counterpart().counterpart(), id);
            assert_eq!(ThemeId::for_mode(id.mode()).mode(), id.mode());
        }
    }
}
