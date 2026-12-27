//! What a click would take, lit in the window (#938; notation 2.5): the tooltip of what is lit, at 100 % and at 25 %, and pictures
//! for a person to look at (`LABCRAFT_IDE_SHOT`). What is lit against what the click selects is tested in `editor`.

use super::*;

/// A value of two readers and more, constants, and a structure.
const PARTS: &str = "labcraft 1\n\nuse core\n\nfn main(raw: f64, n: i64) -> (a: f64, v: f64[V], y: f64) {\n    a = core.mul(raw, 2.0)\n    v = core.with_unit(raw, [V])\n    y = match n {\n        0 => yield raw\n        _ => {\n            b = core.add(raw, 1.0)\n            yield b\n        }\n    }\n}\n";

/// Three frames after the pointer comes, the tooltip of a terminal shows, and that of a wire or of a node waits; a constant says its terminal,
/// whatever is near it at a small zoom. A branch selected and hovered is there for the pictures.
#[test]
fn what_a_click_takes_is_lit_and_told() {
    let themes: &[&str] = if std::env::var_os("LABCRAFT_IDE_SHOT").is_some() { &["light", "dark"] } else { &["light"] };
    for theme in themes {
        lit_in(theme);
    }
}

fn lit_in(theme: &str) {
    let mut harness = harness_with(fake_with(&[("/p/main.lcf", PARTS)]), prefs_with("appearance.theme", json!(theme)));
    steps(&mut harness, 4);
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let unit = |(x, y): (i64, i64)| egui::pos2(x as f32, y as f32) / 100.0;
    let wire = drawing.groups.iter().filter_map(|group| group.wire.as_ref()).find(|wire| wire.value == "raw" && wire.readers.len() > 1).unwrap();
    let to_v = &wire.readers.iter().find(|(form, _)| form.as_deref() == Some("v.x")).unwrap().1;
    let input = drawing.ports.iter().find(|port| port.name == "a.a").unwrap();
    let (left, top, width, height) = drawing.ports.iter().find(|port| port.name == "a.b").unwrap().constant.unwrap();
    let structure = drawing.placed.iter().find(|placed| placed.name == "y").unwrap();
    let branch = unit(to_v[to_v.len() - 2]).lerp(unit(to_v[to_v.len() - 1]), 0.5);
    let targets = [
        // Just outside its node: at 25 %, all of the node takes the node (notation 2.6).
        ("terminal", unit((input.x, input.y)) - egui::vec2(1.0, 0.0), Some("a: f64")),
        ("constant", unit((left + width / 2, top + height / 2)), Some("b: f64")),
        ("branch", branch, None),
        ("structure", unit((structure.x + structure.width / 2, structure.y + 600)), None),
        ("trunk", unit(to_v[0]).lerp(unit(to_v[1]), 0.9), None),
    ];
    let canvas = harness.get_by_label("Diagram of main").rect();
    let away = canvas.right_bottom() - egui::vec2(40.0, 40.0);
    let told = |harness: &Harness<'_, State>| ["a: f64", "b: f64", "raw: f64"].into_iter().find(|text| harness.query_by_label(text).is_some());
    for of in [25, 100] {
        hover(&mut harness, canvas.center(), Modifiers::NONE);
        let (scale, _) = harness.state().ide.viewport("main").unwrap();
        harness.input_mut().events.push(egui::Event::Zoom(of as f32 / 100.0 / scale));
        steps(&mut harness, 20);
        let to_screen = screen_of(&harness, "a", "a, core.mul");
        for (name, at, expected) in targets {
            hover(&mut harness, away, Modifiers::NONE);
            steps(&mut harness, 40);
            let at = to_screen(at);
            hover(&mut harness, at, Modifiers::NONE);
            assert_eq!(told(&harness), expected, "{name} at {of} %, {theme}");
            shot(&mut harness, &format!("lit-{name}-{of}-{theme}"));
        }
    }
    let at = screen_of(&harness, "a", "a, core.mul")(branch);
    click_at(&mut harness, at, Modifiers::NONE);
    steps(&mut harness, 3);
    assert_eq!(selection(&harness).wires.len(), 1, "the branch alone");
    hover(&mut harness, away, Modifiers::NONE);
    shot(&mut harness, &format!("lit-selected-{theme}"));
    hover(&mut harness, at, Modifiers::NONE);
    shot(&mut harness, &format!("lit-selected-and-hovered-{theme}"));
}
