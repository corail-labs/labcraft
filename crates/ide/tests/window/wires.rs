//! A wire by clicks in the window (scenario 5 of `docs/acceptance-0.8.0.md`, items 1, 2 and 6; notation 2.7). What is
//! expected is written by hand from notation 2.7, commands.md 9.11 and spec 5.3 and 11: the wire is one step, its line of
//! the program and a `wire … via` for each frame where a bend was clicked, `value -> structure` in the frame that it
//! crosses into a structure and `value -> node.input` in the frame of its reader, each point on the grid of 8 of its
//! frame; Escape writes nothing; a wire ended on the order terminal of a node that has none writes its `after:`.

use super::*;

/// A `for` fixed and enlarged, so that its body has room for a bend below its node.
const LOOPED: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64, xs: [f64]) -> (y: [f64]) {\n    y = for v in xs {\n        s = core.add(v, 1.0)\n        collect s\n    }\n}\n\nlayout {\n    node y at (160, 40)\n    frame y size (320, 240)\n}\n";

/// From the units of the drawing to the screen, by the box of the node `name`, which AccessKit names `label`.
fn screen_of(harness: &Harness<'_, State>, name: &str, label: &str) -> impl Fn(egui::Pos2) -> egui::Pos2 + use<> {
    use egui_kittest::kittest::NodeT as _;
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let placed = drawing.placed.iter().find(|placed| placed.name == name).unwrap();
    let rect = harness.query_all_by_label(label).find(|node| node.accesskit_node().role() == egui::accesskit::Role::ListBoxOption).unwrap().rect();
    let scale = rect.width() / (placed.width as f32 / 100.0);
    let origin = rect.min - egui::vec2(placed.x as f32, placed.y as f32) / 100.0 * scale;
    move |at: egui::Pos2| origin + at.to_vec2() * scale
}

/// The points after `via` of the entry `wire {name} via …` of `text`.
fn via_of(text: &str, name: &str) -> Vec<(i64, i64)> {
    let line =
        text.lines().find_map(|line| line.trim().strip_prefix(&format!("wire {name} via "))).unwrap_or_else(|| panic!("no `wire {name}`:\n{text}"));
    line.split(") (")
        .map(|point| {
            let (x, y) = point.trim_matches(|c| c == '(' || c == ')').split_once(", ").unwrap();
            (x.parse().unwrap(), y.parse().unwrap())
        })
        .collect()
}

/// A click on `x`, one on the canvas of the function, one in the body of the `for`, one on the constant input of `s`: the
/// wire replaces the constant, with a bend in each frame, in one step that undo takes back whole.
#[test]
fn a_wire_by_clicks_is_written_with_a_bend_in_each_frame_in_one_step() {
    let mut harness = harness(fake_with(&[("/p/main.lcf", LOOPED)]));
    steps(&mut harness, 4);
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let to_screen = screen_of(&harness, "s", "s, core.add");
    let unit = |port: &labcraft_diagram::Port| egui::pos2(port.x as f32, port.y as f32) / 100.0;
    let x = drawing.ports.iter().find(|port| port.name == "x" && !port.input).unwrap();
    let input = drawing.ports.iter().find(|port| port.name == "s.b" && port.input).unwrap();
    let looped = drawing.placed.iter().find(|placed| placed.name == "y").unwrap();
    let body = drawing.bodies.iter().position(|body| body.owner == drawing.placed.iter().position(|placed| placed.name == "y")).unwrap();
    // Left of the `for`, on the canvas of the function; in its body, left of `s` and below it.
    let outside = egui::pos2(looped.x as f32 / 100.0 - 40.0, unit(input).y + 64.0);
    let inside = egui::pos2(unit(input).x - 40.0, unit(input).y + 64.0);
    click_at(&mut harness, to_screen(unit(x)), egui::Modifiers::NONE);
    click_at(&mut harness, to_screen(outside), egui::Modifiers::NONE);
    click_at(&mut harness, to_screen(inside), egui::Modifiers::NONE);
    harness.input_mut().events.push(egui::Event::PointerMoved(to_screen(unit(input))));
    steps(&mut harness, 2);
    shot(&mut harness, "wire-by-clicks-preview");
    click_at(&mut harness, to_screen(unit(input)), egui::Modifiers::NONE);
    steps(&mut harness, 4);
    let text = text_of(&harness, "/p/main.lcf");
    assert!(text.contains("        s = core.add(v, x)\n"), "{text}");
    // Each bend on the grid of 8 of its frame, where it was clicked.
    let near = |via: &[(i64, i64)], body: usize, at: egui::Pos2| {
        let origin = drawing.bodies[body].origin;
        let &[(vx, vy)] = via else { panic!("one bend: {via:?}") };
        assert!(vx % 8 == 0 && vy % 8 == 0, "{via:?}");
        let (px, py) = ((origin.0 as f32 / 100.0 + vx as f32), (origin.1 as f32 / 100.0 + vy as f32));
        assert!((px - at.x).abs() <= 4.0 && (py - at.y).abs() <= 4.0, "{via:?} for {at:?}");
    };
    near(&via_of(&text, "x -> y"), 0, outside);
    // The canonical form names the input only when the value reaches the node by several wires (spec 11).
    near(&via_of(&text, "x -> s"), body, inside);
    harness.state().host.session.borrow_mut().execute("history.undo", &json!({})).unwrap();
    assert_eq!(text_of(&harness, "/p/main.lcf"), LOOPED);
}

/// A click on `x`, then on the input of `y` that takes a number, after one on the order terminal that `y` does not have
/// yet: `after: x`, whatever the type of `x` (#349); Escape before the end writes nothing.
#[test]
fn a_wire_by_clicks_on_the_order_terminal_writes_the_first_after_and_escape_writes_nothing() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let to_screen = screen_of(&harness, "a", "a, core.mul");
    let unit = |port: &labcraft_diagram::Port| egui::pos2(port.x as f32, port.y as f32) / 100.0;
    let x = drawing.ports.iter().find(|port| port.name == "x" && !port.input).unwrap();
    let after = drawing.ports.iter().find(|port| port.latent && port.name == "y.after").expect("the `after:` that `y` would have");
    click_at(&mut harness, to_screen(unit(x)), egui::Modifiers::NONE);
    harness.input_mut().events.push(egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    });
    steps(&mut harness, 2);
    click_at(&mut harness, to_screen(unit(after)), egui::Modifiers::NONE);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/main.lcf"), MAIN);
    click_at(&mut harness, to_screen(unit(x)), egui::Modifiers::NONE);
    harness.input_mut().events.push(egui::Event::PointerMoved(to_screen(unit(after))));
    steps(&mut harness, 2);
    shot(&mut harness, "first-after-preview");
    click_at(&mut harness, to_screen(unit(after)), egui::Modifiers::NONE);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/main.lcf"), MAIN.replace("y = core.add(a, 1.0)", "y = core.add(a, 1.0, after: x)"));
}

/// A click on the output of `a`, one on the canvas, then a right-click there: the list of what takes the wire, and
/// `core.abs` chosen falls there, wired, its bend kept, in one step (notation 2.7, "The list").
#[test]
fn the_list_opened_from_a_wire_by_clicks_keeps_its_bend() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    let (from, _) = canvas_element(&harness, "output result of a, f64");
    let bend = from + egui::vec2(40.0, 120.0);
    click_at(&mut harness, from, egui::Modifiers::NONE);
    click_at(&mut harness, bend, egui::Modifiers::NONE);
    let there = bend + egui::vec2(80.0, 40.0);
    harness.input_mut().events.push(egui::Event::PointerMoved(there));
    steps(&mut harness, 1);
    click_with(&mut harness, there, egui::PointerButton::Secondary, egui::Modifiers::NONE);
    assert!(harness.query_by_label("core.abs").is_some(), "the list holds what takes the wire");
    type_then_enter(&mut harness, "abs");
    let text = text_of(&harness, "/p/main.lcf");
    let body = text.split("\nlayout {").next().unwrap_or_default();
    assert_eq!(body, MAIN.replace("    y = core.add(a, 1.0)\n", "    abs = core.abs(a)\n    y = core.add(a, 1.0)\n"));
    assert_eq!(via_of(&text, "a -> abs").len(), 1, "{text}");
    undo(&mut harness);
    assert_eq!(text_of(&harness, "/p/main.lcf"), MAIN, "one step");
}
