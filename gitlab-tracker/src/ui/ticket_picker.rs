//! The terminal's ticket picker: the selected MR's ticket, chosen by hand. The
//! rows are the references found in the MR (with what the tracker says of each),
//! "No ticket for this MR", then "Another ticket", where typing goes. The choice
//! is the app's (`app/ticket_choice.rs`), kept on this machine.

use ratatui::{
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph},
    Frame,
};

use super::centered_popup;
use crate::app::{App, TicketLookup};

/// Width of the popup, in columns; longer lines are cut, never wrapped (the
/// popup's height is its number of lines).
const WIDTH: u16 = 80;

/// Draws the picker over `area`, when it is open on an MR still tracked.
pub fn render(f: &mut Frame, app: &App, area: Rect) {
    let Some(text) = lines(app) else {
        return;
    };
    let height = u16::try_from(text.len() + 2).unwrap_or(u16::MAX);
    let popup = centered_popup(area, WIDTH, height);
    f.render_widget(Clear, popup);
    let tracker = app.tracker.as_ref().map_or("", |t| t.name());
    let iid = app.ticket_picker.as_ref().map_or("", |p| p.mr_id.as_str());
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Cyan))
        .title(format!(" Ticket of !{iid} · {tracker} "));
    f.render_widget(Paragraph::new(text).block(block), popup);
}

/// The picker's lines: a header, a row per choice, what "Another ticket" reads
/// as, and where the choice is kept.
fn lines(app: &App) -> Option<Vec<Line<'static>>> {
    let picker = app.ticket_picker.as_ref()?;
    let mr = app.mrs.iter().find(|mr| mr.id == picker.mr_id)?;
    let tracker = app.tracker.as_ref()?;
    let options = app.ticket_options(mr);
    let muted = Style::default().fg(Color::DarkGray);
    let row = |index: usize, label: String, detail: String| -> Vec<Line<'static>> {
        let on = picker.cursor == index;
        let marker = if on { " ▸ " } else { "   " };
        let style = if on {
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(crate::ui::theme::fg())
        };
        let mut lines = vec![Line::from(Span::styled(format!("{marker}{label}"), style))];
        if !detail.is_empty() {
            lines.push(Line::from(Span::styled(format!("     {detail}"), muted)));
        }
        lines
    };

    let mut text = Vec::new();
    if !options.is_empty() {
        text.push(Line::from(Span::styled(" Found in this MR", muted)));
    }
    for (index, reference) in options.iter().enumerate() {
        let (label, status) = match app.ticket_lookup(&reference.id) {
            Some(TicketLookup::Found(t)) => (
                format!("#{} {}", reference.id, t.subject),
                format!("{} · ", t.status),
            ),
            Some(TicketLookup::Missing) => {
                (format!("#{} · not found", reference.id), String::new())
            }
            Some(TicketLookup::NoAccess) => {
                (format!("#{} · no access", reference.id), String::new())
            }
            Some(TicketLookup::Loading) => (format!("#{} …", reference.id), String::new()),
            _ => (format!("#{}", reference.id), String::new()),
        };
        let place = if reference.in_title {
            "title"
        } else {
            "description"
        };
        text.extend(row(
            index,
            label,
            format!("{status}{place}: {}", reference.excerpt),
        ));
    }
    text.extend(row(
        options.len(),
        "No ticket for this MR".into(),
        "The MR names a number that is not a ticket.".into(),
    ));
    let typing = picker.cursor == options.len() + 1;
    let field = if picker.other.is_empty() && !typing {
        "number or link".to_string()
    } else {
        format!("{}{}", picker.other, if typing { "▏" } else { "" })
    };
    text.extend(row(
        options.len() + 1,
        format!("Another ticket: {field}"),
        String::new(),
    ));
    let reading = match tracker.parse_ticket_ref(&picker.other) {
        _ if picker.other.trim().is_empty() => {
            format!("Checked on {} before it is saved.", tracker.name())
        }
        None => format!("Not a ticket number or a {} link.", tracker.name()),
        Some(id) => match app.ticket_lookup(&id) {
            Some(TicketLookup::Found(t)) => format!("#{id} {} · {}", t.subject, t.status),
            Some(TicketLookup::Missing) => format!("{} has no ticket #{id}.", tracker.name()),
            Some(TicketLookup::NoAccess) => {
                format!("Your {} key may not read #{id}.", tracker.name())
            }
            Some(TicketLookup::Failed(error)) => error.clone(),
            Some(TicketLookup::Loading) => format!("Reading #{id}…"),
            None => "[Enter]: check it".to_string(),
        },
    };
    text.push(Line::from(Span::styled(format!("     {reading}"), muted)));
    text.push(Line::from(""));
    let usable = app
        .usable_pick(mr, &options, picker.cursor, &picker.other)
        .is_some();
    text.push(Line::from(vec![
        Span::styled(
            format!(
                " Kept on this computer: GitLab and {} are not changed.",
                tracker.name()
            ),
            muted,
        ),
        Span::styled(
            if usable { "  [Enter]: use" } else { "" },
            Style::default().fg(Color::Cyan),
        ),
    ]));
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The picker lists the MR's references, no ticket and another ticket, the
    /// cursor on what the MR is linked to; a closed picker draws nothing.
    #[tokio::test]
    async fn the_picker_lists_the_references_then_no_ticket_and_another() {
        let mut app = crate::demo::demo_app(crate::config::AppConfig::default()).await;
        assert!(lines(&app).is_none());
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        app.open_ticket_picker("206", &tx);
        let text: Vec<String> = lines(&app)
            .expect("open")
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
            .collect();
        let at = |needle: &str| text.iter().position(|l| l.contains(needle));
        let chosen = at("#4290").expect("the reference chosen");
        assert!(text[chosen].starts_with(" ▸ "), "{text:#?}");
        assert!(at("#7").is_some_and(|i| i < chosen));
        assert!(at("No ticket for this MR").is_some_and(|i| i > chosen));
        assert!(at("Another ticket").is_some());
        assert!(at("Kept on this computer").is_some());
    }

    /// `#` opens the picker on the selected MR; ↓ to "No ticket for this MR",
    /// Enter saves it and closes; Esc closes without a change.
    #[tokio::test]
    async fn the_keyboard_picks_no_ticket_and_esc_leaves_it_be() {
        use crate::app::InputMode;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        let mut app = crate::demo::demo_app(crate::config::AppConfig::default()).await;
        let index = app
            .visible_mrs()
            .position(|mr| mr.id == "206")
            .expect("in the list");
        app.table_state.select(Some(index));
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let semaphore = std::sync::Arc::new(tokio::sync::Semaphore::new(1));
        let mut branches = std::collections::HashMap::new();
        let mut press = |app: &mut App, code: KeyCode| {
            let key = KeyEvent::new(code, KeyModifiers::NONE);
            futures::executor::block_on(crate::events::handle_key_event(
                key,
                app,
                &semaphore,
                &tx,
                &mut branches,
            ))
        };
        press(&mut app, KeyCode::Char('#'));
        assert_eq!(app.input_mode, InputMode::TicketPicker);
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.input_mode, InputMode::Normal);
        assert_eq!(
            app.ticket_choice("206").and_then(|c| c.ticket.as_deref()),
            Some("4290"),
            "Esc changes nothing"
        );

        press(&mut app, KeyCode::Char('#'));
        // From #4290 (the second reference) down to "No ticket for this MR".
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.input_mode, InputMode::Normal);
        let choice = app.ticket_choice("206").expect("a choice");
        assert_eq!(choice.ticket, None);
    }
}
