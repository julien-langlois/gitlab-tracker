//! Terminal colors as theme colors, for what the window shares with the terminal
//! UI (cockpit counters, configured label colors).
//!
//! Named colors become the theme's tones, and RGB colors keep their hue, made lighter
//! or darker by the theme until they read at WCAG AA on its surfaces.

use bevel_theme::{Theme, Tone};
use egui::Color32;
use ratatui::style::Color;

/// The tone a named terminal color stands for.
fn tone(color: Color, theme: &Theme) -> Option<Tone> {
    let t = &theme.tones;
    Some(match color {
        Color::Red | Color::LightRed => t.red,
        Color::Green | Color::LightGreen => t.green,
        Color::Yellow | Color::LightYellow => t.amber,
        Color::Blue | Color::LightBlue => t.blue,
        Color::Magenta | Color::LightMagenta => t.purple,
        Color::Cyan | Color::LightCyan => t.teal,
        Color::Gray | Color::DarkGray => t.gray,
        _ => return None,
    })
}

/// A terminal foreground color as a theme color (`None`: the default text color).
pub fn foreground(color: Color, theme: &Theme) -> Option<Color32> {
    let p = &theme.palette;
    match color {
        Color::Reset | Color::White | Color::Black | Color::Indexed(_) => None,
        // Cyan is the terminal UI's accent.
        Color::Cyan | Color::LightCyan => Some(p.accent),
        Color::Gray => Some(p.text_secondary),
        Color::DarkGray => Some(p.text_muted),
        Color::Rgb(r, g, b) => Some(theme.readable(Color32::from_rgb(r, g, b))),
        named => tone(named, theme).map(|t| t.fg),
    }
}
