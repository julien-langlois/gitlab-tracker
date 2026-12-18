//! Tickets chosen by hand: an MR whose detected ticket is wrong (a `#1` in a
//! stack trace, another tracker's issue number) gets the right one, or none.
//! The choice is kept on this machine, by tracker; GitLab and the tracker are
//! not changed. Every view reads the MR's `linked_ticket`, which follows it.

use super::*;
use gitlab_tracker_core::{LinkedTicket, TicketReference, TrackerError};

pub use crate::state_db::TicketChoice;

/// What the user picks as an MR's ticket (in the window; the terminal shows it).
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TicketPick {
    /// The ticket detected in the MR's title or description (forgets the choice).
    Detected,
    /// This ticket, whatever the MR names.
    Ticket(String),
    /// No ticket: the MR names one, but it is not one.
    NoTicket,
}

/// A ticket as the tracker answered for the picker and the ticket card.
#[derive(Debug, Clone)]
pub enum TicketLookup {
    Loading,
    Found(Box<LinkedTicket>),
    /// The tracker has no such ticket.
    Missing,
    /// The ticket exists, out of the key's reach (a private project).
    NoAccess,
    /// The tracker could not be asked: the message says why.
    Failed(#[cfg_attr(not(feature = "gui"), allow(dead_code))] String),
}

/// References a picker offers at most: a description that names more is rare,
/// and "Another ticket" takes the rest.
pub const MAX_TICKET_OPTIONS: usize = 4;

/// The terminal's ticket picker, while open: its rows are the MR's references
/// ([`App::ticket_options`]), "No ticket for this MR", then "Another ticket".
#[derive(Debug, Clone, Default)]
pub struct TicketPicker {
    pub mr_id: String,
    /// The row under the cursor.
    pub cursor: usize,
    /// What is typed in "Another ticket".
    pub other: String,
}

impl TicketLookup {
    /// The tracker answered that this ticket cannot be read: it has none, or the
    /// key may not see it. Detection moves on to the MR's next number.
    pub fn unreadable(&self) -> bool {
        matches!(self, TicketLookup::Missing | TicketLookup::NoAccess)
    }
}

/// The key of ticket `id` in [`App::ticket_lookups`]: `042` and `42` are one.
pub(super) fn lookup_key(id: &str) -> String {
    id.trim_start_matches('0').to_string()
}

impl App {
    /// The choice made for `mr_id` on the current tracker; one made on another
    /// tracker is ignored.
    pub fn ticket_choice(&self, mr_id: &str) -> Option<&TicketChoice> {
        let tracker = self.tracker.as_ref()?;
        self.ticket_choices
            .get(mr_id)
            .filter(|choice| choice.tracker == tracker.name())
    }

    /// The ticket `mr` is linked to: the one chosen by hand, else the one its
    /// title or description names.
    pub fn ticket_ref(&self, mr: &TrackedMr) -> Option<String> {
        match self.ticket_choice(&mr.id) {
            Some(choice) => choice.ticket.clone(),
            None => self.detected_ticket(mr),
        }
    }

    /// The ticket `mr` names: the first reference the tracker has not said it
    /// lacks (a `#7` that is no ticket gives way to the `#4290` after it), else
    /// the first one, for the card to say it is not found.
    pub fn detected_ticket(&self, mr: &TrackedMr) -> Option<String> {
        let references = self
            .tracker
            .as_ref()?
            .find_ticket_references(&mr.title, &mr.description);
        references
            .iter()
            .find(|r| {
                !self
                    .ticket_lookup(&r.id)
                    .is_some_and(TicketLookup::unreadable)
            })
            .or(references.first())
            .map(|r| r.id.clone())
    }

    /// The references a picker offers for `mr`, at most [`MAX_TICKET_OPTIONS`].
    pub fn ticket_options(&self, mr: &TrackedMr) -> Vec<TicketReference> {
        let mut references = self
            .tracker
            .as_ref()
            .map(|t| t.find_ticket_references(&mr.title, &mr.description))
            .unwrap_or_default();
        references.truncate(MAX_TICKET_OPTIONS);
        references
    }

    /// The picker's row of what `mr` is linked to now: its choice, else its
    /// detected ticket (`options.len()`: no ticket, past it: another ticket).
    pub fn ticket_option_now(&self, mr: &TrackedMr, options: &[TicketReference]) -> usize {
        let at = |id: &str| {
            options
                .iter()
                .position(|r| lookup_key(&r.id) == lookup_key(id))
        };
        match self.ticket_choice(&mr.id).map(|c| c.ticket.clone()) {
            Some(None) => options.len(),
            Some(Some(id)) => at(&id).unwrap_or(options.len() + 1),
            None => self
                .detected_ticket(mr)
                .and_then(|id| at(&id))
                .unwrap_or(options.len() + 1),
        }
    }

    /// What a picker saves for row `selected` (`typed`: "Another ticket"'s
    /// text): only a ticket the tracker has, or no ticket. The ticket detection
    /// gives anyway is the detection again, not a choice.
    pub fn usable_pick(
        &self,
        mr: &TrackedMr,
        options: &[TicketReference],
        selected: usize,
        typed: &str,
    ) -> Option<TicketPick> {
        let id = match selected {
            i if i < options.len() => options[i].id.clone(),
            i if i == options.len() => return Some(TicketPick::NoTicket),
            _ => self.tracker.as_ref()?.parse_ticket_ref(typed)?,
        };
        if !matches!(self.ticket_lookup(&id), Some(TicketLookup::Found(_))) {
            return None;
        }
        let detected = self
            .detected_ticket(mr)
            .is_some_and(|d| lookup_key(&d) == lookup_key(&id));
        Some(if detected {
            TicketPick::Detected
        } else {
            TicketPick::Ticket(id)
        })
    }

    /// Opens the terminal's picker on MR `mr_id` and asks the tracker about
    /// its choices.
    pub fn open_ticket_picker(&mut self, mr_id: &str, tx: &UnboundedSender<AppEvent>) {
        if self.tracker.is_none() {
            return;
        }
        let Some(mr) = self.mrs.iter().find(|mr| mr.id == mr_id) else {
            return;
        };
        let options = self.ticket_options(mr);
        let cursor = self.ticket_option_now(mr, &options);
        let other = match self.ticket_choice(mr_id).and_then(|c| c.ticket.clone()) {
            Some(id) if cursor > options.len() => id,
            _ => String::new(),
        };
        let mut ids: Vec<String> = options.into_iter().map(|r| r.id).collect();
        ids.extend(self.ticket_choice(mr_id).and_then(|c| c.ticket.clone()));
        self.ticket_picker = Some(TicketPicker {
            mr_id: mr_id.to_string(),
            cursor,
            other,
        });
        self.input_mode = super::InputMode::TicketPicker;
        self.look_up_tickets(ids, tx);
    }

    /// The MRs, without a choice, that name ticket `id` among their references:
    /// their detected ticket may change once the tracker says it lacks `id`.
    pub(super) fn mrs_naming(&self, id: &str) -> Vec<String> {
        let Some(tracker) = self.tracker.as_ref() else {
            return Vec::new();
        };
        let key = lookup_key(id);
        self.mrs
            .iter()
            .filter(|mr| self.ticket_choice(&mr.id).is_none())
            .filter(|mr| {
                tracker
                    .find_ticket_references(&mr.title, &mr.description)
                    .iter()
                    .any(|r| lookup_key(&r.id) == key)
            })
            .map(|mr| mr.id.clone())
            .collect()
    }

    /// What the tracker answered for ticket `id`, when it was asked.
    pub fn ticket_lookup(&self, id: &str) -> Option<&TicketLookup> {
        self.ticket_lookups.get(&lookup_key(id))
    }

    /// Asks the tracker for the tickets `ids` (the picker's choices). A ticket an
    /// MR is already linked to is known at once; one asked before is not asked
    /// again.
    pub fn look_up_tickets(&mut self, ids: Vec<String>, tx: &UnboundedSender<AppEvent>) {
        let Some(provider) = self.tracker.clone() else {
            return;
        };
        for id in ids {
            let key = lookup_key(&id);
            if self.ticket_lookups.contains_key(&key) {
                continue;
            }
            let known = self
                .mrs
                .iter()
                .filter_map(|mr| mr.linked_ticket.as_ref())
                .find(|ticket| lookup_key(&ticket.id) == key);
            if let Some(ticket) = known {
                let found = TicketLookup::Found(Box::new(ticket.clone()));
                self.ticket_lookups.insert(key, found);
                continue;
            }
            self.ticket_lookups.insert(key, TicketLookup::Loading);
            spawn_ticket_lookup(Arc::clone(&provider), id, tx);
        }
    }

    /// Records the tracker's answer for ticket `id`.
    pub(crate) fn on_ticket_looked_up(
        &mut self,
        id: &str,
        result: Result<Box<LinkedTicket>, TrackerError>,
    ) {
        let lookup = match result {
            Ok(ticket) => TicketLookup::Found(ticket),
            Err(TrackerError::NotFound(_)) => TicketLookup::Missing,
            Err(TrackerError::NoAccess(_)) => TicketLookup::NoAccess,
            Err(error) => TicketLookup::Failed(error.to_string()),
        };
        let key = lookup_key(id);
        self.ticket_lookups.insert(key.clone(), lookup);
        self.time_ticket_miss(&key);
    }

    /// Links `mr_id` to the ticket picked and reads it from the tracker. Returns
    /// what to store (`Some(None)`: forget the choice), `None` when nothing
    /// changed (no tracker, unknown MR).
    pub fn set_ticket_pick(
        &mut self,
        mr_id: &str,
        pick: TicketPick,
        tx: &UnboundedSender<AppEvent>,
    ) -> Option<Option<TicketChoice>> {
        let tracker = self.tracker.as_ref()?.name().to_string();
        self.mrs.iter().find(|mr| mr.id == mr_id)?;
        let choice = match &pick {
            TicketPick::Detected => None,
            TicketPick::Ticket(id) => Some(Some(id.clone())),
            TicketPick::NoTicket => Some(None),
        }
        .map(|ticket| TicketChoice {
            tracker,
            ticket,
            chosen_at: chrono::Utc::now().to_rfc3339(),
        });
        self.ticket_troubles_stale = true;
        match &choice {
            Some(choice) => {
                self.ticket_choices
                    .insert(mr_id.to_string(), choice.clone());
            }
            None => {
                self.ticket_choices.remove(mr_id);
            }
        }
        // The ticket just looked up shows at once; the read below refreshes it.
        let known = match &pick {
            TicketPick::Ticket(id) => match self.ticket_lookup(id) {
                Some(TicketLookup::Found(ticket)) => Some(ticket.as_ref().clone()),
                _ => None,
            },
            _ => None,
        };
        if let Some(mr) = self.mrs.find_mut(mr_id) {
            if pick == TicketPick::NoTicket || known.is_some() {
                mr.linked_ticket = known;
            }
        }
        self.sync_linked_ticket(mr_id, false, false, tx);
        // The MR leaves (or joins) the tickets to check at once.
        self.refresh_ticket_troubles();
        Some(choice)
    }
}

/// Reads ticket `id` for the picker and emits `TicketLookedUp`.
fn spawn_ticket_lookup(
    provider: Arc<dyn gitlab_tracker_core::TrackerProvider>,
    id: String,
    tx: &UnboundedSender<AppEvent>,
) {
    let tx = tx.clone();
    tokio::spawn(async move {
        let result = provider.fetch_ticket(&id).await;
        let _ = tx.send(AppEvent::TicketLookedUp {
            id,
            result: result.map(Box::new),
        });
    });
}

#[cfg(test)]
mod tests;
