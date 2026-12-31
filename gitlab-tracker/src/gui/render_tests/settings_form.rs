//! The settings' forms stay inside their dialog.

use super::*;

/// Settings › Availability › Working from elsewhere: a country with regions
/// (Switzerland) adds a third list to the form, which stays inside the dialog
/// and moves nothing, at the window's usual and smallest sizes; the tabs on the
/// left stay above its footer.
#[tokio::test(flavor = "multi_thread")]
async fn settings_availability_keeps_its_form_inside_the_dialog_with_a_region() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::by;
    let launch = demo_launch().await;
    tokio::task::block_in_place(|| {
        let mut harness = harness(launch);
        harness.run_steps(10);
        {
            let g = harness.state_mut();
            g.app.input_mode = crate::app::InputMode::Settings;
            g.settings_tab = super::availability::SETTINGS_TAB.into();
        }
        for size in [egui::vec2(1440.0, 900.0), egui::vec2(960.0, 600.0)] {
            harness.set_size(size);
            harness.state_mut().settings_tab = "Interface".into();
            harness.run_steps(6);
            harness.state_mut().settings_tab = super::availability::SETTINGS_TAB.into();
            // The right edge of the cards' Remove buttons, without and with a region.
            let mut rights = Vec::new();
            let mut regions = Vec::new();
            for country in [None, Some("ch".to_string())] {
                harness.state_mut().availability.place_form.country = country;
                harness.run_steps(6);
                // The team's own region has one too.
                regions.push(
                    harness
                        .query_all(by().label(crate::i18n::tl("Region")))
                        .count(),
                );
                let save = harness
                    .get(by().role(Role::Button).label(crate::i18n::tl("Save")))
                    .rect()
                    .right();
                let adds: Vec<f32> = harness
                    .get_all(by().role(Role::Button).label(crate::i18n::tl("Add")))
                    .map(|b| b.rect().right())
                    .collect();
                assert_eq!(adds.len(), 2);
                assert!(
                    adds.iter().all(|right| *right <= save),
                    "{size:?}: {adds:?} past {save}"
                );
                rights.push(
                    harness
                        .get_all(by().role(Role::Button).label(crate::i18n::tl("Remove")))
                        .map(|b| b.rect().right())
                        .collect::<Vec<_>>(),
                );
            }
            // The tabs scroll in a short window: About stays above the footer.
            let about = harness
                .get_all(by().label(crate::i18n::tl("About")))
                .map(|n| n.rect().bottom())
                .fold(0.0, f32::max);
            let footer = harness
                .get(by().role(Role::Button).label(crate::i18n::tl("Save")))
                .rect()
                .top();
            assert!(about <= footer, "{size:?}: About at {about}, past {footer}");
            // The tab opened is brought into view, above About.
            let tab = harness
                .get_all(by().role(Role::Tab).label(crate::i18n::tl("Availability")))
                .map(|n| n.rect().bottom())
                .fold(0.0, f32::max);
            assert!(tab > 0.0 && tab < about - 20.0, "{size:?}: {tab}, {about}");
            assert!(regions[1] > regions[0], "{size:?}: the region is asked");
            assert_eq!(rights[0], rights[1], "{size:?}: the cards keep their width");
        }
    });
}
