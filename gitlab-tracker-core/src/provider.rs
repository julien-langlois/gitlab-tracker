use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Typed error returned by [`TrackerProvider`] operations.
///
/// Using `thiserror` instead of `Result<(), String>` gives callers a proper
/// type to match on, enables `?` propagation, and keeps error messages
/// consistent across all provider implementations.
#[derive(Debug, thiserror::Error)]
pub enum TrackerError {
    /// A network or HTTP-level failure occurred.
    #[error("Network error: {0}")]
    Network(String),
    /// The API token is missing, expired, or rejected.
    #[error("Authentication failed: {0}")]
    Auth(String),
    /// The requested ticket does not exist on the tracker.
    #[error("Ticket not found: {0}")]
    NotFound(String),
    /// The ticket exists, but the token may not read it (a private project):
    /// about this ticket only, the token itself is fine.
    #[error("No access to this ticket: {0}")]
    NoAccess(String),
    /// The operation is not supported by this provider implementation.
    #[error("Not supported by this tracker: {0}")]
    Unsupported(String),
    /// Any other provider-specific error not covered by the variants above.
    #[error("{0}")]
    Other(String),
}

/// Current schema version for [`LinkedTicket`].
///
/// Increment this constant whenever fields are added to or removed from `LinkedTicket`.
/// Any cached ticket whose `schema_version` is lower than this value will be invalidated
/// and re-fetched from the tracker on the next startup, ensuring stale caches never
/// silently hide newly added fields.
pub const LINKED_TICKET_SCHEMA_VERSION: u32 = 2;

/// A lightweight reference to an external tracker ticket linked to a MR.
///
/// This struct is the only data type exchanged between the orchestrator
/// (`gitlab-tracker`) and any tracker plugin (Redmine, Jira, Trello, …).
/// It is intentionally flat and display-oriented — the orchestrator does not
/// need to know anything about the internal data model of the tracker.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinkedTicket {
    /// Schema version — used to detect stale cached tickets after a struct upgrade.
    /// Defaults to `0` when absent (pre-versioning cache entries), which guarantees
    /// they are always invalidated on first run after this field was introduced.
    #[serde(default)]
    pub schema_version: u32,
    /// Numeric or alphanumeric identifier as shown in the tracker UI (e.g. "1234", "PROJ-42").
    pub id: String,
    /// Short title / subject of the ticket.
    pub subject: String,
    /// Human-readable status label (e.g. "In Progress", "Resolved").
    pub status: String,
    /// Direct URL to open the ticket in a browser.
    pub url: String,
    /// Original creator of the ticket (display name).
    /// `None` when not provided by the tracker.
    #[serde(default)]
    pub author: Option<String>,
    /// User currently assigned to the ticket (display name).
    /// `None` when unassigned or not supported by the tracker.
    #[serde(default)]
    pub assignee: Option<String>,
    /// Estimated time to complete the ticket, in seconds (e.g. from Redmine `/estimate`).
    /// `None` when not set or not supported by the tracker.
    #[serde(default)]
    pub time_estimate: Option<u32>,
    /// Time already spent on the ticket, in seconds (e.g. from Redmine time entries).
    /// `None` when not set or not supported by the tracker.
    #[serde(default)]
    pub time_spent: Option<u32>,
    /// Remaining time (ETC) in seconds as reported by the tracker.
    /// `None` when not set or not supported by the tracker.
    #[serde(default)]
    pub time_remaining: Option<u32>,
    /// Type / category of the ticket as defined by the tracker (e.g. "Bug", "Evolution").
    /// The label is tracker-specific and may be in any language — do not hardcode colour logic
    /// on its value; use the tracker's colour settings in `projects.toml` instead.
    /// `None` when not provided by the tracker.
    #[serde(default)]
    pub tracker_type: Option<String>,
    /// Priority label of the ticket as defined by the tracker (e.g. "High", "Low").
    /// Same caveat as `tracker_type` — colour mapping is user-configurable.
    /// `None` when not provided by the tracker.
    #[serde(default)]
    pub priority: Option<String>,
    /// Target version / sprint / release the ticket is assigned to (e.g. "v1.2.3", "Sprint 42").
    /// `None` when not set or not supported by the tracker.
    #[serde(default)]
    pub version: Option<String>,
    /// Start date of the ticket in `YYYY-MM-DD` format.
    /// `None` when not set or not supported by the tracker.
    #[serde(default)]
    pub start_date: Option<String>,
    /// Completion percentage as reported by the tracker (0–100).
    /// `None` when not set or not supported by the tracker.
    #[serde(default)]
    pub done_ratio: Option<u32>,
}

/// A time-tracking activity category as defined in the tracker (e.g. Redmine enumerations).
///
/// Activities are fetched once at startup and cached in `App` to populate
/// the Log Time popup selector without a network round-trip per keypress.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Activity {
    /// Numeric identifier used when submitting a time entry via the API.
    pub id: u32,
    /// Human-readable label shown in the popup selector (e.g. "Development", "Design").
    pub name: String,
}

/// A single time entry recorded on a tracker ticket.
///
/// Returned by `fetch_time_entries` and displayed in the Inspector's TimeLog view.
#[derive(Debug, Clone)]
pub struct TimeEntry {
    /// Internal tracker identifier for this entry.
    pub id: u64,
    /// Duration in hours as stored by the tracker.
    pub hours: f32,
    /// Activity category associated with this entry.
    pub activity: Activity,
    /// Free-text comment left by the user when logging time.
    pub comment: String,
    /// Display name of the user who logged the time.
    pub user: String,
    /// Date on which the time was spent, in `YYYY-MM-DD` format.
    pub spent_on: String,
}

/// Payload sent to `log_time` when the user confirms the Log Time popup.
///
/// All fields are required — the popup enforces them before submission.
#[derive(Debug, Clone)]
pub struct TimeEntryRequest {
    /// Duration in hours (e.g. `1.5` for 1h30).
    pub hours: f32,
    /// Identifier of the selected activity category.
    pub activity_id: u32,
    /// Optional free-text comment. May be empty.
    pub comment: String,
    /// Date on which the time was spent, in `YYYY-MM-DD` format (defaults to today).
    pub spent_on: String,
}

/// A tracked field that changed between two versions of a [`LinkedTicket`].
///
/// [`LinkedTicket::diff`] is the **only** place that declares which fields are
/// tracked: adding one (e.g. a sprint) is one more `track(…)` line there. The
/// orchestrator and the notification plugin only forward `field`, `old` and `new`.
#[derive(Debug, Clone, PartialEq)]
pub struct TicketChange {
    /// Human-readable field name used in logs and notifications: `"priority"`,
    /// `"status"`, `"assignee"`, `"version"` or `"progress"`.
    pub field: &'static str,
    /// Value before the change, formatted for display (`"Unassigned"`, `"None"`, `"50%"`…).
    pub old: String,
    /// Value after the change, same formatting as `old`.
    pub new: String,
}

impl LinkedTicket {
    /// Computes the list of tracked field changes between `self` (old) and `new`.
    ///
    /// Returns an empty `Vec` when nothing changed. Pure function — no side effects.
    /// Missing values are compared through their display fallback (`"None"`,
    /// `"Unassigned"`, `0%`), which is also what the notification shows.
    pub fn diff(&self, new: &LinkedTicket) -> Vec<TicketChange> {
        let mut changes = Vec::new();
        let mut track = |field: &'static str, old: String, new: String| {
            if old != new {
                changes.push(TicketChange { field, old, new });
            }
        };
        let or = |v: &Option<String>, fallback: &str| v.as_deref().unwrap_or(fallback).to_string();
        let percent = |v: Option<u32>| format!("{}%", v.unwrap_or(0));

        track(
            "priority",
            or(&self.priority, "None"),
            or(&new.priority, "None"),
        );
        track("status", self.status.clone(), new.status.clone());
        track(
            "assignee",
            or(&self.assignee, "Unassigned"),
            or(&new.assignee, "Unassigned"),
        );
        track(
            "version",
            or(&self.version, "None"),
            or(&new.version, "None"),
        );
        // Fires on both increase and decrease.
        track(
            "progress",
            percent(self.done_ratio),
            percent(new.done_ratio),
        );

        changes
    }
}

/// Raw colour maps for badge labels, expressed as plain `(bg, fg)` string pairs.
///
/// Strings use the same vocabulary as `AppConfig::parse_color` in `gitlab-tracker`:
/// named colours (`"red"`, `"#ff6600"`, …) or 6-digit hex (`"#ff6600"`).
///
/// This type lives in `core` so every provider can return it without depending on
/// `ratatui`. The orchestrator (`gitlab-tracker`) is responsible for converting the
/// strings to `ratatui::Color` values via its own `parse_color` function.
#[derive(Debug, Clone, Default)]
pub struct LabelColorMaps {
    /// Colour map for tracker-type labels (e.g. "Bug", "Evolution").
    /// Keys are matched case-insensitively by the renderer; `"*"` is a catch-all fallback.
    pub tracker_type: HashMap<String, (String, String)>,
    /// Colour map for priority labels (e.g. "Normal", "High").
    /// Keys are matched case-insensitively by the renderer; `"*"` is a catch-all fallback.
    pub priority: HashMap<String, (String, String)>,
}

/// A status/transition target exposed by an external tracker.
///
/// The `id` is intentionally a string so providers can expose their native identifier
/// without leaking provider-specific assumptions into the orchestrator. Redmine uses
/// numeric status IDs, while other trackers may use UUIDs, slugs, or transition keys.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TicketTransitionTarget {
    /// Provider-native transition/status identifier to pass back to `transition_ticket_status`.
    pub id: String,
    /// Human-readable label shown to the user, e.g. "Resolved" or "Done".
    pub label: String,
    /// The tracker counts a ticket in this status as closed (Redmine's
    /// `is_closed`); `false` when the tracker does not say.
    #[serde(default)]
    pub closed: bool,
}

/// Optional capability for tracker providers that can transition ticket statuses.
///
/// This trait is deliberately separate from [`TrackerProvider`] so read-only providers
/// do not need to implement mutating operations. Consumers can depend on this trait only
/// when they explicitly need workflow automation.
#[async_trait]
pub trait TicketTransitionProvider: Send + Sync {
    /// Lists the provider-specific statuses/transitions that can be configured by users.
    ///
    /// The result is suitable for a settings UI or a diagnostic command that helps users
    /// map GitLab lifecycle events to tracker-specific transition IDs.
    async fn fetch_transition_targets(&self) -> Result<Vec<TicketTransitionTarget>, TrackerError>;

    /// Transitions the given ticket to the target identified by `target_id`.
    ///
    /// Implementations should validate the ID format required by their backend and return
    /// a typed [`TrackerError`] instead of panicking when the configuration is invalid.
    async fn transition_ticket_status(
        &self,
        ticket_id: &str,
        target_id: &str,
    ) -> Result<(), TrackerError>;
}

/// A ticket reference found in an MR's title or description: what the user picks
/// from when the detected ticket is the wrong one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketReference {
    /// The raw ticket id, as [`TrackerProvider::detect_ticket_id`] returns it.
    pub id: String,
    /// Found in the title (else in the description).
    pub in_title: bool,
    /// The words around the reference, on one line (empty when the provider does
    /// not say), e.g. `…Argument #1 ($address) must be…`.
    pub excerpt: String,
}

/// Contract that every external tracker integration must implement.
///
/// # Design
/// - The orchestrator holds a `Box<dyn TrackerProvider + Send + Sync>` and
///   calls `detect_ticket_id` + `fetch_ticket` without knowing the concrete type.
/// - Each implementation lives in its own crate (e.g. `gitlab-tracker-redmine`).
/// - Adding a new tracker (Jira, Trello, Linear …) only requires a new crate
///   that implements this trait — no change to the orchestrator logic.
///
/// # Thread safety
/// `Send + Sync` is required because the provider is shared across async tasks.
#[async_trait]
pub trait TrackerProvider: Send + Sync {
    /// Human-readable name of the tracker (e.g. "Redmine", "Jira").
    /// Used for logging and UI labels.
    fn name(&self) -> &'static str;

    /// Attempts to extract a ticket identifier from the MR title and/or description.
    ///
    /// Returns the raw ticket id string (e.g. "1234") when found, `None` otherwise.
    /// Implementations should prefer the title over the description when both match.
    fn detect_ticket_id(&self, title: &str, description: &str) -> Option<String>;

    /// Every ticket reference in the MR's title then description, each id once, in
    /// the order found: the choices offered when the detected one is wrong. The
    /// first one is the ticket [`detect_ticket_id`] picks.
    ///
    /// The default offers that one alone, without excerpt; override it when the
    /// tracker can tell every reference.
    ///
    /// [`detect_ticket_id`]: TrackerProvider::detect_ticket_id
    fn find_ticket_references(&self, title: &str, description: &str) -> Vec<TicketReference> {
        self.detect_ticket_id(title, description)
            .map(|id| TicketReference {
                in_title: self.detect_ticket_id(title, "").as_ref() == Some(&id),
                id,
                excerpt: String::new(),
            })
            .into_iter()
            .collect()
    }

    /// The ticket id the user typed or pasted to link an MR by hand: an id, the
    /// id with its usual prefix (`#1234`), or the ticket's URL. `None` when it
    /// names no ticket.
    ///
    /// The default strips the tracker's ticket URL (as [`ticket_url`] builds it)
    /// and a leading `#`, and refuses anything left with a space or a `/`.
    ///
    /// [`ticket_url`]: TrackerProvider::ticket_url
    fn parse_ticket_ref(&self, input: &str) -> Option<String> {
        let input = input.trim();
        let base = self.ticket_url("");
        let id = input
            .strip_prefix(base.as_str())
            .filter(|_| !base.is_empty())
            .unwrap_or(input);
        let id = id.trim_start_matches('#').trim_end_matches('/');
        let valid = !id.is_empty() && !id.contains(char::is_whitespace) && !id.contains('/');
        valid.then(|| id.to_string())
    }

    /// Fetches the full ticket details for the given raw ticket id.
    ///
    /// Errors are typed so the caller can tell a missing ticket (`NotFound`) from a
    /// rejected token (`Auth`) or a network failure, and keep its cached copy on a
    /// transient error. The caller is responsible for caching results.
    async fn fetch_ticket(&self, ticket_id: &str) -> Result<LinkedTicket, TrackerError>;

    /// Builds the direct URL to the ticket from its id.
    ///
    /// This is a pure helper that may be called without a network round-trip
    /// (e.g. to open the browser immediately on keypress while the fetch is pending).
    fn ticket_url(&self, ticket_id: &str) -> String;

    /// Returns the badge colour maps for tracker-type and priority labels.
    ///
    /// The returned strings are colour names or hex codes understood by the
    /// orchestrator's `parse_color` function (`"red"`, `"#ff6600"`, …).
    ///
    /// Default implementation returns empty maps — the renderer then falls back
    /// to its hard-coded default (dark_gray background, white text).
    /// Override this in your provider to expose your config file's colour settings.
    fn label_colors(&self) -> LabelColorMaps {
        LabelColorMaps::default()
    }

    /// Returns the estimated number of HTTP calls fired per `fetch_ticket` invocation.
    ///
    /// Used by the UI API-call counter to account for tracker requests alongside
    /// GitLab calls. The default is `1` (one round-trip per ticket fetch), which
    /// covers the vast majority of implementations. Override when your provider
    /// batches multiple requests per ticket (e.g. ticket + time-entries in one shot).
    fn estimate_calls_per_ticket(&self) -> usize {
        1
    }

    /// Fetches several tickets at once (the refresh cycle's path).
    ///
    /// Tickets that cannot be read are left out of the result (the caller keeps its
    /// cached copy). The default reads them one by one through [`fetch_ticket`];
    /// override it when the tracker can list many tickets per request, together with
    /// [`estimate_calls_for_tickets`].
    ///
    /// [`fetch_ticket`]: TrackerProvider::fetch_ticket
    /// [`estimate_calls_for_tickets`]: TrackerProvider::estimate_calls_for_tickets
    async fn fetch_tickets(
        &self,
        ticket_ids: &[String],
    ) -> Result<Vec<LinkedTicket>, TrackerError> {
        let mut tickets = Vec::with_capacity(ticket_ids.len());
        let mut first_error = None;
        for id in ticket_ids {
            match self.fetch_ticket(id).await {
                Ok(ticket) => tickets.push(ticket),
                Err(e) => {
                    first_error.get_or_insert(e);
                }
            }
        }
        match first_error {
            // Nothing could be read: report why instead of an empty success.
            Some(e) if tickets.is_empty() => Err(e),
            _ => Ok(tickets),
        }
    }

    /// HTTP calls [`fetch_tickets`](TrackerProvider::fetch_tickets) makes for
    /// `tickets` distinct tickets (UI request counter).
    fn estimate_calls_for_tickets(&self, tickets: usize) -> usize {
        tickets * self.estimate_calls_per_ticket()
    }

    /// Fetches the list of time-tracking activity categories available in the tracker.
    ///
    /// Called once at startup (or on first popup open) and cached in `App`.
    /// Default implementation returns an empty list (opt-in capability).
    async fn fetch_activities(&self) -> Result<Vec<Activity>, TrackerError> {
        Ok(vec![])
    }

    /// Fetches all time entries recorded on the given ticket.
    ///
    /// Displayed in the Tracker pane's TimeLog view. Default returns empty (opt-in).
    async fn fetch_time_entries(&self, _ticket_id: &str) -> Result<Vec<TimeEntry>, TrackerError> {
        Ok(vec![])
    }

    /// Submits a new time entry on the given ticket.
    ///
    /// Returns `Ok(())` on success, or a [`TrackerError`] describing the failure.
    /// Default returns `TrackerError::Unsupported` — opt-in capability.
    async fn log_time(
        &self,
        _ticket_id: &str,
        _entry: TimeEntryRequest,
    ) -> Result<(), TrackerError> {
        Err(TrackerError::Unsupported(
            "Time logging not supported by this tracker".into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ticket() -> LinkedTicket {
        LinkedTicket {
            schema_version: LINKED_TICKET_SCHEMA_VERSION,
            id: "1".into(),
            subject: "s".into(),
            status: "New".into(),
            url: String::new(),
            author: None,
            assignee: None,
            time_estimate: None,
            time_spent: None,
            time_remaining: None,
            tracker_type: None,
            priority: None,
            version: None,
            start_date: None,
            done_ratio: None,
        }
    }

    #[test]
    fn diff_reports_changed_fields_only() {
        let old = ticket();
        assert!(old.diff(&old.clone()).is_empty());
        let new = LinkedTicket {
            status: "Resolved".into(),
            assignee: Some("Bob".into()),
            done_ratio: Some(50),
            ..old.clone()
        };
        let changes: Vec<_> = old
            .diff(&new)
            .into_iter()
            .map(|c| (c.field, c.old, c.new))
            .collect();
        assert_eq!(
            changes,
            [
                ("status", "New".into(), "Resolved".into()),
                ("assignee", "Unassigned".into(), "Bob".into()),
                ("progress", "0%".into(), "50%".into()),
            ]
        );
    }

    /// A tracker that knows only its first reference, `#n`, and its URLs.
    struct Minimal;

    #[async_trait]
    impl TrackerProvider for Minimal {
        fn name(&self) -> &'static str {
            "Minimal"
        }
        fn detect_ticket_id(&self, title: &str, description: &str) -> Option<String> {
            [title, description].into_iter().find_map(|text| {
                let at = text.find('#')?;
                let id: String = text[at + 1..]
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect();
                (!id.is_empty()).then_some(id)
            })
        }
        async fn fetch_ticket(&self, id: &str) -> Result<LinkedTicket, TrackerError> {
            Err(TrackerError::NotFound(id.into()))
        }
        fn ticket_url(&self, id: &str) -> String {
            format!("https://tickets.test/issues/{id}")
        }
    }

    #[test]
    fn by_default_the_detected_ticket_is_the_only_reference() {
        let found = Minimal.find_ticket_references("fix: crash", "Argument #1 failed, refs #42");
        assert_eq!(
            found,
            [TicketReference {
                id: "1".into(),
                in_title: false,
                excerpt: String::new()
            }]
        );
        assert!(Minimal.find_ticket_references("#7 in the title", "")[0].in_title);
        assert!(Minimal.find_ticket_references("no ticket", "").is_empty());
    }

    #[test]
    fn a_typed_ticket_may_be_an_id_a_reference_or_its_link() {
        let parse = |input: &str| Minimal.parse_ticket_ref(input);
        assert_eq!(parse("4012").as_deref(), Some("4012"));
        assert_eq!(parse(" #4012 ").as_deref(), Some("4012"));
        assert_eq!(
            parse("https://tickets.test/issues/4012").as_deref(),
            Some("4012")
        );
        assert_eq!(parse("PROJ-42").as_deref(), Some("PROJ-42"));
        assert_eq!(parse(""), None);
        assert_eq!(parse("#"), None);
        assert_eq!(parse("two words"), None);
        assert_eq!(parse("https://elsewhere.test/issues/4012"), None);
    }
}
