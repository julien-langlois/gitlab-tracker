//! "Stop tracking", and its undo: the MRs last taken off the list are kept until
//! others are, with their place, flag, snooze and data.

use super::*;
use std::time::{Duration, Instant};

/// Removals this close are one: the bulk bar sends an event per MR.
const TOGETHER: Duration = Duration::from_millis(500);

/// The MRs last taken off the list.
#[derive(Debug, Clone)]
pub struct Removal {
    /// Each with its place in the list when it left.
    mrs: Vec<(usize, TrackedMr)>,
    at: Instant,
    /// Tells a removal from the one before.
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    pub serial: u64,
}

#[cfg_attr(not(feature = "gui"), allow(dead_code))]
impl Removal {
    pub fn ids(&self) -> impl ExactSizeIterator<Item = &str> {
        self.mrs.iter().map(|(_, mr)| mr.id.as_str())
    }
}

impl App {
    /// Takes `!id` off the list, and keeps it for [`App::undo_removal`]; `false`
    /// when it is not tracked. Discovery leaves it alone from now on.
    pub fn stop_tracking(&mut self, id: &str) -> bool {
        let Some(place) = self.mrs.iter().position(|mr| mr.id == id) else {
            return false;
        };
        let mr = self.mrs.remove(place);
        self.dismissed_mr_ids.insert(id.to_string());
        let now = Instant::now();
        match &mut self.removal {
            // An undone one is over: what comes next is another.
            Some(last) if now - last.at < TOGETHER && !last.mrs.is_empty() => {
                last.mrs.push((place, mr));
                last.at = now;
            }
            last => {
                let serial = last.as_ref().map_or(1, |l| l.serial + 1);
                *last = Some(Removal {
                    mrs: vec![(place, mr)],
                    at: now,
                    serial,
                });
            }
        }
        self.clamp_selection();
        self.recompute_api_call_estimate();
        true
    }

    /// Puts the MRs last taken off the list back where they were, the first of
    /// them selected; their ids, to read again what moved meanwhile.
    pub fn undo_removal(&mut self) -> Vec<String> {
        let Some(removal) = self.removal.as_mut().filter(|r| !r.mrs.is_empty()) else {
            return Vec::new();
        };
        // The serial stays: the next removal is another one.
        let mrs = std::mem::take(&mut removal.mrs);
        let ids: Vec<String> = mrs.iter().map(|(_, mr)| mr.id.clone()).collect();
        for (place, mr) in mrs.into_iter().rev() {
            self.dismissed_mr_ids.remove(&mr.id);
            // Tracked again by hand meanwhile: that one stays.
            if self.mrs.iter().all(|m| m.id != mr.id) {
                self.mrs.insert(place.min(self.mrs.len()), mr);
            }
        }
        let row = self
            .visible_mrs()
            .position(|mr| Some(&mr.id) == ids.first());
        if row.is_some() {
            self.table_state.select(row);
            self.selection_moved = true;
        }
        // Their place is another if the list was sorted since.
        self.needs_sort = true;
        self.recompute_api_call_estimate();
        ids
    }
}
