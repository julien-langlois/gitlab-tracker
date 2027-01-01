//! Charts of a page that share their time axis: the period under the pointer
//! in one is marked in the others.
//!
//! A chart says which period it has under the pointer ([`hover`]) and draws
//! the mark where [`marked`] gives one of its own. Seen one frame later.

use std::cell::Cell;

#[cfg(any(feature = "stats", test))]
use chrono::{Datelike, NaiveDate};

/// A period, by its first day.
pub type Key = i32;

thread_local! {
    /// The period marked this frame, and the one hovered since it began.
    static MARKED: Cell<Option<Key>> = const { Cell::new(None) };
    static HOVERED: Cell<Option<Key>> = const { Cell::new(None) };
}

/// The key of the period starting on `day`.
#[cfg(any(feature = "stats", test))]
pub fn key(day: NaiveDate) -> Key {
    day.num_days_from_ce()
}

/// The period of `keys` marked this frame, by its index.
pub fn marked(keys: &[Key]) -> Option<usize> {
    let marked = MARKED.get()?;
    keys.iter().position(|k| *k == marked)
}

/// The pointer is over the period `key` in a chart.
pub fn hover(key: Key) {
    HOVERED.set(Some(key));
}

/// At the end of a frame: what was hovered is marked in the next one, asked for
/// when that changes anything.
pub fn turn(ctx: &egui::Context) {
    let hovered = HOVERED.take();
    if MARKED.replace(hovered) != hovered {
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hovered_period_is_marked_for_one_frame() {
        let ctx = egui::Context::default();
        let day = |d| key(NaiveDate::from_ymd_opt(2026, 12, d).unwrap());
        hover(day(7));
        assert_eq!(marked(&[day(7)]), None, "not before the frame ends");
        turn(&ctx);
        assert_eq!(marked(&[day(1), day(7)]), Some(1));
        assert_eq!(marked(&[day(14)]), None, "another axis");
        turn(&ctx);
        assert_eq!(marked(&[day(7)]), None);
    }
}
