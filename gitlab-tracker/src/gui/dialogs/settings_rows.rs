//! The settings as rows: the window's first, then the project's by section; their text, search match and state.

use super::*;

/// Settings the GUI leaves out: the cockpit has its own page in the icon rail,
/// where the TUI shows it as a pane. Their saved values stay as they are.
pub(super) const GUI_HIDDEN_SETTINGS: &[&str] = &["core.show_cockpit"];

/// Width of the settings' side tabs.
pub(super) const NAV_WIDTH: f32 = 216.0;

/// Brings what follows level with the controls of the `FormField`s beside it:
/// below their label's line and the gap under it.
pub(super) fn level_with_fields(ui: &mut Ui) {
    ui.add_space(ui.spacing().interact_size.y + 6.0);
}

/// Width kept on the right of a setting row for its control.
pub(super) const CONTROL_WIDTH: f32 = 180.0;

/// A tab of the settings: a section, and its rows.
pub(super) struct Section {
    /// The section's name in the settings' definitions (`Core`, `Stats`…);
    /// `Interface` for the window's own settings.
    pub(super) key: &'static str,
    pub(super) rows: Vec<Row>,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Row {
    /// The window's language.
    Language,
    /// The window's theme.
    Theme,
    /// Look for newer versions.
    UpdateCheck,
    /// No transitions.
    ReduceMotion,
    /// The persona whose pages the rail shows (Settings › Pages).
    Persona,
    /// The pages shown or hidden on top of it.
    RailPages,
    /// The page the window opens on (Settings › Startup).
    Start,
    /// Track every MR open on GitLab, once (Settings › Sync).
    OpenMrs,
    /// The absences added by hand (Settings › Availability).
    Absences,
    /// A project setting, by its index in the settings editor.
    Item(usize),
}

/// The window's settings first, then the project's by section, in the order
/// of their definitions.
pub(super) fn sections(g: &GuiApp) -> Vec<Section> {
    let mut sections = vec![
        Section {
            key: "Interface",
            rows: vec![
                Row::Language,
                Row::Theme,
                Row::ReduceMotion,
                Row::UpdateCheck,
            ],
        },
        Section {
            key: "Pages",
            rows: vec![Row::Persona, Row::RailPages],
        },
        Section {
            key: "Startup",
            rows: vec![Row::Start],
        },
    ];
    for (i, item) in g.app.settings_editor.items.iter().enumerate() {
        if GUI_HIDDEN_SETTINGS.contains(&item.def.id) {
            continue;
        }
        let mut rows = vec![Row::Item(i)];
        // Under the automatic tracking of new MRs: the ones open now, once.
        if item.def.id == DISCOVER_SETTING {
            rows.push(Row::OpenMrs);
        }
        match sections.iter_mut().find(|s| s.key == item.def.section) {
            Some(section) => section.rows.extend(rows),
            None => sections.push(Section {
                key: item.def.section,
                rows,
            }),
        }
    }
    // The absences added by hand first, over the sources' settings.
    let availability = super::super::availability::SETTINGS_TAB;
    match sections.iter_mut().find(|s| s.key == availability) {
        Some(section) => section.rows.insert(0, Row::Absences),
        None => sections.push(Section {
            key: availability,
            rows: vec![Row::Absences],
        }),
    }
    // The project's own first; the plug-ins' (statistics…) last.
    const ORDER: &[&str] = &[
        "Interface",
        "Pages",
        "Startup",
        "Core",
        "Sync",
        "Signed commits",
        "Delivery",
        "Releases",
        "Availability",
        "Redmine",
        "Stats",
    ];
    sections.sort_by_key(|s| {
        ORDER
            .iter()
            .position(|k| *k == s.key)
            .unwrap_or(ORDER.len() - 1)
    });
    sections
}

/// The window's own sections, for every project; the others are the project's.
pub(super) const WINDOW_SECTIONS: &[&str] = &["Interface", "Pages", "Startup"];

pub(super) fn section_title(key: &str) -> &str {
    tl(if key == "Core" { "General" } else { key })
}

pub(super) fn section_icon(key: &str) -> Icon {
    match key {
        "Interface" => Icon::PanelLeft,
        "Pages" => Icon::Columns,
        "Startup" => Icon::Flag,
        "Core" => Icon::Home,
        "Sync" => Icon::Refresh,
        "Signed commits" => Icon::Shield,
        "Delivery" => Icon::Gauge,
        "Releases" => Icon::Tag,
        "Availability" => Icon::Calendar,
        "Redmine" => Icon::Ticket,
        #[cfg(feature = "stats")]
        "Stats" => Icon::Stats,
        _ => Icon::Settings,
    }
}

/// The line under a section's title.
pub(super) fn section_about(key: &str) -> Option<&str> {
    let about = match key {
        "Interface" => "This window's look. Not part of the project's settings.",
        "Pages" => "The pages of the left rail. A hidden page stays reachable with Ctrl+K and from the links of the other pages. For every project.",
        "Startup" => "The page the window opens on, and a project opened in a new tab. For every project.",
        "Core" => "The project's name, merged MRs, activity and review reminders.",
        "Sync" => "How merge requests come in, and how often GitLab is read.",
        "Signed commits" => "Warn about the commits of the open MRs that are not signed.",
        "Delivery" => "Hotfixes and deploy freezes.",
        "Releases" => "The draft release notes.",
        "Availability" => "Where this project's Availability page learns who is away. Only “away” and the days are kept, never a reason.",
        "Stats" => "The local statistics: how long they are kept, how sprints are cut.",
        _ => return None,
    };
    Some(tl(about))
}

pub(super) const PERSONA_HELP: &str =
    "Your role: the pages the left rail shows for it (developer, tech lead, release manager…).";
pub(super) const ABSENCES_LABEL: &str = "Absences added here";
pub(super) const ABSENCES_HELP: &str =
    "Who of the project is away, and which days: kept on this machine, saved as you add them.";
pub(super) const PAGES_HELP: &str = "Show or hide each page of the left rail.";
pub(super) const START_HELP: &str =
    "The page the window opens on: your persona's, always the same one, or where you left off.";

/// The automatic tracking of new MRs: a choice between two ways in the window.
pub(super) const DISCOVER_SETTING: &str = "core.discover_new_mrs";
pub(super) const DISCOVER_LABEL: &str = "New merge requests";
pub(super) const OPEN_MRS_LABEL: &str = "Open merge requests";
pub(super) const OPEN_MRS_HELP: &str = "Track every MR open on GitLab, once, now: those you \
     removed come back too. Nothing is added later by this.";

pub(super) const UPDATE_CHECK_HELP: &str =
    "Once a day, look on GitHub for a newer release and say so in \
     the title bar. Applied at once; nothing is downloaded.";

pub(super) const REDUCE_MOTION_HELP: &str =
    "Rows, pages and panels change at once, without a transition. Applied at once.";

/// A row's name and help, in the window's language.
pub(super) fn row_text(g: &GuiApp, row: Row) -> (&'static str, &'static str) {
    match row {
        Row::Language => (
            tl("Language"),
            tl("Language of this window. The terminal UI stays in English."),
        ),
        Row::Theme => (
            tl("Theme"),
            tl("Applied at once, as with the title bar's button."),
        ),
        Row::UpdateCheck => (tl("New versions"), tl(UPDATE_CHECK_HELP)),
        Row::ReduceMotion => (tl("Reduce motion"), tl(REDUCE_MOTION_HELP)),
        Row::Persona => (tl("Persona"), tl(PERSONA_HELP)),
        Row::RailPages => (tl("Pages"), tl(PAGES_HELP)),
        Row::Start => (tl("Opens on"), tl(START_HELP)),
        Row::OpenMrs => (tl(OPEN_MRS_LABEL), tl(OPEN_MRS_HELP)),
        Row::Absences => (tl(ABSENCES_LABEL), tl(ABSENCES_HELP)),
        Row::Item(i) => {
            let def = &g.app.settings_editor.items[i].def;
            let label = if def.id == DISCOVER_SETTING {
                DISCOVER_LABEL
            } else {
                def.label
            };
            (tl(label), tl(def.help))
        }
    }
}

/// Whether a row answers the search `query` (lowercase): in its name or help,
/// translated or in English.
pub(super) fn row_matches(g: &GuiApp, row: Row, query: &str) -> bool {
    let (label, help) = row_text(g, row);
    let english = match row {
        Row::Item(i) => {
            let def = &g.app.settings_editor.items[i].def;
            [def.label, def.help]
        }
        Row::Language => ["Language", ""],
        Row::Theme => ["Theme", ""],
        Row::UpdateCheck => ["New versions", UPDATE_CHECK_HELP],
        Row::ReduceMotion => ["Reduce motion", REDUCE_MOTION_HELP],
        Row::Persona => ["Persona", PERSONA_HELP],
        Row::RailPages => ["Pages", PAGES_HELP],
        Row::Start => ["Opens on", START_HELP],
        Row::OpenMrs => [OPEN_MRS_LABEL, OPEN_MRS_HELP],
        Row::Absences => [ABSENCES_LABEL, ABSENCES_HELP],
    };
    [label, help, english[0], english[1]]
        .iter()
        .any(|text| text.to_lowercase().contains(query))
}

/// Whether a row differs from what the dialog opened with.
pub(super) fn row_modified(g: &GuiApp, row: Row) -> bool {
    match row {
        Row::Language => g.language_draft != g.language,
        Row::Theme | Row::UpdateCheck | Row::ReduceMotion | Row::OpenMrs | Row::Absences => false,
        Row::Persona => g.rail_draft.persona != g.rail.persona,
        Row::RailPages => {
            g.rail_draft.added != g.rail.added || g.rail_draft.removed != g.rail.removed
        }
        Row::Start => g.rail_draft.start != g.rail.start,
        Row::Item(i) => g.app.settings_editor.is_modified(i),
    }
}

/// A switch's value, by setting id.
pub(super) fn bool_setting(g: &GuiApp, id: &str) -> Option<bool> {
    g.app
        .settings_editor
        .items
        .iter()
        .find(|item| item.def.id == id)
        .and_then(|item| match item.value {
            ProjectSettingValue::Bool(on) => Some(on),
            _ => None,
        })
}

/// Whether a row can be changed now, and whether it hangs under the row above:
/// the signatures' options wait on "Enforce signed commits", "…only with the
/// same changes" also on the rebases' tolerance.
pub(super) fn row_state(g: &GuiApp, row: Row) -> (bool, bool) {
    let Row::Item(i) = row else {
        return (true, false);
    };
    let id = g.app.settings_editor.items[i].def.id;
    if !id.starts_with("signed_commits.") || id == "signed_commits.enforce" {
        return (true, false);
    }
    let enforced = bool_setting(g, "signed_commits.enforce").unwrap_or(true);
    if id == "signed_commits.require_same_patch" {
        let tolerated = bool_setting(g, "signed_commits.tolerate_gitlab_rebase").unwrap_or(true);
        (enforced && tolerated, true)
    } else {
        (enforced, false)
    }
}
