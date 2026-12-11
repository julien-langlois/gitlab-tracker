//! The retro as Markdown, to paste in the team's notes.

use super::*;

/// The milestone's retro: its figures, the facts, what came back, the
/// longest waits.
pub(super) fn markdown(
    model: &Model,
    lines: &[Option<(bool, String)>; 2],
    team: &[Note],
) -> String {
    let mut out = String::new();
    let days = match (model.start, model.end) {
        (Some(s), Some(e)) => format!(
            " ({} → {})",
            crate::utils::day_text(s),
            crate::utils::day_text(e)
        ),
        _ => String::new(),
    };
    out.push_str(&format!(
        "## {}{days}\n\n",
        tf("Retro · {title}", &[("title", &model.title)])
    ));
    let time = |d: Option<f64>| d.map_or_else(|| "—".to_string(), board::duration_text);
    let versus = |i: usize| {
        lines[i]
            .as_ref()
            .map_or_else(String::new, |(_, text)| format!(" ({text})"))
    };
    out.push_str(&format!(
        "- **{}**: {}{}\n",
        tl("Delivered"),
        tn(model.merged as u64, "{n} MR merged", "{n} MRs merged"),
        model.tickets.map_or_else(String::new, |n| format!(
            ", {}",
            tn(n as u64, "{n} ticket", "{n} tickets")
        )),
    ));
    out.push_str(&format!(
        "- **{}**: {} · {} · {}\n",
        tl("Scope"),
        tn(model.scope as u64, "{n} MR", "{n} MRs"),
        tf(
            "{n} joined in its last {days} days",
            &[
                ("n", &model.late.to_string()),
                ("days", &model.late_days.to_string())
            ]
        ),
        tf("{n} moved out", &[("n", &model.moved_out.to_string())]),
    ));
    out.push_str(&format!(
        "- **{}**: {}{}\n",
        tl("First review (median)"),
        time(model.figures.first_review),
        versus(0)
    ));
    out.push_str(&format!(
        "- **{}**: {}{}\n",
        tl("Approved → merged (median)"),
        time(model.figures.to_merge),
        versus(1)
    ));
    out.push_str(&format!(
        "- **{}**: {} · {}\n",
        tl("Undone"),
        tn(model.undone.len() as u64, "{n} revert", "{n} reverts"),
        tn(model.hotfixes as u64, "{n} hotfix", "{n} hotfixes"),
    ));
    if !model.facts.is_empty() {
        out.push_str(&format!("\n### {}\n\n", tl("Worth discussing")));
        for fact in &model.facts {
            let sign = match fact.mark {
                Mark::Good => "✅",
                Mark::Watch => "⚠️",
                Mark::Bad => "❌",
                Mark::Plain => "•",
            };
            out.push_str(&format!("- {sign} {}\n", fact.text));
        }
    }
    if !model.back.is_empty() {
        out.push_str(&format!("\n### {}\n\n", tl("MRs that came back")));
        for b in &model.back {
            out.push_str(&format!("- !{} {} — {}\n", b.id, b.title, b.what));
        }
    }
    if !model.waits.is_empty() {
        out.push_str(&format!(
            "\n### {}\n\n",
            tl("Longest waits · from up for review")
        ));
        for w in &model.waits {
            out.push_str(&format!(
                "- !{} {} — {}: {}\n",
                w.id,
                w.title,
                stage_name(w.stage),
                board::duration_text(w.days)
            ));
        }
    }
    if !team.is_empty() {
        out.push_str(&format!("\n### {}\n", tl("Team notes")));
        for kind in Kind::ALL {
            let mut written = team.iter().filter(|n| n.kind == kind).peekable();
            if written.peek().is_none() {
                continue;
            }
            out.push_str(&format!("\n**{}**\n\n", kind.title()));
            for note in written {
                out.push_str(&format!("- {}\n", note.text));
            }
        }
    }
    out
}
