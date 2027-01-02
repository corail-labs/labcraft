//! The language of the window (`appearance.language`, ide.md 2).

use egui::accesskit::Role;

use super::*;

/// The setting, written as the dialog writes it, changes what is open at once, both ways; a new window takes it from the preferences.
#[test]
fn the_window_follows_the_setting_at_once_and_after_a_restart() {
    let mut harness = harness_with(fake(), prefs_with("appearance.language", json!("en")));
    steps(&mut harness, 6);
    assert!(harness.query_all_by_label("Inspector").next().is_some());
    for (language, shown, gone) in [("fr", "Inspecteur", "Inspector"), ("en", "Inspector", "Inspecteur"), ("fr", "Inspecteur", "Inspector")] {
        harness.state().host.session.borrow_mut().execute("settings.set", &json!({ "key": "appearance.language", "value": language })).unwrap();
        steps(&mut harness, 6);
        assert!(harness.query_all_by_label(shown).next().is_some(), "{language}: {shown}");
        assert!(harness.query_all_by_label(gone).next().is_none(), "{language}: {gone}");
    }
    let prefs = harness.state().ide.prefs();
    let mut again = harness_with(fake(), prefs);
    steps(&mut again, 6);
    assert!(again.query_all_by_label("Inspecteur").next().is_some(), "after a restart");
}

/// The dialog finds a setting by its name in French, without its accents, by its English and by its id.
#[test]
fn the_search_of_settings_finds_the_french_the_english_and_the_id() {
    let mut harness = harness_with(fake(), prefs_with("appearance.language", json!("fr")));
    steps(&mut harness, 6);
    harness.state_mut().ide.ask("ide.settings");
    steps(&mut harness, 4);
    for typed in ["reduites", "Reduced", "appearance.reduced"] {
        harness.get_by_role_and_label(Role::TextInput, "Rechercher un réglage").focus();
        steps(&mut harness, 2);
        harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
        harness.input_mut().events.push(egui::Event::Text(typed.to_owned()));
        steps(&mut harness, 4);
        assert!(harness.query_by_role_and_label(Role::CheckBox, "Animations réduites").is_some(), "{typed}");
        assert!(harness.query_by_role_and_label(Role::RadioButton, "Clair").is_none(), "{typed}: the others are gone");
    }
}

/// A new language changes the widths the region of the window measures: the run that only measures draws no dialog, so
/// the ground behind the settings is darkened once in every frame.
#[test]
fn a_new_language_darkens_the_window_behind_the_dialog_once() {
    let mut harness = harness_with(fake(), prefs_with("appearance.language", json!("en")));
    steps(&mut harness, 6);
    harness.state_mut().ide.ask("ide.settings");
    steps(&mut harness, 6);
    let dark = egui::Color32::from_black_alpha(100);
    for language in ["fr", "en", "fr"] {
        harness.state().host.session.borrow_mut().execute("settings.set", &json!({ "key": "appearance.language", "value": language })).unwrap();
        for frame in 0..6 {
            steps(&mut harness, 1);
            let shapes = &harness.output().shapes;
            let grounds = shapes.iter().filter(|clipped| matches!(&clipped.shape, egui::Shape::Rect(shape) if shape.fill == dark)).count();
            assert_eq!(grounds, 1, "{language}, frame {frame}");
        }
    }
}
