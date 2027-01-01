//! The window's own preferences, kept between sessions in `tracker.db` (the
//! `gui` setting; `gui.json` before, imported on first use): the page, the
//! theme, the table's grouping and density, the tracker's board, the cockpit's
//! zeros, the inspector's folded sections, the window's size and its open tabs,
//! what the rail's dots last flagged on each page.
//! The demo neither reads nor writes them.

use serde::{Deserialize, Serialize};

use super::{table::GroupBy, GuiApp, Page};

fn yes() -> bool {
    true
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub page: Option<String>,
    /// Written for older versions, which know only dark and light; read when
    /// `theme` is missing or unknown.
    pub light: bool,
    /// What the theme follows ([`super::themes::ThemeChoice::key`]): a
    /// theme's key, or `system`.
    pub theme: Option<String>,
    pub group_by: Option<String>,
    pub compact: bool,
    pub tracker_board: bool,
    /// The cockpit's cards leave out their rows at zero; on unless turned off.
    #[serde(default = "yes")]
    pub hide_zeros: bool,
    /// The table's Next step column is hidden.
    pub hide_next_column: bool,
    /// The table's columns moved and resized in its head.
    pub columns: super::table::ColumnLayout,
    /// The count of each status shown under the table's bar (folded otherwise).
    pub status_legend: bool,
    /// Today's reviews by the longest wait, not by what each lets go.
    pub today_oldest_first: bool,
    /// Availability's calendar without its Saturdays and Sundays.
    pub availability_hide_weekends: bool,
    /// The table's branches in a column each (default: one flow cell).
    pub branch_columns: bool,
    /// The Statistics' durations in working days (weekends and public
    /// holidays left out), else in calendar days.
    #[cfg_attr(not(feature = "stats"), allow(dead_code))]
    pub stats_working_days: bool,
    pub folded_sections: Vec<String>,
    /// The export's format and options, for the next export and its shortcut.
    pub export: super::export::Settings,
    /// How the stand-up is written, and when it was last copied.
    pub standup: super::standup::Settings,
    /// How the delivery note is written.
    pub delivery_note: super::delivery_note::Settings,
    /// When each branch was last marked as delivered, by project.
    pub delivered: Vec<super::delivery_note::Delivered>,
    /// The presenter's notes beside each ticket's slide, by project.
    pub present_notes: Vec<super::present::SavedNote>,
    /// Team › Code knowledge: the folders unfolded, by project.
    pub knowledge_unfolded: Vec<super::team::knowledge::SavedUnfolded>,
    /// Inner size in points.
    pub window: Option<[f32; 2]>,
    /// The projects open in tabs, in order.
    pub tabs: Vec<SavedTab>,
    /// No look for newer versions (Settings › Interface).
    pub no_update_check: bool,
    /// No transitions (Settings › Interface).
    pub reduce_motion: bool,
    /// The persona whose pages the rail shows (Settings › Pages); none: every page.
    pub persona: Option<String>,
    /// Pages shown that the persona hides, and hidden that it shows.
    pub pages_added: Vec<String>,
    pub pages_removed: Vec<String>,
    /// The page the window opens on (Settings › Startup): `persona`, a page,
    /// or none / `left_off` for where each tab was left.
    pub start: Option<String>,
    /// The rail's captions under the icons (Settings › Pages); off: icons alone.
    pub rail_names: bool,
    /// The rail without a rule per role's group (Settings › Pages).
    pub rail_ungrouped: bool,
    /// The rail widened, the pages' names beside their icons (its button, `Ctrl+B`).
    pub rail_expanded: bool,
    /// What each rail entry flagged when its page was last open, by project:
    /// its dot stays off after a restart until that changes.
    pub rail_seen: Vec<RailSeen>,
}

/// What a rail entry flagged when its page was last open.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct RailSeen {
    pub project: String,
    /// The page's key (see [`page_name`]).
    pub page: String,
    pub what: String,
}

/// An open tab: its project's GitLab URL and id.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedTab {
    pub url: String,
    pub id: String,
    /// The page it showed, for "Where I left off".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
}

/// The saved preferences (in `tracker.db`, `gui.json` imported on first use);
/// the defaults when there are none or they do not parse.
pub fn load() -> Prefs {
    super::block_on(crate::storage::load_setting("gui", "gui.json")).unwrap_or_default()
}

pub fn save(prefs: &Prefs) {
    super::block_on(crate::storage::save_setting("gui", prefs));
}

/// A page's key in the preferences (and in [`super::persona::PAGES`]).
pub(super) fn page_name(page: Page) -> &'static str {
    match page {
        Page::Today => "today",
        Page::Promote => "promote",
        Page::MergeRequests | Page::Mr => "mrs",
        Page::Cockpit => "cockpit",
        Page::Tracker => "tracker",
        #[cfg(feature = "stats")]
        Page::Stats => "stats",
        Page::Team | Page::Person => "team",
        Page::Journal => "journal",
        Page::Environments => "environments",
        Page::Ci => "ci",
        Page::Milestones => "milestones",
        Page::Overlaps => "overlaps",
        Page::Delivery => "delivery",
        Page::Releases => "releases",
        Page::Stacks => "stacks",
        Page::Portfolio => "portfolio",
        Page::Availability => "availability",
        Page::Retro => "retro",
    }
}

/// The page saved as `key`; `None` for an unknown one (or the statistics in a
/// build without them).
pub(super) fn page_of(key: &str) -> Option<Page> {
    Some(match key {
        "today" => Page::Today,
        "mrs" => Page::MergeRequests,
        "cockpit" => Page::Cockpit,
        "promote" => Page::Promote,
        "tracker" => Page::Tracker,
        #[cfg(feature = "stats")]
        "stats" => Page::Stats,
        "team" => Page::Team,
        "journal" => Page::Journal,
        "environments" => Page::Environments,
        "ci" => Page::Ci,
        "milestones" => Page::Milestones,
        "overlaps" => Page::Overlaps,
        "delivery" => Page::Delivery,
        "releases" => Page::Releases,
        "stacks" => Page::Stacks,
        "portfolio" => Page::Portfolio,
        "availability" => Page::Availability,
        "retro" => Page::Retro,
        _ => return None,
    })
}

/// The rail and start page saved in `prefs`.
pub(super) fn rail(prefs: &Prefs) -> super::persona::Rail {
    use super::persona::{Persona, Rail, Start, PAGES};
    let known = |list: &[String]| -> Vec<String> {
        list.iter()
            .filter(|k| PAGES.contains(&k.as_str()))
            .cloned()
            .collect()
    };
    Rail {
        persona: prefs
            .persona
            .as_deref()
            .map(Persona::from_key)
            .unwrap_or_default(),
        added: known(&prefs.pages_added),
        removed: known(&prefs.pages_removed),
        start: prefs
            .start
            .as_deref()
            .map(Start::from_key)
            .unwrap_or_default(),
        names: prefs.rail_names,
        ungrouped: prefs.rail_ungrouped,
        expanded: prefs.rail_expanded,
    }
}

fn group_name(group: GroupBy) -> &'static str {
    match group {
        GroupBy::None => "none",
        GroupBy::Status => "status",
        GroupBy::Milestone => "milestone",
        GroupBy::Author => "author",
        GroupBy::NextStep => "next_step",
        GroupBy::MergedDay => "merged_day",
    }
}

/// Applies `prefs` to the window just opened: the rail, and the page the
/// shown tab opens on (see [`super::persona::Rail::opening_page`]).
pub fn apply(g: &mut GuiApp, prefs: &Prefs) {
    g.rail = rail(prefs);
    g.rail_draft = g.rail.clone();
    let opening =
        super::persona::for_tabs(g.rail.opening_page(prefs.page.as_deref()), prefs.tabs.len())
            .to_string();
    // The stats open through their action once the window runs.
    g.page = match page_of(&opening) {
        #[cfg(feature = "stats")]
        Some(Page::Stats) | None => Page::MergeRequests,
        #[cfg(not(feature = "stats"))]
        None => Page::MergeRequests,
        Some(page) => page,
    };
    #[cfg(feature = "stats")]
    if opening == "stats" {
        g.open_page(Page::Stats);
    }
    g.set_theme_choice(theme(prefs));
    g.update_check = !prefs.no_update_check;
    g.reduce_motion = prefs.reduce_motion;
    g.column_layout = prefs.columns.clone();
    g.group_by = match prefs.group_by.as_deref() {
        Some("status") => GroupBy::Status,
        Some("milestone") => GroupBy::Milestone,
        Some("author") => GroupBy::Author,
        Some("next_step") => GroupBy::NextStep,
        Some("merged_day") => GroupBy::MergedDay,
        _ => GroupBy::None,
    };
    g.compact = prefs.compact;
    g.tracker_board = prefs.tracker_board;
    g.hide_zeros = prefs.hide_zeros;
    g.hide_next_column = prefs.hide_next_column;
    g.status_legend = prefs.status_legend;
    g.today_oldest_first = prefs.today_oldest_first;
    g.availability.hide_weekends = prefs.availability_hide_weekends;
    g.flow_cells = !prefs.branch_columns;
    #[cfg(feature = "stats")]
    {
        g.app.stats_view.working_days = prefs.stats_working_days;
    }
    g.export.settings = prefs.export;
    g.standup = prefs.standup;
    g.delivery_note.settings = prefs.delivery_note;
    g.delivery_note.load(&prefs.delivered);
    g.present.load(&prefs.present_notes);
    super::team::knowledge::load(&mut g.team, &prefs.knowledge_unfolded);
    *super::widgets::folded_sections() = prefs.folded_sections.iter().cloned().collect();
    g.rail_seen = rail_seen(prefs);
}

/// What the theme follows, saved in `prefs`: by its key, else (saved by an
/// older version, or a theme this version doesn't know) the default theme of
/// the saved appearance.
pub(super) fn theme(prefs: &Prefs) -> super::themes::ThemeChoice {
    use super::themes::{ThemeChoice, ThemeId};
    prefs
        .theme
        .as_deref()
        .and_then(ThemeChoice::from_key)
        .unwrap_or_else(|| {
            ThemeChoice::Fixed(ThemeId::for_mode(if prefs.light {
                bevel_theme::Mode::Light
            } else {
                bevel_theme::Mode::Dark
            }))
        })
}

/// The rail marks seen, saved in `prefs`; an unknown page left out.
pub(super) fn rail_seen(prefs: &Prefs) -> std::collections::HashMap<(String, Page), String> {
    prefs
        .rail_seen
        .iter()
        .filter_map(|s| Some(((s.project.clone(), page_of(&s.page)?), s.what.clone())))
        .collect()
}

/// The window's preferences as they are now.
pub fn current(g: &GuiApp) -> Prefs {
    Prefs {
        page: Some(page_name(g.page()).to_string()),
        light: g.theme_id.mode() == bevel_theme::Mode::Light,
        theme: Some(g.theme_choice.key().to_string()),
        group_by: Some(group_name(super::views::own_group(g)).to_string()),
        compact: g.compact,
        tracker_board: g.tracker_board,
        hide_zeros: g.hide_zeros,
        hide_next_column: g.hide_next_column,
        status_legend: g.status_legend,
        today_oldest_first: g.today_oldest_first,
        availability_hide_weekends: g.availability.hide_weekends,
        branch_columns: !g.flow_cells,
        #[cfg(feature = "stats")]
        stats_working_days: g.app.stats_view.working_days,
        #[cfg(not(feature = "stats"))]
        stats_working_days: false,
        folded_sections: super::widgets::folded_sections().iter().cloned().collect(),
        export: g.export.settings,
        standup: g.standup,
        delivery_note: g.delivery_note.settings,
        delivered: g.delivery_note.saved(),
        present_notes: g.present.saved(),
        knowledge_unfolded: super::team::knowledge::saved(&g.team),
        window: g.window_size.map(|s| [s.x, s.y]),
        tabs: g
            .tabs
            .iter()
            .filter(|t| !matches!(t.state, super::SlotState::Closed))
            .map(|t| SavedTab {
                url: t.url.clone(),
                id: t.id.clone(),
                page: match &t.state {
                    super::SlotState::Active => Some(page_name(g.page())),
                    super::SlotState::Parked(tab) => Some(page_name(tab.page)),
                    _ => None,
                }
                .map(str::to_string),
            })
            .collect(),
        no_update_check: !g.update_check,
        reduce_motion: g.reduce_motion,
        columns: g.column_layout.clone(),
        persona: Some(g.rail.persona.key().to_string()),
        pages_added: g.rail.added.clone(),
        pages_removed: g.rail.removed.clone(),
        start: Some(g.rail.start.key().to_string()),
        rail_names: g.rail.names,
        rail_ungrouped: g.rail.ungrouped,
        rail_expanded: g.rail.expanded,
        rail_seen: {
            let mut seen: Vec<RailSeen> = g
                .rail_seen
                .iter()
                .map(|((project, page), what)| RailSeen {
                    project: project.clone(),
                    page: page_name(*page).to_string(),
                    what: what.clone(),
                })
                .collect();
            seen.sort();
            seen
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_round_trip_and_tolerate_missing_fields() {
        let prefs = Prefs {
            page: Some("cockpit".into()),
            light: true,
            theme: Some("tracker-light".into()),
            group_by: Some("status".into()),
            compact: true,
            tracker_board: true,
            hide_zeros: true,
            hide_next_column: false,
            status_legend: true,
            today_oldest_first: true,
            availability_hide_weekends: true,
            branch_columns: false,
            stats_working_days: true,
            folded_sections: vec!["History".into()],
            export: super::super::export::Settings::default(),
            standup: super::super::standup::Settings {
                period: super::super::standup::Period::Week,
                hidden: 3,
                last_copied: Some(1_764_000_000),
                ..Default::default()
            },
            delivery_note: super::super::delivery_note::Settings {
                time: true,
                ..Default::default()
            },
            delivered: vec![super::super::delivery_note::Delivered {
                project: "42".into(),
                branch: "staging".into(),
                at: 1_764_000_000,
            }],
            present_notes: vec![super::super::present::SavedNote {
                project: "42".into(),
                key: "#4102".into(),
                text: "Show a 500 before and after".into(),
            }],
            knowledge_unfolded: vec![super::super::team::knowledge::SavedUnfolded {
                project: "42".into(),
                folders: vec!["app/modules/custom/".into()],
            }],
            window: Some([1600.0, 1000.0]),
            tabs: vec![SavedTab {
                url: "https://g.io".into(),
                id: "42".into(),
                page: Some("journal".into()),
            }],
            no_update_check: true,
            reduce_motion: true,
            columns: serde_json::from_str(r#"{"order": ["ticket"], "widths": {"ci": 40.0}}"#)
                .unwrap(),
            persona: Some("release_manager".into()),
            pages_added: vec!["stacks".into()],
            pages_removed: vec!["stats".into(), "not_a_page".into()],
            start: Some("persona".into()),
            rail_names: true,
            rail_ungrouped: false,
            rail_expanded: true,
            rail_seen: vec![
                RailSeen {
                    project: "42".into(),
                    page: "ci".into(),
                    what: "main is red".into(),
                },
                RailSeen {
                    project: "42".into(),
                    page: "not_a_page".into(),
                    what: "?".into(),
                },
            ],
        };
        let text = serde_json::to_string(&prefs).unwrap();
        let back: Prefs = serde_json::from_str(&text).unwrap();
        assert_eq!(back.page.as_deref(), Some("cockpit"));
        assert_eq!(back.window, Some([1600.0, 1000.0]));
        assert_eq!(back.tabs, prefs.tabs);
        assert!(back.stats_working_days);
        assert_eq!(back.standup, prefs.standup);
        assert_eq!(back.delivery_note, prefs.delivery_note);
        assert_eq!(back.delivered, prefs.delivered);
        assert_eq!(back.present_notes, prefs.present_notes);
        assert_eq!(back.knowledge_unfolded, prefs.knowledge_unfolded);
        assert!(back.no_update_check && back.reduce_motion);
        assert_eq!(back.columns, prefs.columns);
        // The rail read back, an unknown page left out.
        let read = rail(&back);
        assert_eq!(read.persona, super::super::persona::Persona::ReleaseManager);
        assert_eq!(read.added, vec!["stacks".to_string()]);
        assert_eq!(read.removed, vec!["stats".to_string()]);
        assert_eq!(read.start, super::super::persona::Start::Persona);
        assert!(read.names && !read.ungrouped && read.expanded);
        // The rail's marks seen, an unknown page left out.
        let seen = rail_seen(&back);
        assert_eq!(seen.len(), 1);
        assert_eq!(
            seen.get(&("42".to_string(), Page::Ci)).map(String::as_str),
            Some("main is red")
        );
        // An older or hand-edited file: the rest takes its default.
        let partial: Prefs = serde_json::from_str(r#"{"compact": true}"#).unwrap();
        assert!(partial.compact && !partial.light && partial.page.is_none());
        // No persona yet: every page, each tab where it was left.
        assert_eq!(rail(&partial), super::super::persona::Rail::default());
        assert!(rail_seen(&partial).is_empty());
        assert!(
            !partial.no_update_check,
            "new versions are looked for by default"
        );
        assert!(!partial.reduce_motion && partial.columns.is_default());
        assert!(partial.hide_zeros, "the cockpit hides its zeros by default");
        assert!(
            !partial.today_oldest_first,
            "reviews by what they let go by default"
        );
        assert!(back.today_oldest_first);
        assert!(back.availability_hide_weekends && !partial.availability_hide_weekends);
        let off: Prefs = serde_json::from_str(r#"{"hide_zeros": false}"#).unwrap();
        assert!(!off.hide_zeros, "a choice made stays");
    }

    #[test]
    fn the_theme_is_read_by_its_key_else_by_the_saved_appearance() {
        use super::super::themes::{ThemeChoice, ThemeId};
        let saved = |theme: Option<&str>, light: bool| Prefs {
            theme: theme.map(str::to_string),
            light,
            ..Prefs::default()
        };
        let fixed = ThemeChoice::Fixed;
        let light = fixed(ThemeId::TrackerLight);
        assert_eq!(theme(&saved(Some("tracker-light"), false)), light);
        assert_eq!(theme(&saved(Some("system"), false)), ThemeChoice::System);
        // Saved by an older version: only `light`.
        assert_eq!(theme(&saved(None, true)), light);
        assert_eq!(theme(&saved(None, false)), fixed(ThemeId::TrackerDark));
        // Saved by a newer version, with a theme this one doesn't know.
        assert_eq!(theme(&saved(Some("a-newer-theme"), true)), light);
        // A scheme, by its slug.
        assert_eq!(
            theme(&saved(Some("nord"), false)),
            fixed(ThemeId::Scheme("nord"))
        );
    }
}
