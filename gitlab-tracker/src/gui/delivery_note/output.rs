//! The note as text: Markdown to copy or save, and the same lines for the preview.

use super::*;

/// A line of the note, written once for both the Markdown and the preview.
#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    Title(String),
    /// Under the title: the project, the branch, the period, the counts.
    Sub(String),
    Heading(String),
    /// A ticket (or an MR without one): its id, subject, status, time spent.
    Item {
        id: String,
        url: String,
        text: String,
        status: Option<String>,
        time: Option<String>,
    },
    /// An MR under its ticket.
    Mr {
        id: String,
        url: String,
        text: String,
    },
    /// What a partly delivered ticket still lacks.
    Missing(String),
    Footer(String),
}

/// Time spent, in hours: "6.5 h", "45 min".
fn spent(ticket: &LinkedTicket) -> Option<String> {
    ticket
        .time_spent
        .filter(|s| *s > 0)
        .map(|s| crate::gui::ci::hours_text(f64::from(s)))
}

fn item(entry: &Entry, settings: &Settings) -> Line {
    match &entry.ticket {
        Some(t) => Line::Item {
            id: format!("#{}", t.id),
            url: t.url.clone(),
            text: t.subject.trim().to_string(),
            status: (!t.status.is_empty()).then(|| t.status.clone()),
            time: settings.time.then(|| spent(t)).flatten(),
        },
        None => {
            let mr = &entry.mrs[0];
            Line::Item {
                id: format!("!{}", mr.id),
                url: mr.url.clone(),
                text: mr.title.clone(),
                status: None,
                time: None,
            }
        }
    }
}

fn mrs(entry: &Entry, settings: &Settings, out: &mut Vec<Line>) {
    if !settings.mrs || entry.ticket.is_none() {
        return;
    }
    for mr in &entry.mrs {
        out.push(Line::Mr {
            id: format!("!{}", mr.id),
            url: mr.url.clone(),
            text: mr.title.clone(),
        });
    }
}

/// The note's lines, in order.
pub fn lines(note: &Note, settings: &Settings) -> Vec<Line> {
    let mut out = Vec::new();
    let place = note.environment.as_deref().unwrap_or(&note.branch);
    out.push(Line::Title(tf(
        "Delivery to {place} — {day}",
        &[
            ("place", place),
            (
                "day",
                &note
                    .until
                    .with_timezone(&chrono::Local)
                    .format("%Y-%m-%d")
                    .to_string(),
            ),
        ],
    )));
    let mut sub: Vec<String> = Vec::new();
    if !note.project.is_empty() {
        sub.push(note.project.clone());
    }
    sub.push(tf("branch {branch}", &[("branch", &note.branch)]));
    sub.push(since_text(note.since));
    sub.push(note.count_text());
    out.push(Line::Sub(sub.join(" · ")));
    if note.is_empty() {
        out.push(Line::Footer(
            tl("Nothing reached the branch over this period.").to_string(),
        ));
        return out;
    }
    for group in &note.groups {
        out.push(Line::Heading(group.title.clone()));
        for entry in &group.entries {
            out.push(item(entry, settings));
            mrs(entry, settings, &mut out);
        }
    }
    if !note.partial.is_empty() {
        out.push(Line::Heading(tf(
            "Delivered in part · {n}",
            &[("n", &note.partial.len().to_string())],
        )));
        for entry in &note.partial {
            out.push(item(entry, settings));
            mrs(entry, settings, &mut out);
            let ids: Vec<String> = entry.missing.iter().map(|m| format!("!{}", m.id)).collect();
            out.push(Line::Missing(tf(
                "{there} of {all} MRs there; not yet: {ids}",
                &[
                    ("there", &entry.mrs.len().to_string()),
                    ("all", &(entry.mrs.len() + entry.missing.len()).to_string()),
                    ("ids", &ids.join(", ")),
                ],
            )));
        }
    }
    out.push(Line::Footer(
        tl("Written by gitlab-tracker from GitLab and the ticket tracker; statuses as the tracker shows them.")
            .to_string(),
    ));
    out
}

fn md_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '\\' | '*' | '_' | '[' | ']' | '`' | '<' | '>') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn md_id(id: &str, url: &str, links: bool) -> String {
    if links && !url.is_empty() {
        format!("[{id}]({url})")
    } else {
        id.to_string()
    }
}

/// The note in Markdown.
pub fn markdown(note: &Note, settings: &Settings) -> String {
    let mut out = String::new();
    for line in lines(note, settings) {
        match line {
            Line::Title(t) => out.push_str(&format!("# {}\n\n", md_escape(&t))),
            Line::Sub(t) => out.push_str(&format!("{}\n", md_escape(&t))),
            Line::Heading(t) => out.push_str(&format!("\n## {}\n\n", md_escape(&t))),
            Line::Item {
                id,
                url,
                text,
                status,
                time,
            } => {
                let mut line = format!(
                    "- {} {}",
                    md_id(&id, &url, settings.links),
                    md_escape(&text)
                );
                if let Some(status) = status {
                    line.push_str(&format!(" — *{}*", md_escape(&status)));
                }
                if let Some(time) = time {
                    line.push_str(&format!(" · {time}"));
                }
                out.push_str(&line);
                out.push('\n');
            }
            Line::Mr { id, url, text } => out.push_str(&format!(
                "  - {} {}\n",
                md_id(&id, &url, settings.links),
                md_escape(&text)
            )),
            Line::Missing(t) => out.push_str(&format!("  - *{}*\n", md_escape(&t))),
            Line::Footer(t) => out.push_str(&format!("\n_{}_\n", md_escape(&t))),
        }
    }
    out
}
