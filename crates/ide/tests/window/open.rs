//! An open wire in the window (scenario 5 of `docs/acceptance-0.8.0.md`, items 3 and 4; notation 2.6 and 2.7). What is
//! expected is written by hand from notation 2.7, commands.md 9.11 and spec 11: a double-click on the empty canvas, a wire
//! started from an output, writes `wire value -> ? via … at …`, which `check` gives as `LC5025` and which the drawing of the
//! file draws again; two clicks on its end then one on an input write the wire with its bends and leaves no `?`; a click on its
//! line then Delete removes it; "Leave the wire open" at the bottom of the list leaves it where the list opened. Each is
//! one step.

use egui::Modifiers;

use super::*;

/// `MAIN` with an open wire of `x`, its end at (48, 160) and one bend at (16, 160), below its two nodes.
const LEFT_OPEN: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = core.mul(x, 2.0)\n    y = core.add(a, 1.0)\n}\n\nlayout {\n    wire x -> ? via (16, 160) at (48, 160)\n}\n";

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

/// A point of the frame of the function, `(x, y)` in units from its origin, in units of the drawing.
fn in_frame(harness: &Harness<'_, State>, (x, y): (i64, i64)) -> egui::Pos2 {
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let origin = drawing.bodies.first().map_or((0, 0), |body| body.origin);
    egui::pos2((origin.0 + x * 100) as f32 / 100.0, (origin.1 + y * 100) as f32 / 100.0)
}

/// A press and a release, twice in one frame, as a quick double-click gives them.
pub(super) fn double_click(harness: &mut Harness<'_, State>, at: egui::Pos2) {
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    harness.input_mut().events.extend([egui::Event::PointerMoved(at), button(true), button(false), button(true), button(false)]);
    steps(harness, 6);
}

/// Whether the drawing of the function shown draws an open wire.
fn draws_an_open_wire(harness: &Harness<'_, State>) -> bool {
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    drawing.groups.iter().any(|group| group.wire.as_ref().is_some_and(|wire| wire.open.is_some()))
}

/// The open wire of `value` in `text`: its line in `layout`.
fn open_line<'t>(text: &'t str, value: &str) -> Option<&'t str> {
    text.lines().map(str::trim).find(|line| line.starts_with(&format!("wire {value} -> ? ")))
}

/// Two clicks on the output of `a`, one on the canvas below, a double-click further on: the wire is left open, with the one
/// bend, `LC5025`, a run refused; the file drawn again draws it; undo takes it back whole.
#[test]
fn a_double_click_leaves_a_wire_open_which_check_reports_and_the_drawing_draws() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    let (from, _) = canvas_element(&harness, "output result of a, f64");
    start_wire_at(&mut harness, from);
    click_at(&mut harness, from + egui::vec2(40.0, 160.0), Modifiers::NONE);
    double_click(&mut harness, from + egui::vec2(120.0, 200.0));
    steps(&mut harness, 4);
    let text = text_of(&harness, "/p/main.lcf");
    let line = open_line(&text, "a").unwrap_or_else(|| panic!("no open wire of `a`:\n{text}"));
    assert_eq!(line.matches(" via ").count(), 1, "{line}");
    assert_eq!(line.split(" at ").next().unwrap_or_default().matches('(').count(), 1, "one bend: {line}");
    // The session checks the folder again when the app sees the file change, as its watcher does.
    harness.state().host.session.borrow_mut().files_changed();
    steps(&mut harness, 6);
    shot(&mut harness, "open-wire-left");
    assert!(codes(&harness).iter().any(|code| code.starts_with("LC5025")), "{:?}", codes(&harness));
    let run = harness.state().host.session.borrow_mut().execute("run.start", &json!({ "function": "main" }));
    let status = run.as_ref().ok().and_then(|report| report.get("status")).cloned();
    assert_eq!(status, Some(json!("refused")), "a run is refused: {run:?}");
    assert!(draws_an_open_wire(&harness));
    undo(&mut harness);
    assert_eq!(text_of(&harness, "/p/main.lcf"), MAIN, "one step");
}

/// Two clicks on the end of an open wire, then one on the constant input of `y`: the wire of `x`, its bend kept, and no `?` left,
/// in one step.
#[test]
fn a_click_on_its_end_then_on_an_input_wires_it_with_its_bends() {
    let mut harness = harness(fake_with(&[("/p/main.lcf", LEFT_OPEN)]));
    steps(&mut harness, 4);
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let to_screen = screen_of(&harness, "a", "a, core.mul");
    let input = drawing.ports.iter().find(|port| port.name == "y.b" && port.input).unwrap();
    let end = in_frame(&harness, (48, 160));
    start_wire_at(&mut harness, to_screen(end));
    harness.input_mut().events.push(egui::Event::PointerMoved(to_screen(egui::pos2(input.x as f32, input.y as f32) / 100.0)));
    steps(&mut harness, 2);
    shot(&mut harness, "open-wire-taken-up");
    click_at(&mut harness, to_screen(egui::pos2(input.x as f32, input.y as f32) / 100.0), Modifiers::NONE);
    steps(&mut harness, 4);
    let text = text_of(&harness, "/p/main.lcf");
    assert!(text.contains("    y = core.add(a, x)\n"), "{text}");
    assert!(!text.contains("-> ?"), "{text}");
    let line = text.lines().map(str::trim).find(|line| line.starts_with("wire x -> y")).unwrap_or_else(|| panic!("no route of `x`:\n{text}"));
    assert_eq!(line, "wire x -> y via (16, 160)");
    undo(&mut harness);
    assert_eq!(text_of(&harness, "/p/main.lcf"), LEFT_OPEN, "one step");
}

/// The same, to the output `y` of the function, which nothing gives yet: `a` is folded into `y` (notation 2.4), so the
/// wire is `y -> y` (spec 11), its bend kept, in one step (#884).
#[test]
fn an_open_wire_wired_to_an_output_of_the_function_keeps_its_bends() {
    const TO_OUTPUT: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = core.mul(x, 2.0)\n}\n\nlayout {\n    wire a -> ? via (16, 160) at (48, 160)\n}\n";
    let mut harness = harness(fake_with(&[("/p/main.lcf", TO_OUTPUT)]));
    steps(&mut harness, 4);
    let to_screen = screen_of(&harness, "a", "a, core.mul");
    let (output, _) = canvas_element(&harness, "output y, f64");
    let end = in_frame(&harness, (48, 160));
    start_wire_at(&mut harness, to_screen(end));
    harness.input_mut().events.push(egui::Event::PointerMoved(output));
    steps(&mut harness, 2);
    click_at(&mut harness, output, Modifiers::NONE);
    steps(&mut harness, 4);
    let text = text_of(&harness, "/p/main.lcf");
    assert!(text.contains("    y = core.mul(x, 2.0)\n"), "{text}");
    assert!(!text.contains("-> ?"), "{text}");
    let line = text.lines().map(str::trim).find(|line| line.starts_with("wire y -> y")).unwrap_or_else(|| panic!("no route of `y`:\n{text}"));
    assert_eq!(line, "wire y -> y via (16, 160)");
    undo(&mut harness);
    assert_eq!(text_of(&harness, "/p/main.lcf"), TO_OUTPUT, "one step");
}

/// A wire drawn from the output of `a`, with a click on the canvas for a bend, to the output `y` of the function, which
/// nothing gives yet: `a` is folded into `y` and the wire `y -> y` keeps its one bend, in one step (#884).
#[test]
fn a_wire_with_a_bend_to_an_output_of_the_function_keeps_it() {
    const UNBOUND: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = core.mul(x, 2.0)\n}\n";
    let mut harness = harness(fake_with(&[("/p/main.lcf", UNBOUND)]));
    steps(&mut harness, 4);
    let (from, _) = canvas_element(&harness, "output result of a, f64");
    let (output, _) = canvas_element(&harness, "output y, f64");
    start_wire_at(&mut harness, from);
    click_at(&mut harness, egui::pos2((from.x + output.x) / 2.0, from.y + 80.0), Modifiers::NONE);
    harness.input_mut().events.push(egui::Event::PointerMoved(output));
    steps(&mut harness, 2);
    click_at(&mut harness, output, Modifiers::NONE);
    steps(&mut harness, 4);
    let text = text_of(&harness, "/p/main.lcf");
    assert!(text.contains("    y = core.mul(x, 2.0)\n"), "{text}");
    let line = text.lines().map(str::trim).find(|line| line.starts_with("wire y -> y")).unwrap_or_else(|| panic!("no route of `y`:\n{text}"));
    assert_eq!(line.matches('(').count(), 1, "one bend: {line}");
    undo(&mut harness);
    assert_eq!(text_of(&harness, "/p/main.lcf"), UNBOUND, "one step");
}

/// A click on the line of an open wire selects it; Delete removes it.
#[test]
fn a_click_on_its_line_then_delete_removes_it() {
    let mut harness = harness(fake_with(&[("/p/main.lcf", LEFT_OPEN)]));
    steps(&mut harness, 4);
    let to_screen = screen_of(&harness, "a", "a, core.mul");
    let line = to_screen(in_frame(&harness, (32, 160)));
    click_at(&mut harness, line, Modifiers::NONE);
    steps(&mut harness, 2);
    harness.key_press(egui::Key::Delete);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/main.lcf"), MAIN);
}

/// From the output of `a`, a right-click on the canvas opens the list: "Leave the wire open", at its bottom, leaves it there.
#[test]
fn leave_the_wire_open_at_the_bottom_of_the_list_leaves_it_there() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    let (from, _) = canvas_element(&harness, "output result of a, f64");
    start_wire_at(&mut harness, from);
    let there = from + egui::vec2(80.0, 160.0);
    harness.input_mut().events.push(egui::Event::PointerMoved(there));
    steps(&mut harness, 1);
    click_with(&mut harness, there, egui::PointerButton::Secondary, Modifiers::NONE);
    shot(&mut harness, "open-wire-list");
    harness.get_by_label("Leave the wire open").click();
    steps(&mut harness, 4);
    let text = text_of(&harness, "/p/main.lcf");
    let line = open_line(&text, "a").unwrap_or_else(|| panic!("no open wire of `a`:\n{text}"));
    assert!(!line.contains(" via "), "{line}");
}

/// #885: the vertical of the wire from the node `o` to the output `o`, at 120, dragged to 200: the drop writes the one waypoint
/// at 200, and the wire is drawn there, across then down from its source (notation 2.2), in one step.
#[test]
fn a_drag_on_a_wire_to_the_output_with_the_name_of_its_node_moves_it() {
    const TO_OUTPUT: &str = "labcraft 1\n\nuse core\n\nfn main() -> (o: f64) {\n    o = core.mul(5, 2)\n}\n\nlayout {\n    frame size (328, 184)\n    node o at (56, 88)\n    wire o -> o via (120, 56)\n}\n";
    let mut harness = harness(fake_with(&[("/p/main.lcf", TO_OUTPUT)]));
    steps(&mut harness, 4);
    let verticals = |harness: &Harness<'_, State>| -> Vec<i64> {
        let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
        let origin = drawing.bodies[0].origin;
        let wire = drawing.groups.iter().find_map(|group| group.wire.as_ref().filter(|wire| wire.value == "o")).unwrap();
        wire.readers[0].1.windows(2).filter(|pair| pair[0].0 == pair[1].0).map(|pair| (pair[0].0 - origin.0) / 100).collect()
    };
    assert_eq!(verticals(&harness), [120]);
    let to_screen = screen_of(&harness, "o", "o, core.mul");
    let (from, to) = (to_screen(in_frame(&harness, (120, 80))), to_screen(in_frame(&harness, (200, 80))));
    drag(&mut harness, from, to, None);
    steps(&mut harness, 3);
    let text = text_of(&harness, "/p/main.lcf");
    assert!(text.contains("    wire o -> o via (200, 56)\n"), "{text}");
    // The session draws the file again, as the watcher of the app asks it to once a command wrote it.
    harness.state().host.session.borrow_mut().files_changed();
    steps(&mut harness, 10);
    assert_eq!(verticals(&harness), [200]);
    undo(&mut harness);
    assert_eq!(text_of(&harness, "/p/main.lcf"), TO_OUTPUT, "one step");
}

/// A drag on the vertical of its line, from 16 to 24: its bend moves with it, its end stays, in one step.
#[test]
fn a_drag_on_a_segment_of_its_line_moves_it() {
    let mut harness = harness(fake_with(&[("/p/main.lcf", LEFT_OPEN)]));
    steps(&mut harness, 4);
    let to_screen = screen_of(&harness, "a", "a, core.mul");
    let (from, to) = (to_screen(in_frame(&harness, (16, 120))), to_screen(in_frame(&harness, (24, 120))));
    drag(&mut harness, from, to, Some("open-wire-segment"));
    steps(&mut harness, 3);
    let text = text_of(&harness, "/p/main.lcf");
    assert_eq!(open_line(&text, "x"), Some("wire x -> ? via (24, 160) at (48, 160)"), "{text}");
    undo(&mut harness);
    assert_eq!(text_of(&harness, "/p/main.lcf"), LEFT_OPEN, "one step");
}
