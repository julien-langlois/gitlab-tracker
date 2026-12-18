//! The tickets the tracker cannot give (none by that number, or out of the
//! key's reach) and the MRs they leave without a ticket: the "Tickets to check"
//! view of the list and the card of the Tracker page. The tracker's answers are
//! saved with the state (`tracker.db`), so the MRs are known at startup, and
//! asked again once a day old.

use super::ticket_choice::lookup_key;
use super::*;
use crate::state_db::TicketMiss;
use crate::storage::TrackerMisses;
use chrono::{DateTime, Utc};
use gitlab_tracker_core::TicketReference;

/// The id of the "Tickets to check" view (`filters_core.rs`).
pub const TICKETS_TO_CHECK: &str = "tickets_to_check";

/// How long, in hours, the tracker's "cannot give" holds before it is asked again.
const RECHECK_HOURS: i64 = 24;

/// An MR whose ticket the tracker cannot give.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketTrouble {
    /// The first ticket the MR names: the tracker cannot give it.
    pub ticket: String,
    /// It exists, out of the key's reach (else: no ticket by that number).
    pub no_access: bool,
    /// Where the MR names it.
    pub reference: TicketReference,
    /// A later number of the MR, linked instead: the MR set itself right. `None`:
    /// none of its numbers is a ticket the tracker gives, the MR is to check.
    pub stand_in: Option<String>,
}

fn recheck() -> chrono::TimeDelta {
    chrono::TimeDelta::hours(RECHECK_HOURS)
}

impl App {
    /// Takes back the misses saved for the current tracker, those under a day
    /// old: the MRs naming them fall back at once, without asking the tracker.
    pub fn restore_ticket_misses(&mut self, misses: Vec<TicketMiss>, now: DateTime<Utc>) {
        for miss in misses {
            let Ok(at) = DateTime::parse_from_rfc3339(&miss.checked_at) else {
                continue;
            };
            let at = at.with_timezone(&Utc);
            let key = lookup_key(&miss.ticket);
            if now - at >= recheck() || self.ticket_lookups.contains_key(&key) {
                continue;
            }
            let lookup = if miss.no_access {
                TicketLookup::NoAccess
            } else {
                TicketLookup::Missing
            };
            self.ticket_lookups.insert(key.clone(), lookup);
            self.ticket_missed_at.insert(key, at);
        }
        self.ticket_troubles_stale = true;
    }

    /// The misses to save, with the tracker's name; `None` without a tracker.
    pub fn ticket_misses(&self) -> Option<TrackerMisses> {
        let tracker = self.tracker.as_ref()?.name().to_string();
        let mut misses: Vec<TicketMiss> = self
            .ticket_lookups
            .iter()
            .filter_map(|(key, lookup)| {
                let no_access = match lookup {
                    TicketLookup::Missing => false,
                    TicketLookup::NoAccess => true,
                    _ => return None,
                };
                Some(TicketMiss {
                    ticket: key.clone(),
                    no_access,
                    checked_at: self.ticket_missed_at.get(key)?.to_rfc3339(),
                })
            })
            .collect();
        misses.sort_by(|a, b| a.ticket.cmp(&b.ticket));
        Some(TrackerMisses { tracker, misses })
    }

    /// Notes when the tracker answered for ticket `key`: a miss is timed, a
    /// ticket it gives (or a failure) is no miss any more.
    pub(super) fn time_ticket_miss(&mut self, key: &str) {
        let missed = self
            .ticket_lookups
            .get(key)
            .is_some_and(TicketLookup::unreadable);
        if missed {
            self.ticket_missed_at.insert(key.to_string(), Utc::now());
        } else {
            self.ticket_missed_at.remove(key);
        }
        self.ticket_troubles_stale = true;
    }

    /// Asks the tracker again for the misses a day old: the MRs naming them
    /// re-read their first ticket.
    pub fn expire_ticket_misses(&mut self, now: DateTime<Utc>, tx: &UnboundedSender<AppEvent>) {
        let old: Vec<String> = self
            .ticket_missed_at
            .iter()
            .filter(|(_, at)| now - **at >= recheck())
            .map(|(key, _)| key.clone())
            .collect();
        if old.is_empty() {
            return;
        }
        let mut mrs: Vec<String> = old.iter().flat_map(|key| self.mrs_naming(key)).collect();
        mrs.sort();
        mrs.dedup();
        for key in &old {
            self.ticket_missed_at.remove(key);
            self.ticket_lookups.remove(key);
        }
        for mr_id in mrs {
            self.sync_linked_ticket(&mr_id, false, false, tx);
        }
        self.ticket_troubles_stale = true;
    }

    /// Rebuilds [`App::ticket_troubles`] when an event changed them.
    pub fn refresh_ticket_troubles(&mut self) {
        if !std::mem::take(&mut self.ticket_troubles_stale) {
            return;
        }
        self.ticket_troubles = self
            .mrs
            .iter()
            .filter_map(|mr| Some((mr.id.clone(), self.ticket_trouble(mr)?)))
            .collect();
    }

    /// Whether the tracker cannot give `mr`'s first ticket, and what stands in.
    /// An MR whose ticket was chosen by hand has none.
    fn ticket_trouble(&self, mr: &TrackedMr) -> Option<TicketTrouble> {
        if self.ticket_choice(&mr.id).is_some() {
            return None;
        }
        let references = self
            .tracker
            .as_ref()?
            .find_ticket_references(&mr.title, &mr.description);
        let first = references.first()?;
        let no_access = match self.ticket_lookup(&first.id)? {
            TicketLookup::Missing => false,
            TicketLookup::NoAccess => true,
            _ => return None,
        };
        let stand_in = references
            .iter()
            .find(|r| {
                !self
                    .ticket_lookup(&r.id)
                    .is_some_and(TicketLookup::unreadable)
            })
            .map(|r| r.id.clone());
        Some(TicketTrouble {
            ticket: first.id.clone(),
            no_access,
            reference: first.clone(),
            stand_in,
        })
    }

    /// Whether `mr_id`'s ticket is to check: none of its numbers is a ticket the
    /// tracker gives.
    pub fn ticket_to_check(&self, mr_id: &str) -> bool {
        self.ticket_troubles
            .get(mr_id)
            .is_some_and(|t| t.stand_in.is_none())
    }

    /// The MRs whose ticket is to check (`stand_in` none), else those set right
    /// by a later number; in the list's order.
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    pub fn ticket_troubles_of(&self, set_right: bool) -> Vec<(&TrackedMr, &TicketTrouble)> {
        self.mrs
            .iter()
            .filter_map(|mr| Some((mr, self.ticket_troubles.get(&mr.id)?)))
            .filter(|(_, t)| t.stand_in.is_some() == set_right)
            .collect()
    }
}

#[cfg(test)]
mod tests;
