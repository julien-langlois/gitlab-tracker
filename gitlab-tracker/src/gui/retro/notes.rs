//! The team notes of a milestone: what to keep, change and try, written
//! during the retrospective. Kept in `tracker.db` on this machine, by project
//! and milestone (the demo's in memory), and in the Markdown copy.

use super::*;
use std::collections::HashMap;

/// A note's column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Keep,
    Change,
    Try,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Keep, Kind::Change, Kind::Try];

    /// Its key in `tracker.db`.
    pub fn key(self) -> &'static str {
        match self {
            Kind::Keep => "keep",
            Kind::Change => "change",
            Kind::Try => "try",
        }
    }

    fn of(key: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.key() == key)
    }

    /// Its column's title.
    pub fn title(self) -> &'static str {
        match self {
            Kind::Keep => tl("Keep"),
            Kind::Change => tl("Change"),
            Kind::Try => tl("Try"),
        }
    }

    /// Its column's tone.
    pub fn tone(self, theme: &Theme) -> bevel_theme::Tone {
        match self {
            Kind::Keep => theme.tones.green,
            Kind::Change => theme.tones.amber,
            Kind::Try => theme.tones.blue,
        }
    }
}

/// A team note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub id: i64,
    pub kind: Kind,
    pub text: String,
}

/// A note being written: a new one in `kind` (`id` none) or one edited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Editing {
    pub milestone: String,
    pub id: Option<i64>,
    pub kind: Kind,
    pub text: String,
}

/// The notes read, by (GitLab URL, project, milestone), and the one written.
#[derive(Default)]
pub struct Notes {
    read: HashMap<(String, String, String), Fetch<Vec<Note>>>,
    pub editing: Option<Editing>,
    /// The demo's next id (its notes stay in memory).
    next_demo: i64,
}

fn key(app: &App, milestone: &str) -> (String, String, String) {
    (
        app.base_url.clone(),
        app.project_id.clone(),
        milestone.to_string(),
    )
}

/// The notes of `milestone`: `None` while they are read.
pub fn notes(g: &mut GuiApp, ctx: &egui::Context, milestone: &str) -> Option<Vec<Note>> {
    let key = key(&g.app, milestone);
    let demo = g.demo;
    let fetch = g.retro.notes.read.entry(key).or_insert_with(|| {
        if demo {
            return Fetch::Ready(demo_notes(milestone));
        }
        match crate::storage::project_store(&g.app.base_url, &g.app.project_id) {
            Some(store) => {
                let milestone = milestone.to_string();
                Fetch::spawn(ctx, async move {
                    let stored = store.load_retro_notes(&milestone).await?;
                    Ok::<_, crate::state_db::StoreError>(
                        stored
                            .into_iter()
                            .filter_map(|n| {
                                Some(Note {
                                    id: n.id,
                                    kind: Kind::of(&n.kind)?,
                                    text: n.text,
                                })
                            })
                            .collect(),
                    )
                })
            }
            None => Fetch::Ready(Vec::new()),
        }
    });
    fetch.poll();
    match fetch {
        Fetch::Ready(list) => Some(list.clone()),
        Fetch::Failed(e) => {
            tracing::warn!("retro notes not read: {e}");
            Some(Vec::new())
        }
        Fetch::Loading(_) => None,
    }
}

/// The notes of `milestone` already read, as (kind, text) (for the tests).
#[cfg(test)]
pub fn written(g: &GuiApp, milestone: &str) -> Vec<(Kind, String)> {
    match g.retro.notes.read.get(&key(&g.app, milestone)) {
        Some(Fetch::Ready(list)) => list.iter().map(|n| (n.kind, n.text.clone())).collect(),
        _ => Vec::new(),
    }
}

/// The demo's notes: v2.3.0's, as a team would have written them.
fn demo_notes(milestone: &str) -> Vec<Note> {
    if milestone != "v2.3.0" {
        return Vec::new();
    }
    [
        (Kind::Keep, "Pairing on reviews on Monday"),
        (Kind::Change, "Merge approved MRs the same day"),
        (Kind::Try, "A merge slot every morning"),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (kind, text))| Note {
        id: -(i as i64) - 1,
        kind,
        text: text.into(),
    })
    .collect()
}

/// Keeps the note being written (an empty one removes it); saved at once.
pub fn commit(g: &mut GuiApp) {
    let Some(editing) = g.retro.notes.editing.take() else {
        return;
    };
    let text = editing.text.trim().to_string();
    let key = key(&g.app, &editing.milestone);
    let store = (!g.demo)
        .then(|| crate::storage::project_store(&g.app.base_url, &g.app.project_id))
        .flatten();
    match editing.id {
        Some(id) if text.is_empty() => return remove(g, &editing.milestone, id),
        Some(id) => {
            if let Some(store) = &store {
                super::super::block_on(store.edit_retro_note(id, &text));
            }
            if let Some(Fetch::Ready(list)) = g.retro.notes.read.get_mut(&key) {
                if let Some(note) = list.iter_mut().find(|n| n.id == id) {
                    note.text = text;
                }
            }
        }
        None if text.is_empty() => {}
        None => {
            let id = match &store {
                Some(store) => super::super::block_on(store.add_retro_note(
                    &editing.milestone,
                    editing.kind.key(),
                    &text,
                )),
                None => {
                    g.retro.notes.next_demo += 1;
                    Some(1_000 + g.retro.notes.next_demo)
                }
            };
            match (id, g.retro.notes.read.get_mut(&key)) {
                (Some(id), Some(Fetch::Ready(list))) => list.push(Note {
                    id,
                    kind: editing.kind,
                    text,
                }),
                (None, _) => g.app.flash(tl("The note could not be saved"), true),
                _ => {}
            }
        }
    }
}

/// Removes a note of `milestone`.
pub fn remove(g: &mut GuiApp, milestone: &str, id: i64) {
    if !g.demo {
        if let Some(store) = crate::storage::project_store(&g.app.base_url, &g.app.project_id) {
            super::super::block_on(store.remove_retro_note(id));
        }
    }
    if let Some(Fetch::Ready(list)) = g.retro.notes.read.get_mut(&key(&g.app, milestone)) {
        list.retain(|n| n.id != id);
    }
}

/// What a click in the card asks for.
enum Ask {
    Write(Editing),
    Remove(i64),
}

/// The card's three columns; `large` for the presentation.
pub fn columns(g: &mut GuiApp, ui: &mut Ui, milestone: &str, large: bool) {
    let theme = g.theme;
    let Some(list) = notes(g, ui.ctx(), milestone) else {
        ui.horizontal(|ui| {
            super::super::widgets::spinner(ui, 14.0, theme.palette.text_muted);
            ui.label(muted(&theme, tl("Reading the notes…")));
        });
        return;
    };
    let size = if large {
        theme.text_size + 3.0
    } else {
        theme.text_size - 0.5
    };
    let gap = 8.0;
    let width = ((ui.available_width() - 2.0 * gap) / 3.0).max(80.0);
    let mut ask = None;
    let mut done = false;
    let mut cancel = false;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for kind in Kind::ALL {
            ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
                egui::Frame::new()
                    .stroke(super::super::widgets::hairline(
                        ui.ctx(),
                        theme.palette.border_soft,
                    ))
                    .fill(theme.palette.content)
                    .corner_radius(7)
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        // The frame adds its margins (10 a side) and its hairline.
                        ui.set_width(width - 22.0);
                        ui.spacing_mut().item_spacing.y = 6.0;
                        ui.label(
                            semibold(kind.title().to_uppercase(), size - 1.5)
                                .color(kind.tone(&theme).fg),
                        );
                        for note in list.iter().filter(|n| n.kind == kind) {
                            let editing = g
                                .retro
                                .notes
                                .editing
                                .as_ref()
                                .is_some_and(|e| e.id == Some(note.id));
                            if editing {
                                let (enter, escape) = field(g, ui);
                                done |= enter;
                                cancel |= escape;
                                continue;
                            }
                            ui.horizontal_top(|ui| {
                                // The text, then its × at the column's right.
                                let room = (ui.available_width() - 26.0).max(40.0);
                                let text = ui
                                    .allocate_ui_with_layout(
                                        Vec2::new(room, 0.0),
                                        Layout::top_down(Align::Min),
                                        |ui| {
                                            ui.set_width(room);
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(&note.text)
                                                        .color(theme.palette.text)
                                                        .size(size),
                                                )
                                                .wrap()
                                                .sense(Sense::click()),
                                            )
                                        },
                                    )
                                    .inner
                                    .tip(tl("Edit the note"));
                                if text.clicked() {
                                    ask = Some(Ask::Write(Editing {
                                        milestone: milestone.to_string(),
                                        id: Some(note.id),
                                        kind,
                                        text: note.text.clone(),
                                    }));
                                }
                                let style = theme.icon_button();
                                if super::super::widgets::icon_button_tip(
                                    ui,
                                    tl("Remove the note"),
                                    Icon::Close,
                                    &style,
                                    18.0,
                                    Tip::new().text(tl("Remove the note")),
                                )
                                .clicked()
                                {
                                    ask = Some(Ask::Remove(note.id));
                                }
                            });
                        }
                        let adding = g
                            .retro
                            .notes
                            .editing
                            .as_ref()
                            .is_some_and(|e| e.id.is_none() && e.kind == kind);
                        if adding {
                            let (enter, escape) = field(g, ui);
                            done |= enter;
                            cancel |= escape;
                        } else if ui
                            .add(
                                egui::Label::new(
                                    egui::RichText::new(format!("+ {}", tl("Add")))
                                        .color(theme.palette.text_muted)
                                        .size(size - 1.0),
                                )
                                .sense(Sense::click()),
                            )
                            .tip(tf("Add a note to {kind}", &[("kind", kind.title())]))
                            .clicked()
                        {
                            ask = Some(Ask::Write(Editing {
                                milestone: milestone.to_string(),
                                id: None,
                                kind,
                                text: String::new(),
                            }));
                        }
                    });
            });
        }
    });
    if cancel {
        g.retro.notes.editing = None;
    } else if done {
        commit(g);
    }
    match ask {
        Some(Ask::Write(editing)) => {
            // The note being written is kept before another one opens.
            commit(g);
            g.retro.notes.editing = Some(editing);
        }
        Some(Ask::Remove(id)) => remove(g, milestone, id),
        None => {}
    }
}

/// The field of the note being written, focused; (Enter or focus left, Esc).
fn field(g: &mut GuiApp, ui: &mut Ui) -> (bool, bool) {
    let Some(editing) = g.retro.notes.editing.as_mut() else {
        return (false, false);
    };
    let response = bevel_widgets::kit::Field::new(&mut editing.text)
        .hint(tl("A note, then Enter"))
        .id_salt("retro_note")
        .show(ui);
    let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
    if !response.has_focus() && !response.lost_focus() {
        response.request_focus();
    }
    (response.lost_focus() && !escape, escape)
}
