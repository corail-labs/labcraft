//! The disc of an error in the window (diagram-editing.md 2.5, #1360): a node that the user has just added has its disc once they leave it.

use super::structures::{choose, on_h, unit};
use super::*;

/// How many discs the canvas shows: the meshes that have both the red of an error and the ink of its `!`.
fn discs(harness: &Harness<'_, State>, theme: labcraft_editor::Theme) -> usize {
    fn count(shape: &egui::Shape, inks: [egui::Color32; 2]) -> usize {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().map(|shape| count(shape, inks)).sum(),
            egui::Shape::Mesh(mesh) => usize::from(inks.iter().all(|ink| mesh.vertices.iter().any(|vertex| vertex.color == *ink))),
            _ => 0,
        }
    }
    let inks = ["mark.invalid", "badge.text"].map(|token| theme.color(token));
    harness.output().shapes.iter().map(|clipped| count(&clipped.shape, inks)).sum()
}

#[test]
fn a_node_of_quick_insertion_has_its_disc_once_the_user_leaves_it() {
    for (name, theme) in [("light", labcraft_editor::Theme::Light), ("dark", labcraft_editor::Theme::Dark)] {
        let mut harness = harness_with(fake(), prefs_with("appearance.theme", json!(name)));
        steps(&mut harness, 4);
        let (on_a, _) = canvas_element(&harness, "a, core.mul");
        let empty = on_a + egui::vec2(40.0, 200.0);
        click_at(&mut harness, empty, Modifiers::NONE);
        harness.key_press(Key::Space);
        steps(&mut harness, 3);
        type_then_enter(&mut harness, "core.add");
        steps(&mut harness, 40);
        let text = text_of(&harness, "/p/main.lcf");
        assert!(text.contains(" = core.add()\n"), "{text}");
        assert_eq!(discs(&harness, theme), 0, "{name}, as it comes");
        shot(&mut harness, &format!("disc-waits-{name}"));
        click_at(&mut harness, on_a, Modifiers::NONE);
        steps(&mut harness, 40);
        assert_eq!(selection(&harness).nodes, ["a"]);
        assert_eq!(discs(&harness, theme), 1, "{name}, once another node is selected");
        shot(&mut harness, &format!("disc-{name}"));
    }
}

#[test]
fn a_structure_drawn_has_its_disc_once_the_user_leaves_it() {
    let light = labcraft_editor::Theme::Light;
    let mut harness = on_h();
    assert_eq!(discs(&harness, light), 0);
    choose(&mut harness, "match");
    let (from, to) = (unit(&harness, (80.0, 48.0)), unit(&harness, (456.0, 280.0)));
    click_at(&mut harness, from, Modifiers::NONE);
    click_at(&mut harness, to, Modifiers::NONE);
    steps(&mut harness, 40);
    assert!(text_of(&harness, super::structures::path()).contains("value = match ? {"));
    assert_eq!(discs(&harness, light), 0, "as it comes");
    let (on_gained, _) = canvas_element(&harness, "gained, core.mul");
    click_at(&mut harness, on_gained, Modifiers::NONE);
    steps(&mut harness, 4);
    assert_eq!(discs(&harness, light), 1, "once a node in it is selected");
}
