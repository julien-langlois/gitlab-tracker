//! The window's color themes: which one is in use, which ones there are.
//!
//! A theme has an identity (the tracker's dark or light one, later named
//! schemes) and an appearance, dark or light ([`bevel_theme::Mode`]). Code that
//! only needs to know whether the window is dark reads the appearance; colors
//! come from the active [`Theme`], never from `Theme::dark()`/`Theme::light()`.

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
    fn the_counterpart_has_the_other_appearance_and_leads_back() {
        for id in ThemeId::ALL {
            assert_ne!(id.counterpart().mode(), id.mode());
            assert_eq!(id.counterpart().counterpart(), id);
            assert_eq!(ThemeId::for_mode(id.mode()).mode(), id.mode());
        }
    }
}
