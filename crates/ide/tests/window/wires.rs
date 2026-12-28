//! A wire by clicks in the window (scenario 5 of `docs/acceptance-0.8.0.md`, items 1, 2 and 6; notation 2.7). What is
//! expected is written by hand from notation 2.7, commands.md 9.11 and spec 5.3 and 11: the wire is one step, its line of
//! the program and a `wire … via` for each frame where a bend was clicked, `value -> structure` in the frame that it
//! crosses into a structure and `value -> node.input` in the frame of its reader, each point on the grid of 8 of its
//! frame; Escape writes nothing; a wire ended on the order terminal of a node that has none writes its `after:`.

use super::*;

use labcraft_engine::settings::CLICK_TERMINAL;

/// A `for` fixed and enlarged, so that its body has room for a bend below its node.
const LOOPED: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64, xs: [f64]) -> (y: [f64]) {\n    y = for v in xs {\n        s = core.add(v, 1.0)\n        collect s\n    }\n}\n\nlayout {\n    node y at (160, 40)\n    frame y size (320, 240)\n}\n";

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

/// Two clicks on `x`, one on the canvas of the function, one in the body of the `for`, one on the constant input of `s`: the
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
    start_wire_at(&mut harness, to_screen(unit(x)));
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

/// Two clicks on `x`, then one on the order terminal that `y` does not have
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
    start_wire_at(&mut harness, to_screen(unit(x)));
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
    start_wire_at(&mut harness, to_screen(unit(x)));
    harness.input_mut().events.push(egui::Event::PointerMoved(to_screen(unit(after))));
    steps(&mut harness, 2);
    shot(&mut harness, "first-after-preview");
    click_at(&mut harness, to_screen(unit(after)), egui::Modifiers::NONE);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/main.lcf"), MAIN.replace("y = core.add(a, 1.0)", "y = core.add(a, 1.0, after: x)"));
}

/// Two clicks on the output of `a`, one on the canvas, then a right-click there: the list of what takes the wire, and
/// `core.abs` chosen falls there, wired, its bend kept, in one step (notation 2.7, "The list").
#[test]
fn the_list_opened_from_a_wire_by_clicks_keeps_its_bend() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    let (from, _) = canvas_element(&harness, "output result of a, f64");
    let bend = from + egui::vec2(40.0, 120.0);
    start_wire_at(&mut harness, from);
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

/// A first click on a terminal only selects it (notation 2.6; decision of the owner, 2026-12-20): a click on another one
/// then wires nothing, and Delete takes away the wire that the input selected holds. With the setting "click on a
/// terminal" on `wire`, the two clicks wire it.
#[test]
fn a_click_on_a_terminal_then_on_another_wires_only_on_wire() {
    for (value, wires) in [(None, false), (Some("wire"), true), (Some("select"), false)] {
        let prefs = value.map_or_else(Prefs::default, |value| prefs_with(CLICK_TERMINAL, json!(value)));
        let mut harness = harness_with(fake(), prefs);
        steps(&mut harness, 4);
        let (output, _) = canvas_element(&harness, "output result of a, f64");
        let (input, _) = canvas_element(&harness, "input b of y, f64, constant 1.0");
        click_at(&mut harness, output, egui::Modifiers::NONE);
        click_at(&mut harness, input - egui::vec2(1.0, 0.0), egui::Modifiers::NONE);
        steps(&mut harness, 4);
        let wired = MAIN.replace("y = core.add(a, 1.0)", "y = core.add(a, a)");
        assert_eq!(text_of(&harness, "/p/main.lcf"), if wires { wired } else { MAIN.to_owned() }, "{value:?}");
    }
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    let (input, _) = canvas_element(&harness, "input a of y, wired from a");
    click_at(&mut harness, input, egui::Modifiers::NONE);
    shot(&mut harness, "terminal-selected");
    harness.key_press(egui::Key::Delete);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/main.lcf"), MAIN.replace("y = core.add(a, 1.0)", "y = core.add(?, 1.0)"));
}

/// A first click on the notch of a value selects it alone: Delete removes neither the structure nor the wire under it, nor the wire of
/// `x` to `z`, outside the `for`. A second click starts a wire, which Delete gives up, and the text stays too.
#[test]
fn delete_on_a_notch_selected_writes_nothing() {
    let of_a_match = "labcraft 1\n\nuse core\n\nfn main(x: f64, on: bool) -> (y: f64) {\n    y = match on {\n        true => {\n            a = core.abs(x)\n            yield a\n        }\n        false => yield 0.0\n    }\n}\n";
    let of_a_for = "labcraft 1\n\nuse core\n\nfn main(x: f64, xs: [f64]) -> (y: [f64], z: f64) {\n    y = for i in xs {\n        t = core.add(i, x)\n        collect t\n    }\n    z = core.abs(x)\n}\n";
    // The terminal inside of the square of a loop, 16 right of the one outside, takes the focus of a terminal; the one outside does not.
    let inside = Some(("x".to_owned(), false));
    for (text, node, label, right, focus) in
        [(of_a_match, "a", "a, core.abs", 0.0, None), (of_a_for, "z", "z, core.abs", 0.0, None), (of_a_for, "z", "z, core.abs", 16.0, inside)]
    {
        for clicks in [1, 2] {
            let mut harness = harness(fake_with(&[("/p/main.lcf", text)]));
            steps(&mut harness, 4);
            let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
            let to_screen = screen_of(&harness, node, label);
            let notch = drawing.ports.iter().find(|port| port.input && !port.frame && port.name.is_empty() && port.caption == "x").unwrap();
            for _ in 0..clicks {
                click_at(&mut harness, to_screen(egui::pos2(notch.x as f32, notch.y as f32) / 100.0 + egui::vec2(right, 0.0)), egui::Modifiers::NONE);
            }
            shot(&mut harness, &format!("notch-of-{node}-{right}-clicked-{clicks}"));
            let selected = selection(&harness);
            assert!(selected.nodes.is_empty() && selected.wires.is_empty() && selected.terminals.is_empty(), "{selected:?}");
            let (canvas, _) = harness.state_mut().ide.shown_canvas("main").unwrap();
            assert_eq!((canvas.port_focus(), canvas.wiring_by_clicks()), (focus.clone(), clicks == 2), "{label}, {right} right, {clicks} clicks");
            harness.key_press(egui::Key::Delete);
            steps(&mut harness, 4);
            assert_eq!(text_of(&harness, "/p/main.lcf"), text, "{label}, {right} right, {clicks} clicks");
        }
    }
}

/// With the setting "click on a terminal" on `wire`, one click on the notch of `x` starts a wire: Delete gives up that wire, and the wire
/// of `x` to `z`, outside the structure, stays.
#[test]
fn delete_on_a_wire_started_on_a_notch_by_one_click_writes_nothing() {
    let of_a_match = "labcraft 1\n\nuse core\n\nfn main(x: f64, on: bool) -> (y: f64, z: f64) {\n    y = match on {\n        true => {\n            a = core.abs(x)\n            yield a\n        }\n        false => yield 0.0\n    }\n    z = core.abs(x)\n}\n";
    let of_a_for = "labcraft 1\n\nuse core\n\nfn main(x: f64, xs: [f64]) -> (y: [f64], z: f64) {\n    y = for i in xs {\n        t = core.add(i, x)\n        collect t\n    }\n    z = core.abs(x)\n}\n";
    for (what, text) in [("a `match`", of_a_match), ("a `for`", of_a_for)] {
        let mut harness = harness_with(fake_with(&[("/p/main.lcf", text)]), prefs_with(CLICK_TERMINAL, json!("wire")));
        steps(&mut harness, 4);
        let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
        let to_screen = screen_of(&harness, "z", "z, core.abs");
        let notch = drawing.ports.iter().find(|port| port.input && !port.frame && port.name.is_empty() && port.caption == "x").unwrap();
        click_at(&mut harness, to_screen(egui::pos2(notch.x as f32, notch.y as f32) / 100.0), egui::Modifiers::NONE);
        assert!(harness.state_mut().ide.shown_canvas("main").unwrap().0.wiring_by_clicks(), "{what}: a wire under way");
        let selected = selection(&harness);
        harness.key_press(egui::Key::Delete);
        steps(&mut harness, 4);
        let found = text_of(&harness, "/p/main.lcf");
        assert!(found == text, "{what}, selected before Delete: {selected:?}, the text found:\n{found}");
    }
}
