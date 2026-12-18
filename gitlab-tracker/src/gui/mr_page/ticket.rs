//! The MR page's ticket tile, and its picker: the ticket detected in the MR may
//! be the wrong one (a `#1` in a stack trace, another tracker's issue number),
//! so the user picks the right one, or none. The choice is the app's
//! (`app/ticket_choice.rs`), kept on this machine.

use super::*;
use crate::app::{TicketLookup, TicketPick};
use crate::gui::tip::Stat;
use bevel_widgets::kit::paint::Crisp as _;
use gitlab_tracker_core::{LinkedTicket, TicketReference};

/// The ticket picker, open in the tile of one MR.
#[derive(Debug, Clone)]
pub struct TicketEditor {
    pub mr_id: String,
    /// The option ticked: an index in the references, then "No ticket", then
    /// "Another ticket".
    selected: usize,
    /// What is typed in "Another ticket".
    other: String,
    /// When `other` last changed: it is looked up once typing pauses.
    typed_at: Option<f64>,
    /// The editor's height on the last frame: the row of tiles grows to it.
    pub height: f32,
}

/// Typing pauses this long before the typed ticket is looked up, in seconds.
const LOOKUP_PAUSE: f64 = 0.5;

impl TicketEditor {
    /// The picker for `mr`, on what is chosen now.
    fn open(app: &App, mr: &TrackedMr) -> Self {
        let options = app.ticket_options(mr);
        let selected = app.ticket_option_now(mr, &options);
        let other = match app.ticket_choice(&mr.id).and_then(|c| c.ticket.clone()) {
            Some(id) if selected > options.len() => id,
            _ => String::new(),
        };
        Self {
            mr_id: mr.id.clone(),
            selected,
            other,
            typed_at: None,
            height: 0.0,
        }
    }
}

/// The ticket tile: the linked ticket, the one the MR names that the tracker
/// lacks, or none; with the picker when it is open. Returns the action asked for.
pub(super) fn ticket(g: &mut GuiApp, ui: &mut Ui, mr: &TrackedMr) -> Option<Action> {
    let references = g.app.ticket_options(mr);
    if g.ticket_editor.as_ref().is_some_and(|e| e.mr_id == mr.id) {
        return editor(g, ui, mr, &references);
    }
    let theme = g.theme;
    let row = tile_title(ui, &theme, tl("Ticket"));
    let chosen = g.app.ticket_choice(&mr.id).cloned();
    let references = &references;
    let mut open = false;
    if g.app.tracker.is_some() {
        let mut right = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("ticket_change")
                .max_rect(row)
                .layout(Layout::right_to_left(Align::Center)),
        );
        right.spacing_mut().item_spacing.x = 6.0;
        open = super::super::widgets::ghost_button(&mut right, tl("Change"))
            .tip(tl("Pick the ticket of this MR"))
            .clicked();
        if let Some(tip) = chosen_tip(&g.app, mr, &theme) {
            right
                .add(bevel_widgets::kit::Badge::new(
                    tl("Chosen by hand"),
                    theme.tones.gray,
                ))
                .rich(tip);
        }
    }
    let mut pick = None;
    match (
        &mr.linked_ticket,
        chosen.as_ref().map(|c| c.ticket.is_none()),
    ) {
        (_, Some(true)) => {
            ui.label(muted(&theme, tl("No ticket for this MR, chosen by hand.")));
            ui.add_space(8.0);
            if super::super::widgets::ghost_button(ui, tl("Back to the detected ticket")).clicked()
            {
                pick = Some(Action::SetTicket {
                    mr_id: mr.id.clone(),
                    pick: TicketPick::Detected,
                });
            }
        }
        (Some(ticket), _) => pick = linked(g, ui, ticket),
        (None, _) => match g.app.ticket_ref(mr) {
            Some(id) => {
                let found = references.iter().find(|r| r.id == id);
                pick = missing(g, ui, mr, &id, found, &mut open);
            }
            None => {
                ui.label(muted(
                    &theme,
                    tl("No ticket linked: name it in the MR's title or description, e.g. #1234."),
                ));
            }
        },
    }
    if open {
        return Some(open_picker(g, mr));
    }
    pick
}

/// What a ticket chosen by hand says on hover (here and in the MR table):
/// when, and what detection would give instead. `None` without a choice.
pub(in crate::gui) fn chosen_tip(
    app: &App,
    mr: &TrackedMr,
    theme: &bevel_theme::Theme,
) -> Option<Tip> {
    let choice = app.ticket_choice(&mr.id)?;
    let detected = app.detected_ticket(mr);
    let mut tip = Tip::new()
        .title(tl("Chosen by hand"))
        .subtitle(crate::utils::format_relative_date(&choice.chosen_at))
        .stat(Stat::new(
            tl("Detection would give"),
            detected.map_or_else(|| tl("No ticket").to_string(), |id| format!("#{id}")),
        ))
        .note(tf(
            "Kept on this computer: GitLab and {tracker} are not changed.",
            &[("tracker", &choice.tracker)],
        ));
    if choice.ticket.is_none() {
        tip = tip.chip(tl("No ticket"), theme.tones.gray);
    }
    Some(tip)
}

/// Why the tracker cannot give ticket `id`, and the way out.
pub(in crate::gui) fn why_unreadable(tracker: &str, id: &str, no_access: bool) -> String {
    if no_access {
        tf(
            "#{id} exists, but your {tracker} key may not read it: ask for access to its project, or pick another ticket.",
            &[("tracker", tracker), ("id", id)],
        )
    } else {
        tf(
            "{tracker} has no ticket #{id}.",
            &[("tracker", tracker), ("id", id)],
        )
    }
}

/// The badge of a ticket the tracker cannot give: its words and tone.
pub(in crate::gui) fn unreadable_badge(
    no_access: bool,
    theme: &bevel_theme::Theme,
) -> (&'static str, bevel_theme::Tone) {
    if no_access {
        (tl("No access"), theme.tones.amber)
    } else {
        (tl("Not found"), theme.tones.red)
    }
}

/// What that badge says on hover (MR table): the cause, where the MR names the
/// ticket, and how to change it.
pub(in crate::gui) fn trouble_tip(
    tracker: &str,
    trouble: &crate::app::TicketTrouble,
    theme: &bevel_theme::Theme,
) -> Tip {
    let (label, tone) = unreadable_badge(trouble.no_access, theme);
    let mut tip = Tip::new()
        .title(format!("#{}", trouble.ticket))
        .chip(label, tone)
        .text(why_unreadable(tracker, &trouble.ticket, trouble.no_access));
    if !trouble.reference.excerpt.is_empty() {
        tip = tip
            .note(if trouble.reference.in_title {
                tl("Found in the title")
            } else {
                tl("Found in the description")
            })
            .mono(&trouble.reference.excerpt);
    }
    tip.hint(tl("#: change the ticket of this MR"))
}

/// Opens the picker on `mr`'s tile; the action asks the tracker for its choices.
pub fn open_picker(g: &mut GuiApp, mr: &TrackedMr) -> Action {
    let mut ids: Vec<String> = g.app.ticket_options(mr).into_iter().map(|r| r.id).collect();
    ids.extend(g.app.ticket_choice(&mr.id).and_then(|c| c.ticket.clone()));
    g.ticket_editor = Some(TicketEditor::open(&g.app, mr));
    Action::LookUpTickets(ids)
}

/// The ticket the MR names, while the tracker is asked or when it has no such
/// ticket: where it was found, and the way out.
fn missing(
    g: &GuiApp,
    ui: &mut Ui,
    mr: &TrackedMr,
    id: &str,
    found: Option<&TicketReference>,
    open: &mut bool,
) -> Option<Action> {
    let theme = g.theme;
    let tracker = g.app.tracker.as_ref().map_or("", |t| t.name());
    let lookup = g.app.ticket_lookup(id);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(
            RichText::new(format!("#{id}"))
                .color(theme.palette.accent)
                .font(fonts::medium(theme.text_size)),
        );
        match lookup {
            Some(TicketLookup::Missing) => {
                ui.add(bevel_widgets::kit::Badge::new(
                    tl("Not found"),
                    theme.tones.red,
                ));
            }
            Some(TicketLookup::NoAccess) => {
                ui.add(bevel_widgets::kit::Badge::new(
                    tl("No access"),
                    theme.tones.amber,
                ));
            }
            Some(TicketLookup::Failed(error)) => {
                ui.add(bevel_widgets::kit::Badge::new(
                    tl("Not read"),
                    theme.tones.amber,
                ))
                .tip(error);
            }
            _ => {
                spinner(ui, 12.0, theme.palette.accent);
            }
        }
    });
    let mut pick = None;
    if !lookup.is_some_and(TicketLookup::unreadable) {
        if lookup.is_none() {
            pick = Some(Action::LookUpTickets(vec![id.to_string()]));
        }
        return pick;
    }
    ui.add_space(4.0);
    let no_access = matches!(lookup, Some(TicketLookup::NoAccess));
    ui.label(muted(&theme, why_unreadable(tracker, id, no_access)));
    if let Some(found) = found.filter(|f| f.id == id && !f.excerpt.is_empty()) {
        ui.add_space(4.0);
        let place = if found.in_title {
            tl("Found in the title")
        } else {
            tl("Found in the description")
        };
        ui.add(
            egui::Label::new(mono(&found.excerpt, theme.text_size - 2.0))
                .truncate()
                .show_tooltip_when_elided(false),
        )
        .rich(Tip::new().title(place).mono(&found.excerpt));
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        *open |= button(ui, &theme, None, tl("Change ticket…"), true).clicked();
        if button(ui, &theme, None, tl("Not a ticket"), false)
            .tip(tl("This MR has no ticket"))
            .clicked()
        {
            pick = Some(Action::SetTicket {
                mr_id: mr.id.clone(),
                pick: TicketPick::NoTicket,
            });
        }
    });
    pick
}

/// The picker open on `mr`, wherever it is drawn (the MR page's tile, the
/// Tracker page's "Tickets to check").
pub(in crate::gui) fn picker(g: &mut GuiApp, ui: &mut Ui, mr: &TrackedMr) -> Option<Action> {
    let references = g.app.ticket_options(mr);
    editor(g, ui, mr, &references)
}

/// The picker: the references found in the MR, no ticket, or another one typed;
/// what it picks replaces the detected ticket.
fn editor(
    g: &mut GuiApp,
    ui: &mut Ui,
    mr: &TrackedMr,
    references: &[TicketReference],
) -> Option<Action> {
    let theme = g.theme;
    let top = ui.cursor().min.y;
    let tracker = g.app.tracker.as_ref().map_or("", |t| t.name()).to_string();
    let refs = references;
    let mut editor = g.ticket_editor.take()?;
    let row = tile_title(ui, &theme, tl("Ticket · change"));
    ui.new_child(
        egui::UiBuilder::new()
            .id_salt("ticket_editor_tracker")
            .max_rect(row)
            .layout(Layout::right_to_left(Align::Center)),
    )
    .label(muted(&theme, &tracker));

    // Each reference with what the tracker says of it, then no ticket, then
    // another one.
    let labels: Vec<String> = refs
        .iter()
        .map(|r| match g.app.ticket_lookup(&r.id) {
            Some(TicketLookup::Found(t)) => format!("#{} {}", r.id, t.subject),
            Some(TicketLookup::Missing) => tf("#{id} · not found", &[("id", &r.id)]),
            Some(TicketLookup::NoAccess) => tf("#{id} · no access", &[("id", &r.id)]),
            _ => format!("#{}", r.id),
        })
        .chain([
            tl("No ticket for this MR").to_string(),
            tl("Another ticket").to_string(),
        ])
        .collect();
    let details: Vec<String> = refs
        .iter()
        .map(|r| {
            let place = if r.in_title {
                tl("Found in the title")
            } else {
                tl("Found in the description")
            };
            let status = match g.app.ticket_lookup(&r.id) {
                Some(TicketLookup::Found(t)) => format!(" · {}", t.status),
                _ => String::new(),
            };
            if r.excerpt.is_empty() {
                format!("{place}{status}")
            } else {
                format!("{place} · {}{status}", r.excerpt)
            }
        })
        .chain([
            tl("The MR names a number that is not a ticket.").to_string(),
            tf(
                "Its number or its link on {tracker}.",
                &[("tracker", &tracker)],
            ),
        ])
        .collect();
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    let details: Vec<&str> = details.iter().map(String::as_str).collect();
    if !refs.is_empty() {
        ui.label(muted(&theme, tl("Found in this MR")).size(theme.text_size - 1.5));
        ui.add_space(4.0);
    }
    ui.add(
        bevel_widgets::kit::RadioGroup::new(&mut editor.selected, &labels)
            .details(&details)
            .cards()
            .name(tl("Ticket of this MR"))
            .id_salt("ticket_pick"),
    );

    // Another ticket: looked up once typing pauses.
    let other_index = refs.len() + 1;
    ui.add_space(6.0);
    let field = bevel_widgets::kit::Field::new(&mut editor.other)
        .hint(tl("Number or link, e.g. 4012"))
        .id_salt("ticket_other")
        .show(ui);
    let now = ui.input(|i| i.time);
    if field.changed() {
        editor.selected = other_index;
        editor.typed_at = Some(now);
    }
    if field.gained_focus() {
        editor.selected = other_index;
    }
    let typed = g
        .app
        .tracker
        .as_ref()
        .and_then(|t| t.parse_ticket_ref(&editor.other));
    let mut pick = None;
    if let (Some(at), Some(id)) = (editor.typed_at, &typed) {
        if now - at >= LOOKUP_PAUSE {
            editor.typed_at = None;
            pick = Some(Action::LookUpTickets(vec![id.clone()]));
        } else {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(LOOKUP_PAUSE));
        }
    }
    let typed_state = typed.as_deref().map(|id| (id, g.app.ticket_lookup(id)));
    let line = match (&typed_state, editor.other.trim().is_empty()) {
        (_, true) => tf(
            "Checked on {tracker} before it is saved.",
            &[("tracker", &tracker)],
        ),
        (None, false) => tf(
            "Not a ticket number or a {tracker} link.",
            &[("tracker", &tracker)],
        ),
        (Some((id, Some(TicketLookup::Found(t)))), _) => {
            format!("#{id} {} · {}", t.subject, t.status)
        }
        (Some((id, Some(TicketLookup::Missing))), _) => tf(
            "{tracker} has no ticket #{id}.",
            &[("tracker", &tracker), ("id", id)],
        ),
        (Some((id, Some(TicketLookup::NoAccess))), _) => tf(
            "Your {tracker} key may not read #{id}.",
            &[("tracker", &tracker), ("id", id)],
        ),
        (Some((_, Some(TicketLookup::Failed(error)))), _) => error.clone(),
        (Some((id, _)), _) => tf("Reading #{id}…", &[("id", id)]),
    };
    ui.add_space(2.0);
    ui.add(
        egui::Label::new(muted(&theme, line).size(theme.text_size - 1.5))
            .truncate()
            .show_tooltip_when_elided(false),
    );

    // What "Use" saves: only a ticket the tracker has, or no ticket.
    let picked = g
        .app
        .usable_pick(mr, refs, editor.selected, &editor.other)
        .map(|pick| {
            let what = match editor.selected {
                i if i < refs.len() => format!("#{}", refs[i].id),
                i if i == refs.len() => tl("no ticket").to_string(),
                _ => typed
                    .as_deref()
                    .map(|id| format!("#{id}"))
                    .unwrap_or_default(),
            };
            (pick, what)
        });
    ui.add_space(8.0);
    let line = ui.available_rect_before_wrap();
    ui.painter()
        .hairline_h(line.x_range(), line.top(), theme.palette.border);
    ui.add_space(6.0);
    ui.label(
        muted(
            &theme,
            tf(
                "Kept on this computer: GitLab and {tracker} are not changed.",
                &[("tracker", &tracker)],
            ),
        )
        .size(theme.text_size - 1.5),
    );
    ui.add_space(8.0);
    let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
    let mut close = escape;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let label = match &picked {
            Some((_, what)) => tf("Use {what}", &[("what", what)]),
            None => tl("Use").to_string(),
        };
        ui.add_enabled_ui(picked.is_some(), |ui| {
            if button(ui, &theme, None, &label, true).clicked() {
                if let Some((choice, _)) = picked.clone() {
                    pick = Some(Action::SetTicket {
                        mr_id: mr.id.clone(),
                        pick: choice,
                    });
                    close = true;
                }
            }
        });
        close |= button(ui, &theme, None, tl("Cancel"), false).clicked();
    });
    editor.height = ui.cursor().min.y - top;
    if !close {
        g.ticket_editor = Some(editor);
    }
    pick
}

/// The linked ticket in short: status, time spent against the estimate, and its
/// actions. Returns the action asked for.
fn linked(g: &GuiApp, ui: &mut Ui, ticket: &LinkedTicket) -> Option<Action> {
    let theme = g.theme;
    let mut pick = None;
    // The status on the right; the subject takes what is left.
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add(bevel_widgets::kit::Badge::new(
                &ticket.status,
                tones::ticket_status(&ticket.status, &theme.tones),
            ));
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let id = ui
                    .add(
                        egui::Label::new(
                            RichText::new(format!("#{}", ticket.id))
                                .color(theme.palette.accent)
                                .font(fonts::medium(theme.text_size)),
                        )
                        .sense(Sense::click()),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .tip(tl("Open the ticket"));
                if id.clicked() {
                    pick = Some(Action::OpenSelectedTicket);
                }
                ui.add(
                    egui::Label::new(
                        RichText::new(&ticket.subject).font(fonts::medium(theme.text_size)),
                    )
                    .truncate()
                    .show_tooltip_when_elided(false),
                )
                .rich(Tip::new().ticket(&ticket.id, &ticket.subject).chip(
                    &ticket.status,
                    tones::ticket_status(&ticket.status, &theme.tones),
                ));
            });
        });
    });
    ui.add_space(6.0);
    // The bar as the inspector's card fills it (the done ratio first), the time
    // below it.
    let (fraction, over) = inspector::progress(ticket);
    if let Some(fraction) = fraction {
        let color = if over {
            theme.tones.red.fg
        } else {
            theme.palette.accent
        };
        super::super::widgets::bar(ui, &theme, fraction, color, 6.0);
        ui.add_space(3.0);
    }
    match (ticket.time_spent, ticket.time_estimate) {
        (spent, Some(estimate)) if estimate > 0 => {
            let spent = spent.unwrap_or(0);
            ui.label(
                muted(
                    &theme,
                    tf(
                        "{spent} spent of {estimate}",
                        &[
                            ("spent", &inspector::duration(spent)),
                            ("estimate", &inspector::duration(estimate)),
                        ],
                    ),
                )
                .size(theme.text_size - 1.5),
            );
        }
        (Some(spent), _) => {
            ui.label(
                muted(
                    &theme,
                    tf(
                        "{spent} spent, no estimate",
                        &[("spent", &inspector::duration(spent))],
                    ),
                )
                .size(theme.text_size - 1.5),
            );
        }
        _ => {
            ui.label(muted(&theme, tl("No time logged yet")).size(theme.text_size - 1.5));
        }
    }
    if g.app.tracker.is_some() {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if button(ui, &theme, Some(Icon::Clock), tl("Log time…"), true)
                .tip(tl("Log time on this ticket (L)"))
                .clicked()
            {
                pick = Some(Action::OpenLogTime);
            }
            if button(
                ui,
                &theme,
                Some(Icon::ExternalLink),
                tl("Open ticket"),
                false,
            )
            .rich(Tip::plain(tl("Open the ticket in the browser (T)")).mono(&ticket.url))
            .clicked()
            {
                pick = Some(Action::OpenSelectedTicket);
            }
        });
    }
    pick
}
