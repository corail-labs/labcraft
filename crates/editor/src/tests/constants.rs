//! Constants from the canvas (#280; notation 2.6, "Constant…" of the menu of an input, Enter on an input in focus, and
//! the drag from the dot right of a box; 2.7, "Moving" and "Size"). What is expected is worked out by hand from those
//! rules: the field opens with the constant as the file writes it, the default, or nothing; a wire from the dot dropped
//! on a second input names the constant after the input it came from, or `constant` for a name of one letter as `b`,
//! puts it where the box was on the grid of 8, and wires both inputs, the first one replacing its constant.

use super::*;

const TWO: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64, flag: bool) -> (y: f64, z: f64) {\n    a = core.add(x, 1.0)\n    b = core.mul(x, 2.0)\n    y = a\n    z = b\n}\n";

fn index_of(drawing: &Drawing, name: &str) -> usize {
    drawing.ports.iter().position(|port| port.name == name && port.input).unwrap_or_else(|| panic!("no input {name}"))
}

/// The box of the constant of the input `name`, in units, read from the shapes of the drawing and not through the editor:
/// the closed shape in `pill.fill` of its node, whatever its form (notation 2.7), that lies left of its terminal and level
/// with it (3.2).
fn pill_of(drawing: &Drawing, name: &str) -> Rect {
    let port = drawing.ports.get(index_of(drawing, name)).unwrap();
    let point = port_of(drawing, name, true);
    drawing
        .groups
        .iter()
        .filter(|group| group.placed == port.placed)
        .flat_map(|group| &group.shapes)
        .filter_map(|shape| match shape {
            labcraft_diagram::Shape::Rect { paint, .. } | labcraft_diagram::Shape::Poly { paint, closed: true, .. }
                if paint.fill_token() == Some("pill.fill") =>
            {
                Some(box_of(shape))
            }
            _ => None,
        })
        .filter(|capsule| capsule.max.x <= point.x && capsule.y_range().contains(point.y))
        .min_by(|a, b| (point.x - a.max.x).total_cmp(&(point.x - b.max.x)))
        .unwrap_or_else(|| panic!("no pill left of {name}"))
}

/// What a shape takes, in units.
pub(super) fn box_of(shape: &labcraft_diagram::Shape) -> Rect {
    let (x0, y0, x1, y1) = labcraft_diagram::extent(shape);
    Rect::from_min_max(Pos2::new(x0 as f32, y0 as f32) / 100.0, Pos2::new(x1 as f32, y1 as f32) / 100.0)
}

/// "Constant…" opens the field of the double-click on any input of a node: the constant it holds, empty on a wired one;
/// none on an output.
#[test]
fn the_field_of_an_input_opens_on_what_it_holds() {
    let drawn = drawing(TWO, &ViewState::default());
    let field = |name: &str| fields::input_field(&drawn, index_of(&drawn, name)).map(|(kind, text, ..)| (kind, text));
    assert_eq!(field("a.b"), Some((FieldKind::Constant { to: "a.b".to_owned(), held: true }, "1.0".to_owned())));
    assert_eq!(field("a.a"), Some((FieldKind::Constant { to: "a.a".to_owned(), held: false }, String::new())));
    let output = drawn.ports.iter().position(|port| port.name == "a" && !port.input).unwrap();
    assert!(fields::input_field(&drawn, output).is_none());
    // The field opens where the pill is.
    let (.., at, _) = fields::input_field(&drawn, index_of(&drawn, "a.b")).unwrap();
    assert_eq!(at, pill_of(&drawn, "a.b").min);
}

/// Enter on an input in focus that holds a constant opens its field; on a wired one it selects the wire instead.
#[test]
fn enter_on_an_input_in_focus_opens_its_field() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(TWO, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let b = showing(&selecting(&["b"], &[], &[]));
    // The focus comes with a click on `b`, Enter takes it to its first input, `b.a`, and Down to `b.b`.
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &b);
    click_with(&ctx, &mut canvas, centre_of(&drawn, "b"), 0.05, egui::Modifiers::NONE, &b);
    frame_shown(&ctx, &mut canvas, 0.2, vec![key(egui::Key::Enter, egui::Modifiers::NONE)], &b);
    frame_shown(&ctx, &mut canvas, 0.3, vec![key(egui::Key::ArrowDown, egui::Modifiers::NONE)], &b);
    assert_eq!(canvas.port_focus(), Some(("b.b".to_owned(), true)));
    let (_, _, intents) = frame_shown(&ctx, &mut canvas, 0.4, vec![key(egui::Key::Enter, egui::Modifiers::NONE)], &b);
    assert!(intents.is_empty(), "{intents:?}");
    assert_eq!(
        canvas.field.as_ref().map(|field| (field.kind.clone(), field.text.clone())),
        Some((FieldKind::Constant { to: "b.b".to_owned(), held: true }, "2.0".to_owned()))
    );
}

/// A drag from the dot right of the box of `a.b` (3 right of it, notation 2.7) to `b.b` asks for the named constant
/// `constant = 1.0` (`b` says nothing) that feeds both; dropped on the empty canvas or on its own input, nothing.
#[test]
fn a_pill_dragged_to_a_second_input_makes_a_named_constant() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(TWO, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let none = Shown::default();
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &none);
    let pill = pill_of(&drawn, "a.b");
    // Where the pill was, on the grid of 8 of the frame of the function.
    let origin = drawn.bodies.first().map_or((0, 0), |body| body.origin);
    let snap = |value: f32, origin: i64| ((value - origin as f32 / 100.0) / 8.0).round() as i64 * 8;
    let at = (snap(pill.min.x, origin.0), snap(pill.min.y, origin.1));
    let dot = Pos2::new(pill.max.x + 3.0, pill.center().y);
    let intents = drag_with(&ctx, &mut canvas, (dot, port_of(&drawn, "b.b", true)), 0.2, &none);
    let expected = Intent::NamedConstant {
        value: "1.0".to_owned(),
        name: "constant".to_owned(),
        at,
        within: InFrame::default(),
        first: ("a.b".to_owned(), None),
        second: Some(("b.b".to_owned(), None)),
        size: None,
        replace: true,
        accept_mismatch: false,
    };
    assert_eq!(intents, vec![expected]);
    canvas.cancel_wire();
    // To the wired input `a.a`: it replaces the wire.
    let intents = drag_with(&ctx, &mut canvas, (dot, port_of(&drawn, "a.a", true)), 1.0, &none);
    assert!(
        matches!(intents.as_slice(), [Intent::NamedConstant { second, replace: true, .. }] if *second == Some(("a.a".to_owned(), None))),
        "{intents:?}"
    );
    canvas.cancel_wire();
    // Nowhere: nothing is written, and the node does not move.
    let intents = drag_with(&ctx, &mut canvas, (dot, dot + Vec2::new(0.0, 200.0)), 2.0, &none);
    assert!(intents.is_empty(), "{intents:?}");
    // Back on its own input: nothing.
    let intents = drag_with(&ctx, &mut canvas, (dot, port_of(&drawn, "a.b", true)), 3.0, &none);
    assert!(intents.iter().all(|intent| !matches!(intent, Intent::NamedConstant { .. })), "{intents:?}");
}

/// A right-click on the pill of a constant, outside the box of its node, opens the menu of that node on that input, so
/// that "Constant…" is there (the reflex of the owner, 2026-11-29).
#[test]
fn a_right_click_on_a_pill_opens_the_menu_of_its_input() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(TWO, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let none = Shown::default();
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &none);
    let at = pill_of(&drawn, "a.b").center();
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE };
    frame_shown(&ctx, &mut canvas, 0.1, vec![egui::Event::PointerMoved(at), button(true)], &none);
    frame_shown(&ctx, &mut canvas, 0.15, vec![button(false)], &none);
    let port = index_of(&drawn, "a.b");
    assert_eq!(canvas.context_port, Some(port));
    assert_eq!(canvas.context, drawn.ports.get(port).and_then(|found| found.placed));
}

/// A double click anywhere on the pill of a constant opens its field, also on its far end, more than 8 units from the
/// terminal; just left of the pill, on the empty canvas, nothing opens (#351).
#[test]
fn a_double_click_anywhere_on_a_pill_opens_its_field() {
    let text = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    y = core.add(x, 1234567.125)\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let pill = pill_of(&drawn, "y.b");
    let terminal = port_of(&drawn, "y.b", true);
    let far = Pos2::new(pill.min.x + 2.0, pill.center().y);
    assert!(far.distance(terminal) > 8.0, "the far end of the pill is {} from its terminal", far.distance(terminal));
    let (ctx, mut canvas) = canvas_of(&drawn);
    double_click(&ctx, &mut canvas, far, 0.2);
    assert_eq!(
        canvas.field.as_ref().map(|field| (field.kind.clone(), field.text.clone())),
        Some((FieldKind::Constant { to: "y.b".to_owned(), held: true }, "1234567.125".to_owned()))
    );
    let (ctx, mut canvas) = canvas_of(&drawn);
    double_click(&ctx, &mut canvas, Pos2::new(pill.min.x - 6.0, pill.center().y), 0.2);
    assert!(canvas.field.is_none());
}

const IN_ARM: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64, on: bool) -> (y: f64) {\n    y = match on {\n        true => {\n            s = core.add(x, 1.5)\n            yield s\n        }\n        false => yield x\n    }\n}\n";

/// Inside a structure, the pill is over the frame of that structure: a double click on it still opens its field, and a
/// right-click the menu of its node, not of the structure.
#[test]
fn a_pill_inside_a_structure_is_its_input_not_the_structure() {
    let drawn = drawing(IN_ARM, &ViewState::default());
    let pill = pill_of(&drawn, "s.b");
    let (ctx, mut canvas) = canvas_of(&drawn);
    double_click(&ctx, &mut canvas, pill.center(), 0.2);
    assert_eq!(canvas.field.as_ref().map(|field| field.kind.clone()), Some(FieldKind::Constant { to: "s.b".to_owned(), held: true }));
    let (ctx, mut canvas) = canvas_of(&drawn);
    let at = pill.center();
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE };
    frame_with(&ctx, &mut canvas, 0.1, vec![egui::Event::PointerMoved(at), button(true)]);
    frame_with(&ctx, &mut canvas, 0.15, vec![button(false)]);
    let port = index_of(&drawn, "s.b");
    assert_eq!(canvas.context_port, Some(port));
    assert_eq!(canvas.context, drawn.ports.get(port).and_then(|found| found.placed));
}

/// Enter on a wired input in focus selects its wire, as before: the field is for the other inputs (notation 2.6).
#[test]
fn enter_on_a_wired_input_in_focus_selects_its_wire() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(TWO, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let b = showing(&selecting(&["b"], &[], &[]));
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &b);
    click_with(&ctx, &mut canvas, centre_of(&drawn, "b"), 0.05, egui::Modifiers::NONE, &b);
    frame_shown(&ctx, &mut canvas, 0.2, vec![key(egui::Key::Enter, egui::Modifiers::NONE)], &b);
    assert_eq!(canvas.port_focus(), Some(("b.a".to_owned(), true)));
    let (_, _, intents) = frame_shown(&ctx, &mut canvas, 0.3, vec![key(egui::Key::Enter, egui::Modifiers::NONE)], &b);
    assert!(matches!(intents.as_slice(), [Intent::Select(_)]), "{intents:?}");
    assert!(canvas.field.is_none());
}

/// The inputs of a structure take no constant from the canvas (decision of the owner, 2026-11-29): the initial value of
/// a carry has no "Constant…", and its pill is not dragged.
#[test]
fn the_inputs_of_a_structure_take_no_constant_from_the_canvas() {
    let text = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    y = for i in 0..10, carry s = 0.0 {\n        next s = core.add(s, x)\n    }\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let carry = index_of(&drawn, "y.s");
    assert!(matches!(drawn.ports.get(carry).map(|port| &port.holds), Some(labcraft_diagram::Holds::Constant(_))));
    assert!(fields::input_field(&drawn, carry).is_none());
    let port = drawn.ports.get(carry).unwrap();
    assert!(!fields::takes_constant(&drawn, port));
    // Its pill, left of its terminal, is no pill that a drag takes.
    let point = port_of(&drawn, "y.s", true);
    assert!(fields::pill_under(&drawn, point - Vec2::new(12.0, 0.0), &|_| true).is_none());
}

/// A pill inside an arm dropped on an input outside the structure: refused, and why; nothing is written, since the
/// constant would leave the arm and give the `match` an output (commands.md 6.7).
#[test]
fn a_pill_dropped_outside_its_structure_is_refused() {
    let text = "labcraft 1\n\nuse core\n\nfn main(x: f64, on: bool) -> (y: f64, z: f64) {\n    y = match on {\n        true => {\n            s = core.add(x, 1.5)\n            yield s\n        }\n        false => yield x\n    }\n    z = core.mul(x, 3.0)\n}\n";
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(text, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let none = Shown::default();
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &none);
    let pill = pill_of(&drawn, "s.b");
    let dot = Pos2::new(pill.max.x + 3.0, pill.center().y);
    let intents = drag_with(&ctx, &mut canvas, (dot, port_of(&drawn, "z.b", true)), 0.2, &none);
    assert!(matches!(intents.as_slice(), [Intent::Say(text)] if text.contains("does not see")), "{intents:?}");
    // Its box taken into the frame of the function: there, its input sees it (decision of the owner, 2026-12-17).
    let below = drawn.placed.iter().map(|node| node.y + node.height).max().unwrap_or_default() as f32 / 100.0;
    let intents = drag_with(&ctx, &mut canvas, (pill.center(), Pos2::new(pill.center().x, below + 40.0)), 1.0, &none);
    assert!(
        matches!(intents.as_slice(), [Intent::NamedConstant { within, second: None, first, .. }]
            if *within == InFrame::default() && first.0 == "s.b"),
        "{intents:?}"
    );
    // The box of `z.b`, in the frame of the function, taken into the arm: its input would not see it there.
    canvas.cancel_move();
    let arm = drawn.ports.get(index_of(&drawn, "s.b")).map(|port| port.body).unwrap();
    let inside = drawn.bodies.get(arm).map(|body| Pos2::new(body.origin.0 as f32, body.origin.1 as f32) / 100.0).unwrap();
    let z = pill_of(&drawn, "z.b");
    let intents = drag_with(&ctx, &mut canvas, (z.center(), inside + Vec2::new(4.0, 4.0)), 2.0, &none);
    assert!(matches!(intents.as_slice(), [Intent::Say(text)] if text.contains("frame of its node")), "{intents:?}");
}

/// Zoomed out, the reach of a terminal covers its box: a press inside it still takes the box, off its terminal.
#[test]
fn zoomed_out_a_press_inside_a_pill_takes_the_pill() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(TWO, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    let zoom = 0.25;
    canvas.set_viewport(zoom, Vec2::ZERO);
    let none = Shown::default();
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &none);
    let screen = |unit: Pos2| (unit.to_vec2() * zoom).to_pos2();
    let pill = pill_of(&drawn, "a.b");
    // The right end of the capsule, within 24 units of the terminal: the reach of a terminal at 25 %.
    let press = Pos2::new(pill.max.x - 1.0, pill.center().y);
    assert!(press.distance(port_of(&drawn, "a.b", true)) < 24.0);
    let intents = drag_with(&ctx, &mut canvas, (screen(press), screen(port_of(&drawn, "b.b", true))), 0.2, &none);
    assert!(matches!(intents.as_slice(), [Intent::NamedConstant { second: None, .. }]), "{intents:?}");
}

/// Notation 2.7: a boolean is a toggle, without a text to point at. Its whole box takes the gestures all the same: a
/// double-click changes it, on a terminal, named, or the default of an input of the function, with no field (decision of
/// the owner, 2026-12-17); a drag from its dot takes it to a second input.
#[test]
fn a_toggle_takes_the_gestures_of_a_constant() {
    let text = "labcraft 1\n\nuse core\n\nfn main(on: bool = true, x: bool) -> (y: bool, z: bool, w: bool) {\n    spare = false\n    y = core.and(x, true)\n    z = core.or(on, x)\n    w = core.or(spare, x)\n}\n";
    let drawn = drawing(text, &ViewState::default());
    // What a double-click writes, with no field open.
    let opened = |at: Pos2| {
        let (ctx, mut canvas) = canvas_of(&drawn);
        let intents = double_click(&ctx, &mut canvas, at, 0.1);
        assert!(canvas.field.is_none());
        intents.into_iter().find_map(|intent| match intent {
            Intent::Write { kind, text } => Some((kind, text)),
            _ => None,
        })
    };
    // By its knob, on its right, and by its end on the left.
    let inline = drawn.ports.get(index_of(&drawn, "y.b")).and_then(|port| port.constant).map(fields::units).unwrap();
    assert_eq!(inline.size(), Vec2::new(24.0, 12.0));
    for at in [inline.right_center() - Vec2::new(5.0, 0.0), inline.left_center() + Vec2::new(2.0, 0.0)] {
        assert_eq!(opened(at), Some((FieldKind::Constant { to: "y.b".to_owned(), held: true }, "false".to_owned())));
    }
    let spare = drawn.placed.iter().find(|node| node.name == "spare").and_then(|node| node.constant).map(fields::units).unwrap();
    assert_eq!(opened(spare.center()), Some((FieldKind::NamedConstant { constant: "spare".to_owned() }, "true".to_owned())));
    let default = drawn.ports.iter().find(|port| port.frame && port.caption == "on").and_then(|port| port.constant).map(fields::units).unwrap();
    assert_eq!(opened(default.center()), Some((FieldKind::TerminalDefault { terminal: "input on".to_owned() }, "false".to_owned())));
    let (ctx, mut canvas) = canvas_of(&drawn);
    let dot = Pos2::new(inline.max.x + 3.0, inline.center().y);
    let intents = drag_with(&ctx, &mut canvas, (dot, port_of(&drawn, "z.b", true)), 0.2, &Shown::default());
    assert!(matches!(intents.as_slice(), [Intent::NamedConstant { value, .. }] if value == "true"), "{intents:?}");
}

/// Notation 2.7: a double-click on a box with an arrow asks the host for the list of its values, of the type of its input
/// or of the error categories, and opens no field: an enumeration (`Mode.Fast` on `pick`), `none` on the `err` of an
/// `errors.raise_if`, the category of an `errors.make`, which has no terminal and is written on `b.category`.
#[test]
fn a_double_click_on_a_box_with_an_arrow_asks_for_its_values() {
    let main = "labcraft 1\n\nuse errors\n\nfn main(late: bool) -> (m: Mode, a: error, b: error) {\n    m = pick(Mode.Fast)\n    \
                a = errors.raise_if(late, io.timeout, \"late\", none)\n    b = errors.make(io.timeout)\n}\n";
    let pick = "labcraft 1\n\nfn pick(mode: Mode) -> (y: Mode) {\n    y = mode\n}\n";
    let mode = "labcraft 1\n\ntype Mode = enum { Fast, Slow }\n";
    let drawn = drawing_of(&[("main.lcf", main), ("pick.lcf", pick), ("Mode.lct", mode)], &ViewState::default());
    let asked = |at: Pos2| {
        let (ctx, mut canvas) = canvas_of(&drawn);
        let intents = double_click(&ctx, &mut canvas, at, 0.1);
        assert!(canvas.field.is_none());
        intents.into_iter().find_map(|intent| match intent {
            Intent::PickConstant { kind, ty, category, current, at: None } => Some((kind, ty, category, current)),
            _ => None,
        })
    };
    let constant = |to: &str| FieldKind::Constant { to: to.to_owned(), held: true };
    assert_eq!(asked(pill_of(&drawn, "m.mode").center()), Some((constant("m.mode"), "Mode".to_owned(), false, "Mode.Fast".to_owned())));
    assert_eq!(asked(pill_of(&drawn, "a.err").center()), Some((constant("a.err"), "error".to_owned(), false, "none".to_owned())));
    let category = drawn.placed.iter().find(|node| node.name == "b").and_then(|node| node.category.clone()).unwrap();
    assert_eq!((category.text.as_str(), category.to.as_str()), ("io.timeout", "b.category"));
    assert_eq!(asked(fields::units(category.area).center()), Some((constant("b.category"), String::new(), true, "io.timeout".to_owned())));
}

/// A call whose inputs take what is picked and never typed, none of them written: `mode` left to its default
/// `Mode.Slow`, `on` to `true`, `err` to `none`, `gear` a hole; `low` is a number left to its default.
const PICKED: [(&str, &str); 3] = [
    ("main.lcf", "labcraft 1\n\nfn main() -> (m: Mode) {\n    m = pick(?)\n}\n"),
    (
        "pick.lcf",
        "labcraft 1\n\nfn pick(gear: Mode, mode: Mode = Mode.Slow, on: bool = true, low: f64 = 2.0, err: error = none) -> (y: Mode) {\n    y = mode\n}\n",
    ),
    ("Mode.lct", "labcraft 1\n\ntype Mode = enum { Fast, Slow }\n"),
];

/// Notation 2.7: what is picked in a list is never typed, also where no box says it yet. A double-click on the dot of a
/// default or on a hole asks for the list of the values of its type, with the default as the value it has; a boolean too,
/// whose dot does not say what would change. A number keeps its field.
#[test]
fn a_dot_or_a_hole_asks_for_the_values_of_its_type() {
    let drawn = drawing_of(&PICKED, &ViewState::default());
    let constant = |to: &str| FieldKind::Constant { to: to.to_owned(), held: false };
    let asked = |to: &str| {
        let (ctx, mut canvas) = canvas_of(&drawn);
        let intents = double_click(&ctx, &mut canvas, port_of(&drawn, to, true), 0.1);
        let picked = intents.into_iter().find_map(|intent| match intent {
            Intent::PickConstant { kind, ty, category: false, current, at: None } => Some((kind, ty, current)),
            _ => None,
        });
        (picked, canvas.field.map(|field| (field.kind, field.text)))
    };
    for (to, ty, current) in [("m.gear", "Mode", ""), ("m.mode", "Mode", "Mode.Slow"), ("m.on", "bool", "true"), ("m.err", "error", "none")] {
        assert_eq!(asked(to), (Some((constant(to), ty.to_owned(), current.to_owned())), None), "{to}");
    }
    // The hole by the middle of its box too, the `?` that one sees, away from its terminal.
    let hole = drawn.ports.get(index_of(&drawn, "m.gear")).and_then(|port| port.constant).map(fields::units).unwrap();
    assert!(hole.center().distance(port_of(&drawn, "m.gear", true)) > 8.0);
    let (ctx, mut canvas) = canvas_of(&drawn);
    let intents = double_click(&ctx, &mut canvas, hole.center(), 0.1);
    assert!(intents.iter().any(|intent| matches!(intent, Intent::PickConstant { kind, .. } if *kind == constant("m.gear"))), "{intents:?}");
    assert_eq!(asked("m.low"), (None, Some((constant("m.low"), "2.0".to_owned()))));
}

/// Notation 2.7: an input of a primitive that takes any type takes that of the input wired beside it (spec 3.5), so its
/// list: `core.eq` beside a `Mode`, the input left out, and `core.and` beside a boolean, a hole written. Beside a number,
/// the field.
#[test]
fn an_input_settled_by_another_asks_for_the_values_of_its_type() {
    let source =
        "labcraft 1\n\nuse core\n\nfn main(m: Mode, c: bool, x: f64) -> () {\n    e = core.eq(m)\n    a = core.and(c, ?)\n    g = core.eq(x)\n}\n";
    let drawn = drawing_of(&[("main.lcf", source), PICKED[2]], &ViewState::default());
    let asked = |to: &str| {
        let (ctx, mut canvas) = canvas_of(&drawn);
        let intents = double_click(&ctx, &mut canvas, port_of(&drawn, to, true), 0.1);
        let ty = intents.into_iter().find_map(|intent| match intent {
            Intent::PickConstant { ty, .. } => Some(ty),
            _ => None,
        });
        (ty, canvas.field.is_some())
    };
    assert_eq!(asked("e.b"), (Some("Mode".to_owned()), false));
    assert_eq!(asked("a.b"), (Some("bool".to_owned()), false));
    assert_eq!(asked("g.b"), (None, true));
}

/// Notation 2.6 and 2.7: Enter on an input in focus opens what the double-click does, the list for what is picked, under the
/// input and not at the pointer; on a boolean that is written, its list, since Enter does not say that it changes it.
#[test]
fn enter_on_an_input_in_focus_asks_for_its_values() {
    let drawn = drawing_of(&PICKED, &ViewState::default());
    let (ctx, mut canvas) = canvas_of(&drawn);
    let mode = index_of(&drawn, "m.mode");
    canvas.port_focus = Some(mode);
    ctx.memory_mut(|memory| memory.request_focus(egui::Id::NULL));
    let shown = Shown::default();
    let enter = || vec![key(egui::Key::Enter, egui::Modifiers::NONE)];
    let asked = |intents: Vec<Intent>| {
        intents.into_iter().find_map(|intent| match intent {
            Intent::PickConstant { kind: FieldKind::Constant { to, held }, ty, current, at: Some(at), .. } => Some((to, held, ty, current, at)),
            _ => None,
        })
    };
    click(&ctx, &mut canvas, centre_of(&drawn, "m"), 0.1);
    canvas.port_focus = Some(mode);
    let (to, held, ty, current, at) = asked(frame_shown(&ctx, &mut canvas, 0.5, enter(), &shown).2).unwrap();
    assert_eq!((to.as_str(), held, ty.as_str(), current.as_str()), ("m.mode", false, "Mode", "Mode.Slow"));
    assert!(at.distance(port_of(&drawn, "m.mode", true)) < 40.0, "{at:?}");
    assert!(canvas.field.is_none());
    // `and` of two booleans, the second written: a double-click changes it, Enter lists its values.
    let text = "labcraft 1\n\nuse core\n\nfn main(x: bool) -> (y: bool) {\n    y = core.and(x, true)\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let (ctx, mut canvas) = canvas_of(&drawn);
    click(&ctx, &mut canvas, centre_of(&drawn, "y"), 0.1);
    canvas.port_focus = Some(index_of(&drawn, "y.b"));
    let (to, held, ty, current, _) = asked(frame_shown(&ctx, &mut canvas, 0.5, enter(), &shown).2).unwrap();
    assert_eq!((to.as_str(), held, ty.as_str(), current.as_str()), ("y.b", true, "bool", "true"));
}

/// The field in place is as wide as its text, 8 for a character and 24 more, whatever the field before it was: the one of
/// `1.0` first, 64 wide, then a text of 34 characters.
#[test]
fn a_field_is_as_wide_as_its_text() {
    let long = "\"CONFIGURE:VOLTAGE:DC 10, 0.00001\"";
    let text = format!(
        "labcraft 1\n\nuse core\nuse string\n\nfn main(x: f64) -> (y: f64, line: string) {{\n    y = core.add(x, 1.0)\n    line = string.concat({long}, \"A\")\n}}\n"
    );
    let drawn = drawing(&text, &ViewState::default());
    let (ctx, mut canvas) = canvas_of(&drawn);
    let id = egui::Id::unique("labcraft-field-in-place");
    let mut width = |to: &str, time: f64| {
        double_click(&ctx, &mut canvas, pill_of(&drawn, to).center(), time);
        for step in 1..4 {
            frame_shown(&ctx, &mut canvas, time + 0.3 + f64::from(step) * 0.1, Vec::new(), &Shown::default());
        }
        let width = ctx.memory(|memory| memory.area_rect(id)).map(|area| area.width()).unwrap();
        canvas.close_field();
        width
    };
    assert!(width("y.b", 0.1) < 100.0);
    let wide = width("line.parts.0", 2.0);
    assert!(wide >= long.chars().count() as f32 * 8.0 + 24.0, "{wide}");
}

/// Notation 2.6: a click on the box of an inline constant gives its terminal the focus, what Delete clears, and selects
/// nothing (decision of the owner, 2026-12-17).
#[test]
fn a_click_on_a_constant_gives_its_terminal_the_focus() {
    let drawn = drawing(TWO, &ViewState::default());
    let (ctx, mut canvas) = canvas_of(&drawn);
    click(&ctx, &mut canvas, pill_of(&drawn, "a.b").center(), 0.1);
    assert_eq!(canvas.constant_in_focus().as_deref(), Some("a.b"));
    assert!(canvas.field.is_none());
}

/// Notation 2.7, "Moving": the box of `a.b` dragged 40 down goes off its terminal, a named constant `constant` (`b` says
/// nothing) whose box lands where it was dropped: its corner 2 above the box, which a node of 16 holds in its middle, on the
/// grid of 8 of the frame of the function. Moved less than 8, nothing.
#[test]
fn a_box_dragged_off_its_terminal_makes_a_named_constant() {
    let drawn = Arc::new(drawing(TWO, &ViewState::default()));
    let (ctx, mut canvas) = canvas_of(&drawn);
    let none = Shown::default();
    let pill = pill_of(&drawn, "a.b");
    let origin = drawn.bodies.first().map_or((0, 0), |body| body.origin);
    let snap = |value: f32, origin: i64| ((value - origin as f32 / 100.0) / 8.0).round() as i64 * 8;
    let at = (snap(pill.min.x, origin.0), snap(pill.min.y + 40.0 - 2.0, origin.1));
    let intents = drag_with(&ctx, &mut canvas, (pill.center(), pill.center() + Vec2::new(0.0, 40.0)), 0.2, &none);
    let expected = Intent::NamedConstant {
        value: "1.0".to_owned(),
        name: "constant".to_owned(),
        at,
        within: InFrame::default(),
        first: ("a.b".to_owned(), None),
        second: None,
        size: None,
        replace: false,
        accept_mismatch: false,
    };
    assert_eq!(intents, vec![expected]);
    canvas.cancel_move();
    let intents = drag_with(&ctx, &mut canvas, (pill.center(), pill.center() + Vec2::new(5.0, 6.0)), 1.0, &none);
    assert!(intents.is_empty(), "{intents:?}");
}

const HOMES: &str = "labcraft 1\n\nuse time\n\nfn main() -> (err: error) {\n    duration = 200 ms\n    limit = 1 s\n    \
                     e1 = time.wait(duration)\n    err = time.wait(limit, err: e1)\n}\n";

/// Notation 2.7, "Moving": `duration`, which only `e1.duration` reads and whose name nobody chose, dragged to within 8 of
/// the box it would have there goes back onto it: its value written there, the constant deleted. `limit`, a name chosen,
/// is only moved (decision of the owner, 2026-12-17).
#[test]
fn a_constant_brought_near_its_terminal_goes_back_onto_it() {
    let drawn = Arc::new(drawing(HOMES, &ViewState::default()));
    let node = |name: &str| drawn.placed.iter().find(|node| node.name == name).unwrap();
    // The move that puts its box on the one it would have on its terminal: right edges and middles together.
    let home_by = |name: &str| {
        let (found, home) = (node(name), node("duration").home.clone().unwrap().area);
        let boxed = fields::units(found.constant.unwrap());
        let home = fields::units(home);
        (boxed.center(), Vec2::new(home.max.x - boxed.max.x, home.center().y - boxed.center().y))
    };
    let (ctx, mut canvas) = canvas_of(&drawn);
    let none = Shown::default();
    let (from, by) = home_by("duration");
    let intents = drag_with(&ctx, &mut canvas, (from, from + by + Vec2::new(5.0, -6.0)), 0.2, &none);
    let expected = Intent::PutBack { constant: "duration".to_owned(), to: "e1.duration".to_owned(), value: "200 ms".to_owned() };
    assert_eq!(intents.last(), Some(&expected), "{intents:?}");
    canvas.cancel_move();
    assert!(node("limit").home.is_none());
    let (from, _) = home_by("limit");
    let intents = drag_with(&ctx, &mut canvas, (from, from + Vec2::new(0.0, 24.0)), 1.0, &none);
    assert!(intents.iter().any(|intent| matches!(intent, Intent::Move { .. })), "{intents:?}");
    assert!(!intents.iter().any(|intent| matches!(intent, Intent::PutBack { .. })), "{intents:?}");
}

/// Notation 2.7, "Size": the corner of a text dragged 20 right and 16 down gives a box by steps of 8, from 12 high to 32
/// (28, to the nearest step); on a terminal it becomes a named constant where its box stands; named, `node.resize`.
#[test]
fn the_corner_of_a_text_enlarges_it() {
    let inline = "labcraft 1\n\nuse string\n\nfn main() -> (line: string) {\n    line = string.concat(\"MEAS:VOLT:DC?\", \"A\")\n}\n";
    let drawn = Arc::new(drawing(inline, &ViewState::default()));
    let (ctx, mut canvas) = canvas_of(&drawn);
    let none = Shown::default();
    let area = drawn.ports.get(index_of(&drawn, "line.parts.0")).and_then(|port| port.constant).map(fields::units).unwrap();
    let width = ((area.width() + 20.0) / 8.0).round() as i64 * 8;
    let origin = drawn.bodies.first().map_or((0, 0), |body| body.origin);
    let snap = |value: f32, origin: i64| ((value - origin as f32 / 100.0) / 8.0).round() as i64 * 8;
    let press = area.max - Vec2::new(1.0, 1.0);
    let intents = drag_with(&ctx, &mut canvas, (press, press + Vec2::new(20.0, 16.0)), 0.2, &none);
    assert!(
        matches!(intents.as_slice(), [Intent::NamedConstant { size: Some(size), second: None, at, first, .. }]
            if *size == (width, 32) && *at == (snap(area.min.x, origin.0), snap(area.min.y, origin.1)) && first.0 == "line.parts.0"),
        "{intents:?}"
    );
    let named =
        "labcraft 1\n\nuse string\n\nfn main() -> (line: string) {\n    parts = \"MEAS:VOLT:DC?\"\n    line = string.concat(parts, \"A\")\n}\n";
    let drawn = Arc::new(drawing(named, &ViewState::default()));
    let (ctx, mut canvas) = canvas_of(&drawn);
    let area = drawn.placed.iter().find(|node| node.name == "parts").and_then(|node| node.constant).map(fields::units).unwrap();
    let width = ((area.width() + 20.0) / 8.0).round() as i64 * 8;
    let press = area.max - Vec2::new(1.0, 1.0);
    let intents = drag_with(&ctx, &mut canvas, (press, press + Vec2::new(20.0, 16.0)), 0.2, &none);
    assert_eq!(intents, vec![Intent::ResizeConstant { constant: "parts".to_owned(), size: (width, 32) }]);
}

/// At half size, the reach of the dot (4 points, 8 units) would cover the terminal 8 units right of it: a press on the
/// terminal of `a.b` draws a wire from the input, not from the dot; a corner let go where it was pressed writes nothing.
#[test]
fn the_dot_and_the_corner_keep_to_their_place() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(TWO, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    let zoom = 0.5;
    canvas.set_viewport(zoom, Vec2::ZERO);
    let none = Shown::default();
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &none);
    let screen = |unit: Pos2| (unit.to_vec2() * zoom).to_pos2();
    let intents = drag_with(&ctx, &mut canvas, (screen(port_of(&drawn, "a.b", true)), screen(port_of(&drawn, "b", false))), 0.2, &none);
    assert!(!intents.iter().any(|intent| matches!(intent, Intent::NamedConstant { .. })), "{intents:?}");
    let text = "labcraft 1\n\nuse string\n\nfn main() -> (line: string) {\n    line = string.concat(\"MEAS:VOLT:DC?\", \"A\")\n}\n";
    let drawn = Arc::new(drawing(text, &ViewState::default()));
    let (ctx, mut canvas) = canvas_of(&drawn);
    let area = drawn.ports.get(index_of(&drawn, "line.parts.0")).and_then(|port| port.constant).map(fields::units).unwrap();
    let press = area.max - Vec2::new(1.0, 1.0);
    let intents = drag_with(&ctx, &mut canvas, (press, press + Vec2::new(2.0, 1.0)), 0.2, &none);
    assert!(intents.is_empty(), "{intents:?}");
}

/// Point 5 of scenario 4 (notation 2.7, "What stays in its place"): the template of a `string.format` and an error
/// category are text of the call; a drag on them moves nothing, and the status bar says why.
#[test]
fn the_text_of_a_call_stays_in_its_place() {
    let main = "labcraft 1\n\nuse errors\nuse string\n\nfn main(x: f64) -> (line: string, b: error) {\n    \
                line = string.format(\"V={v}\", v: x)\n    b = errors.make(io.timeout)\n}\n";
    let drawn = Arc::new(drawing(main, &ViewState::default()));
    let none = Shown::default();
    let template = drawn.ports.iter().find(|port| !port.never.is_empty()).and_then(|port| port.constant).map(fields::units).unwrap();
    let category =
        drawn.placed.iter().find(|node| node.name == "b").and_then(|node| node.category.clone()).map(|found| fields::units(found.area)).unwrap();
    for (area, said) in [(template, "template"), (category, "category")] {
        let (ctx, mut canvas) = canvas_of(&drawn);
        let intents = drag_with(&ctx, &mut canvas, (area.center(), area.center() + Vec2::new(0.0, 40.0)), 0.2, &none);
        assert!(matches!(intents.as_slice(), [Intent::Say(text)] if text.contains(said)), "{intents:?}");
    }
}

/// The strokes drawn in the corner of a box take a press, not only its tip: a drag from the middle of the last one, 6 units
/// inside the corner of an enlarged array on each side, enlarges it.
#[test]
fn the_strokes_of_a_corner_take_it() {
    let drawn = Arc::new(drawing(ARRAY, &ViewState::default()));
    let (ctx, mut canvas) = canvas_of(&drawn);
    let area = drawn.placed.iter().find(|node| node.name == "k").and_then(|node| node.constant).map(fields::units).unwrap();
    let press = area.max - Vec2::new(6.0, 6.0);
    let intents = drag_with(&ctx, &mut canvas, (press, press + Vec2::new(16.0, 16.0)), 0.2, &Shown::default());
    assert_eq!(intents, vec![Intent::ResizeConstant { constant: "k".to_owned(), size: (96, 80) }]);
}

const ARRAY: &str =
    "labcraft 1\n\nfn main() -> (y: [f64]) {\n    k = [1.0, 2.0, 3.0]\n    y = k\n}\n\nlayout {\n    node k at (40, 32) size (80, 64)\n}\n";

/// Notation 2.7, "Size": in an enlarged array, a double-click on the second element opens a field on it alone, on `k.1`,
/// with `2.0`; a click on the `+` under the box opens the field of a fourth element, at the place 3, empty.
#[test]
fn an_element_of_an_enlarged_array_has_its_field_and_the_plus_adds_one() {
    let drawn = Arc::new(drawing(ARRAY, &ViewState::default()));
    let node = drawn.placed.iter().find(|node| node.name == "k").unwrap();
    let area = fields::units(node.constant.unwrap());
    // The second line of 16, from the top of the box.
    let (ctx, mut canvas) = canvas_of(&drawn);
    double_click(&ctx, &mut canvas, Pos2::new(area.center().x, area.min.y + 16.0 + 8.0), 0.1);
    let field = canvas.field.as_ref().map(|field| (field.kind.clone(), field.text.clone()));
    assert_eq!(field, Some((FieldKind::Element { to: "k.1".to_owned() }, "2.0".to_owned())));
    // The `+`, a square of 10, 2 under the left of the box.
    let (ctx, mut canvas) = canvas_of(&drawn);
    click_with(&ctx, &mut canvas, Pos2::new(area.min.x + 5.0, area.max.y + 7.0), 0.1, egui::Modifiers::NONE, &Shown::default());
    let field = canvas.field.as_ref().map(|field| (field.kind.clone(), field.text.clone()));
    assert_eq!(field, Some((FieldKind::AddElement { array: "k".to_owned(), place: 3 }, String::new())));
}

/// Notation 2.7: an element does what its shape says, as any constant: a double-click on `false` of an enlarged array of
/// booleans changes it, with no field, and its `+` asks for the list of `bool`, with none either; the `+` of an array
/// whose field is open opens nothing, so that the click writes that field first.
#[test]
fn an_element_does_what_its_shape_says() {
    let text = "labcraft 1\n\nfn main() -> (y: [bool]) {\n    k = [true, false]\n    y = k\n}\n\nlayout {\n    node k at (40, 32) size (80, 48)\n}\n";
    let drawn = Arc::new(drawing(text, &ViewState::default()));
    let area = drawn.placed.iter().find(|node| node.name == "k").and_then(|node| node.constant).map(fields::units).unwrap();
    let (ctx, mut canvas) = canvas_of(&drawn);
    let intents = double_click(&ctx, &mut canvas, Pos2::new(area.center().x, area.min.y + 24.0), 0.1);
    assert!(canvas.field.is_none());
    assert!(intents.contains(&Intent::Write { kind: FieldKind::Element { to: "k.1".to_owned() }, text: "true".to_owned() }), "{intents:?}");
    let (ctx, mut canvas) = canvas_of(&drawn);
    let (_, intents) = click_with(&ctx, &mut canvas, Pos2::new(area.min.x + 5.0, area.max.y + 7.0), 0.1, egui::Modifiers::NONE, &Shown::default());
    assert!(canvas.field.is_none());
    let kind = FieldKind::AddElement { array: "k".to_owned(), place: 2 };
    let added = Intent::PickConstant { kind, ty: "bool".to_owned(), category: false, current: String::new(), at: None };
    assert!(intents.contains(&added), "{intents:?}");
    let drawn = Arc::new(drawing(ARRAY, &ViewState::default()));
    let area = drawn.placed.iter().find(|node| node.name == "k").and_then(|node| node.constant).map(fields::units).unwrap();
    let (ctx, mut canvas) = canvas_of(&drawn);
    double_click(&ctx, &mut canvas, Pos2::new(area.center().x, area.min.y + 8.0), 0.1);
    let open = canvas.field.as_ref().map(|field| field.kind.clone());
    assert_eq!(open, Some(FieldKind::Element { to: "k.0".to_owned() }));
    canvas.open_add_element(&drawn, drawn.placed.iter().position(|node| node.name == "k").unwrap(), &mut Vec::new());
    assert_eq!(canvas.field.as_ref().map(|field| field.kind.clone()), open);
}
