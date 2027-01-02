//! What an empty panel says, and a pane with nothing to show, when it is too narrow for one line (#1452): each line is
//! in the middle of the pane, its words not spread apart, and the lines together are in the middle of its height.

use std::collections::BTreeSet;

use super::*;

/// Where `says` is painted: each time, the part of the window that holds it, and its text.
fn painted(harness: &Harness<'_, State>, says: &str) -> Vec<(egui::Rect, egui::epaint::TextShape)> {
    let shapes = harness.output().shapes.iter();
    let found = shapes.filter_map(|found| match &found.shape {
        egui::Shape::Text(text) if text.galley.text() == says => Some((found.clip_rect, text.clone())),
        _ => None,
    });
    found.collect()
}

/// Shows the panel of the function `name` of `text`, beside its diagram, in windows from wide to narrow: `says` is
/// painted once in each, centred and not justified.
fn centred_at_every_width(name: &str, text: &str, says: &str) {
    let mut harness = panel_of(name, text);
    let mut lines = BTreeSet::new();
    for width in [2000.0, 1400.0, 1000.0, 800.0, 700.0, 600.0] {
        harness.set_size(egui::vec2(width, 700.0));
        steps(&mut harness, 4);
        let found = painted(&harness, says);
        assert_eq!(found.len(), 1, "{width}");
        for (pane, text) in found {
            assert!(!text.galley.job.justify, "{width}: the words are spread apart");
            let rows: Vec<egui::Rect> = text.galley.rows.iter().map(|row| row.rect().translate(text.pos.to_vec2())).collect();
            for row in &rows {
                assert!((row.center().x - pane.center().x).abs() < 3.0, "{width}: {row:?} in {pane:?}");
            }
            let block = rows.iter().copied().reduce(egui::Rect::union).expect("a line");
            assert!((block.center().y - pane.center().y).abs() < 3.0, "{width}: {block:?} in {pane:?}");
            lines.insert(rows.len());
        }
    }
    assert!(lines.contains(&1) && lines.len() > 1, "on one line, then on several: {lines:?}");
}

#[test]
fn the_hint_of_an_empty_panel_is_centred_at_every_width() {
    let bare = GATE.replace("\npanel {\n    control stop: button\n}\n", "");
    centred_at_every_width("gate", &bare, "No element on the panel. Drag one from the Palette.");
}

#[test]
fn why_a_function_is_not_drawn_is_centred_at_every_width() {
    let unread = "labcraft 1\n\nfn unread() -> (y: f64) {\n    y =\n}\n";
    centred_at_every_width("unread", unread, "This function is not drawn now: see Problems");
}
