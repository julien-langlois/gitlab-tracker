//! Desktop notifications (formerly the `gitlab-tracker-notify` crate).
//!
//! With the `notifications` feature (on by default), OS notifications are sent via
//! `notify-rust`. Build with `--no-default-features` for no-op functions and no
//! `notify-rust` (headless / CI environments).
//!
//! When the user clicks a notification, the MR URL is opened in the default browser,
//! or handed to the click handler the desktop window installs ([`on_click`]): the
//! window then shows the MR itself.
//!
//! The public functions never block: they only queue the notification. A single
//! background worker thread performs the (synchronous) D-Bus calls, so a slow or
//! hung notification daemon can no longer freeze the UI loop.

use crate::i18n::{tf, tl};

// ── Internal helper ───────────────────────────────────────────────────────────

/// A notification queued for the worker thread.
#[cfg_attr(any(test, not(feature = "notifications")), allow(dead_code))]
struct Toast {
    summary: String,
    body: String,
    icon: &'static str,
    action_label: &'static str,
    url: String,
}

/// What a click on a notification does with its URL, when not the browser.
type ClickHandler = Box<dyn Fn(&str) + Send + Sync>;

#[cfg_attr(not(feature = "notifications"), allow(dead_code))]
static CLICK_HANDLER: std::sync::OnceLock<ClickHandler> = std::sync::OnceLock::new();

/// Hands the URL of each clicked notification to `handler` instead of opening it
/// in the browser (the desktop window shows the MR itself). Set once.
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub fn on_click(handler: impl Fn(&str) + Send + Sync + 'static) {
    let _ = CLICK_HANDLER.set(Box::new(handler));
}

/// Maximum number of notifications waiting for a click at the same time. Each one
/// needs its own thread blocked in `wait_for_action` until the notification closes.
#[cfg(all(feature = "notifications", not(test)))]
const MAX_CLICK_WAITERS: usize = 8;

/// Queues `toast` for the notification worker, started on first use.
#[cfg(all(feature = "notifications", not(test)))]
fn send(toast: Toast) {
    use std::sync::{mpsc, OnceLock};

    static WORKER: OnceLock<Option<mpsc::Sender<Toast>>> = OnceLock::new();
    let worker = WORKER.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Toast>();
        std::thread::Builder::new()
            .name("notify".into())
            .spawn(move || {
                for toast in rx {
                    show(toast);
                }
            })
            .ok()
            .map(|_| tx)
    });
    if let Some(tx) = worker {
        let _ = tx.send(toast);
    }
}

#[cfg(all(not(feature = "notifications"), not(test)))]
#[inline(always)]
fn send(_toast: Toast) {}

#[cfg(test)]
thread_local! {
    /// The summaries of the toasts sent by this test thread.
    static SENT: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// In tests, a toast is only recorded: `cargo test` must never put a notification
/// on the developer's desktop.
#[cfg(test)]
fn send(toast: Toast) {
    SENT.with(|sent| sent.borrow_mut().push(toast.summary));
}

/// The summaries of the toasts this test thread sent since the last call.
#[cfg(test)]
pub(crate) fn take_sent() -> Vec<String> {
    SENT.with(|sent| std::mem::take(&mut *sent.borrow_mut()))
}

/// Shows `toast` (runs on the worker thread) and, if the user clicks it, opens its URL.
#[cfg(all(feature = "notifications", not(test)))]
fn show(toast: Toast) {
    use std::sync::atomic::{AtomicUsize, Ordering};

    static CLICK_WAITERS: AtomicUsize = AtomicUsize::new(0);

    let Ok(handle) = notify_rust::Notification::new()
        .summary(&toast.summary)
        .body(&toast.body)
        .icon(toast.icon)
        .action("default", toast.action_label)
        .show()
    else {
        return;
    };

    // ponytail: bounded waiter count; beyond it the notification still shows but a
    // click does nothing. A shared D-Bus signal listener would lift the limit.
    if CLICK_WAITERS.fetch_add(1, Ordering::Relaxed) >= MAX_CLICK_WAITERS {
        CLICK_WAITERS.fetch_sub(1, Ordering::Relaxed);
        return;
    }
    let url = toast.url;
    let spawned = std::thread::Builder::new()
        .name("notify-click".into())
        .spawn(move || {
            handle.wait_for_action(|action| {
                if action == "default" {
                    match CLICK_HANDLER.get() {
                        Some(handler) => handler(&url),
                        None => {
                            let _ = open::that(&url);
                        }
                    }
                }
            });
            CLICK_WAITERS.fetch_sub(1, Ordering::Relaxed);
        });
    if spawned.is_err() {
        CLICK_WAITERS.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Queues a "field changed" notification: `<title>\n<old> → <new>`.
fn changed(summary: String, title: &str, old: &str, new: &str, icon: &'static str, url: &str) {
    send(Toast {
        summary,
        body: format!("{title}\n{old} → {new}"),
        icon,
        action_label: tl("Open MR"),
        url: url.to_owned(),
    });
}

// ── MR notification events ───────────────────────────────────────────────────

/// Notify that an MR has appeared on a branch it was not previously seen on.
pub fn mr_on_new_branch(mr_id: &str, title: &str, branch: &str, web_url: &str) {
    send(Toast {
        summary: "GitLab MR Tracker".to_string(),
        body: tf(
            "MR !{id} ({title}) is now present on branch '{branch}'!",
            &[("id", mr_id), ("title", title), ("branch", branch)],
        ),
        icon: "dialog-information",
        action_label: tl("Open MR"),
        url: web_url.to_owned(),
    });
}

/// Notify that an MR reached a tracked branch under other SHAs; `how` is
/// "merged", "cherry-picked" or "copied" (see `BranchPresence`).
pub fn mr_copied_to_branch(mr_id: &str, title: &str, branch: &str, how: &str, web_url: &str) {
    send(Toast {
        summary: "GitLab MR Tracker".to_string(),
        body: tf(
            "MR !{id} ({title}) was {how} to branch '{branch}' 🍒",
            &[
                ("id", mr_id),
                ("title", title),
                ("how", tl(how)),
                ("branch", branch),
            ],
        ),
        icon: "dialog-information",
        action_label: tl("Open MR"),
        url: web_url.to_owned(),
    });
}

/// Remind that an MR has been waiting `hours` for my review.
pub fn review_waiting(mr_id: &str, title: &str, hours: i64, web_url: &str) {
    send(Toast {
        summary: tf("MR !{id} waits for your review", &[("id", mr_id)]),
        body: format!(
            "{title}\n{}",
            tf("Requested {n} h ago", &[("n", &hours.to_string())])
        ),
        icon: "dialog-information",
        action_label: tl("Open MR"),
        url: web_url.to_owned(),
    });
}

/// Notify that the author pushed to an MR after my last review activity.
pub fn review_new_push(mr_id: &str, title: &str, web_url: &str) {
    send(Toast {
        summary: tf("MR !{id}: new commits since your review", &[("id", mr_id)]),
        body: title.to_owned(),
        icon: "dialog-information",
        action_label: tl("Open MR"),
        url: web_url.to_owned(),
    });
}

/// Notify that an MR's `updated_at` field has changed (i.e. the MR was modified).
pub fn mr_updated(mr_id: &str, title: &str, updated_at: Option<&str>, web_url: &str) {
    send(Toast {
        summary: tf("MR !{id} updated", &[("id", mr_id)]),
        body: format!("{title}\n{}", updated_at.unwrap_or(tl("unknown date"))),
        icon: "dialog-information",
        action_label: tl("Open MR"),
        url: web_url.to_owned(),
    });
}

/// Notify that an MR's mergeability status has changed.
pub fn mr_mergeability_changed(mr_id: &str, title: &str, old: &str, new: &str, web_url: &str) {
    let summary = tf("MR !{id} — mergeability changed", &[("id", mr_id)]);
    changed(summary, title, tl(old), tl(new), "dialog-warning", web_url);
}

/// Notify that an MR's review complexity category has changed (e.g. EASY → COMPLEX).
///
/// Fires when the computed difficulty score crosses a category boundary during a refresh.
/// `old` and `new` are human-readable labels matching the UI badges (e.g. `"🟢 EASY"`,
/// `"🟡 MEDIUM"`, `"🔴 COMPLEX"`).
pub fn mr_complexity_changed(mr_id: &str, title: &str, old: &str, new: &str, web_url: &str) {
    let summary = tf("MR !{id} — complexity changed", &[("id", mr_id)]);
    changed(summary, title, tl(old), tl(new), "dialog-warning", web_url);
}

/// Notify that an MR's milestone has changed.
pub fn mr_milestone_changed(mr_id: &str, title: &str, old: &str, new: &str, web_url: &str) {
    let summary = tf("MR !{id} — milestone changed", &[("id", mr_id)]);
    changed(summary, title, old, new, "dialog-information", web_url);
}

// ── Tracker ticket notification events ───────────────────────────────────────

/// Notify that a tracked field on a linked tracker ticket has changed.
///
/// This is a **single generic entry point** for all ticket field changes.
/// The `field` parameter is a human-readable label (e.g. `"priority"`, `"status"`),
/// sourced from `gitlab_tracker_core::TicketChange::field`.
///
/// Using one function instead of per-field functions means that adding a new tracked
/// field in `core` (e.g. `Sprint`) requires **zero changes** to this crate.
///
/// # Icon selection
/// Priority changes use `"dialog-warning"` (yellow); all others use `"dialog-information"`.
pub fn ticket_field_changed(
    ticket_id: &str,
    mr_title: &str,
    field: &str,
    old: &str,
    new: &str,
    ticket_url: &str,
) {
    let icon = if field == "priority" {
        "dialog-warning"
    } else {
        "dialog-information"
    };
    send(Toast {
        summary: tf(
            "Ticket #{id} — {field} changed",
            &[("id", ticket_id), ("field", tl(field))],
        ),
        body: format!("{mr_title}\n{old} → {new}"),
        icon,
        action_label: tl("Open ticket"),
        url: ticket_url.to_owned(),
    });
}

/// Notify that a linked tracker ticket was automatically transitioned by the app.
pub fn ticket_status_transitioned(
    ticket_id: &str,
    mr_title: &str,
    old_status: &str,
    new_status: &str,
    ticket_url: &str,
) {
    send(Toast {
        summary: tf("Ticket #{id} — status transitioned", &[("id", ticket_id)]),
        body: format!("{mr_title}\n{old_status} → {new_status}"),
        icon: "dialog-information",
        action_label: tl("Open ticket"),
        url: ticket_url.to_owned(),
    });
}
