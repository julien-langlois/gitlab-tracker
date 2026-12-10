use super::*;

#[test]
fn a_valid_form_is_cleaned() {
    let checked = check(
        " https://gitlab.example/ ",
        " group/app/ ",
        "  My   App ",
        "main, staging,,prod ",
    )
    .unwrap();
    assert_eq!(
        checked,
        Checked {
            url: "https://gitlab.example".into(),
            project_id: "group/app".into(),
            name: Some("My App".into()),
            branches: vec!["main".into(), "staging".into(), "prod".into()],
        }
    );
    // No branch: the project's default branch, read from GitLab.
    assert!(check("https://g.io", "42", "", " ")
        .unwrap()
        .branches
        .is_empty());
}

#[test]
fn mistakes_are_named() {
    assert_eq!(check("gitlab.com", "42", "", "main").unwrap_err().len(), 1);
    assert_eq!(check("https://", "42", "", "main").unwrap_err().len(), 1);
    assert_eq!(
        check("https://g.io", "my project", "", "main")
            .unwrap_err()
            .len(),
        1
    );
    assert_eq!(
        check("https://g.io", "", "", "release 1")
            .unwrap_err()
            .len(),
        2
    );
}

#[test]
fn gitlab_fills_what_was_left_empty() {
    let info = crate::gitlab::ProjectInfo {
        id: 42,
        name: "App".into(),
        path_with_namespace: "group/app".into(),
        default_branch: Some("develop".into()),
    };
    let checked = check("https://g.io", "group/app", "", "").unwrap();
    let entry = entry_for(checked, &info, Some("https://redmine.io".into()));
    assert_eq!(entry.name.as_deref(), Some("App"));
    assert_eq!(entry.tracked_branches, Some(vec!["develop".to_string()]));
    assert_eq!(entry.tracker.unwrap().url, "https://redmine.io");
    assert!(!entry.active);
}

/// The first run's third step draws in each of its ways, a card click picks
/// one, and "Everything open" keeps the new ones coming unless switched off.
#[test]
fn the_sync_step_picks_how_mrs_come_in() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::{by, Queryable};
    let mut step = SyncStep::default();
    step.open = OpenCount::Known(420);
    assert!(step.discover_new_mrs(), "automatic by default");
    let theme = Theme::dark();
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(PERSONA_STEP_SIZE[0], PERSONA_STEP_SIZE[1]))
        .with_context_setup(move |ctx| {
            bevel_theme::fonts::install(ctx);
            theme.apply(ctx);
        })
        .build_ui_state(
            move |ui, step: &mut SyncStep| {
                sync_step(ui, &theme, step, "Orbit API");
            },
            step,
        );
    harness.run();
    harness
        .get(
            by().role(Role::RadioButton)
                .label(crate::i18n::tl("Everything open")),
        )
        .click();
    harness.run();
    assert_eq!(harness.state().intake, Intake::EveryOpen);
    assert!(harness.state().discover_new_mrs());
    harness
        .get(
            by().role(Role::Switch)
                .label(crate::i18n::tl("Keep adding new ones as they are opened")),
        )
        .click();
    harness.run();
    assert!(!harness.state().discover_new_mrs());
    harness
        .get(
            by().role(Role::RadioButton)
                .label(crate::i18n::tl("By hand")),
        )
        .click();
    harness.run();
    assert!(!harness.state().discover_new_mrs());
}

#[test]
fn an_edit_changes_the_name_branches_and_tracker_and_keeps_the_rest() {
    let tracker = |url: &str, key: Option<&str>| {
        let mut extra = toml::Table::new();
        if let Some(key) = key {
            extra.insert("status_map".into(), toml::Value::String(key.into()));
        }
        crate::storage::TrackerConfig {
            provider: "redmine".into(),
            url: url.into(),
            extra,
        }
    };
    let saved = ProjectEntry {
        name: Some("Old".into()),
        gitlab_url: "https://gitlab.example".into(),
        project_id: "4217".into(),
        tracked_branches: Some(vec!["main".into()]),
        tracker: Some(tracker("https://redmine.example", Some("kept"))),
        gitlab_username: Some("ana".into()),
        active: true,
        ..ProjectEntry::default()
    };
    let form = ProjectEntry {
        name: Some("New".into()),
        gitlab_url: "https://gitlab.example".into(),
        project_id: "4217".into(),
        tracked_branches: Some(vec!["main".into(), "prod".into()]),
        tracker: Some(tracker("https://redmine.example", None)),
        ..ProjectEntry::default()
    };
    let edited = edited_entry(saved.clone(), form.clone());
    assert_eq!(edited.name.as_deref(), Some("New"));
    assert_eq!(edited.tracked_branches, form.tracked_branches);
    assert_eq!(edited.gitlab_username.as_deref(), Some("ana"));
    assert!(edited.active);
    // Same tracker: its other keys stay.
    let extra = |e: &ProjectEntry| e.tracker.as_ref().map(|t| t.extra.clone());
    assert_eq!(extra(&edited), extra(&saved));

    let moved = edited_entry(
        saved.clone(),
        ProjectEntry {
            tracker: Some(tracker("https://tickets.example", None)),
            ..form.clone()
        },
    );
    assert_eq!(
        moved.tracker.map(|t| t.url).as_deref(),
        Some("https://tickets.example")
    );
    let dropped = edited_entry(
        saved,
        ProjectEntry {
            tracker: None,
            ..form
        },
    );
    assert!(dropped.tracker.is_none());
}

#[test]
fn a_new_token_page_is_named_and_scoped() {
    assert_eq!(
        new_token_url("https://gitlab.example/ "),
        "https://gitlab.example/-/user_settings/personal_access_tokens?name=gitlab-tracker&scopes=read_api"
    );
}

/// The first run's second step: a persona card picks the rail, then a click
/// on a page adds it or takes it out, but never the start page.
#[test]
fn the_persona_step_switches_pages_on_and_off() {
    use crate::gui::persona::{page_label, Persona};
    use egui::accesskit::Role;
    use egui_kittest::kittest::{by, Queryable};
    let theme = Theme::dark();
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(PERSONA_STEP_SIZE[0], PERSONA_STEP_SIZE[1]))
        .with_context_setup(move |ctx| {
            bevel_theme::fonts::install(ctx);
            theme.apply(ctx);
        })
        .build_ui_state(
            move |ui, rail: &mut crate::gui::persona::Rail| {
                persona_step(ui, &theme, rail);
            },
            rail_for(Persona::Developer),
        );
    harness.run();
    assert!(!harness.state().shows("releases"));
    harness
        .get(by().role(Role::CheckBox).label(page_label("releases")))
        .click();
    harness
        .get(by().role(Role::CheckBox).label(page_label("stacks")))
        .click();
    harness.run();
    assert!(harness.state().shows("releases") && !harness.state().shows("stacks"));
    assert!(harness.state().customised());
    // Today opens the window: its page stays.
    let start = crate::i18n::tf("{page}: your start page", &[("page", page_label("today"))]);
    harness.get(by().label(&start)).click();
    harness.run();
    assert!(harness.state().shows("today"));
}
