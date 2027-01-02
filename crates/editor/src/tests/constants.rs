//! Constants from the canvas (#280; notation 2.6, "Constant…" of the menu of an input, Enter on an input in focus, and
//! the drag from the dot right of a box; 2.7, "Moving" and "Size"). What is expected is worked out by hand from those
//! rules: the field opens with the constant as the file writes it, the default, or nothing; a wire from the dot dropped
//! on a second input names the constant after the input it came from, or `constant` for a name of one letter as `b`,
//! puts it where the box was on the grid of 8, and wires both inputs, the first one replacing its constant.

use super::*;
use crate::menu::Target;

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
    assert_eq!(field("a.b"), Some((FieldKind::Constant { to: "a.b".to_owned(), arm: None, held: true }, "1.0".to_owned())));
    assert_eq!(field("a.a"), Some((FieldKind::Constant { to: "a.a".to_owned(), arm: None, held: false }, String::new())));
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
        Some((FieldKind::Constant { to: "b.b".to_owned(), arm: None, held: true }, "2.0".to_owned()))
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
        at: Some(at),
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
    let drawn = drawing(TWO, &ViewState::default());
    let (target, _) = menus::right_clicked(&drawn, pill_of(&drawn, "a.b").center());
    assert_eq!(target, Target::Port(index_of(&drawn, "a.b")));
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
        Some((FieldKind::Constant { to: "y.b".to_owned(), arm: None, held: true }, "1234567.125".to_owned()))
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
    assert_eq!(canvas.field.as_ref().map(|field| field.kind.clone()), Some(FieldKind::Constant { to: "s.b".to_owned(), arm: None, held: true }));
    let (target, _) = menus::right_clicked(&drawn, pill.center());
    assert_eq!(target, Target::Port(index_of(&drawn, "s.b")));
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
    assert!(matches!(intents.as_slice(), [Intent::Say(text)] if text.to_string().contains("does not see")), "{intents:?}");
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
    assert!(matches!(intents.as_slice(), [Intent::Say(text)] if text.to_string().contains("frame of its node")), "{intents:?}");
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
        assert_eq!(opened(at), Some((FieldKind::Constant { to: "y.b".to_owned(), arm: None, held: true }, "false".to_owned())));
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
    let constant = |to: &str| FieldKind::Constant { to: to.to_owned(), arm: None, held: true };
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
    let constant = |to: &str| FieldKind::Constant { to: to.to_owned(), arm: None, held: false };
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
            Intent::PickConstant { kind: FieldKind::Constant { to, held, .. }, ty, current, at: Some(at), .. } => Some((to, held, ty, current, at)),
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

/// Rule 3 of #778: in its box at 100 %, the field is as wide as its text, its right edge where the box ends: the box of
/// `1.0` as it is drawn; a text of 32 characters whole, at least 7.5 + 32 cells + 4, a cell of Hack 1233/2048 of its
/// size, 10. Under 10 points, at 50 %, the field over the box is as wide as its text, 8 for a character and 24 more.
#[test]
fn a_field_is_as_wide_as_its_text() {
    let long = "\"CONFIGURE:VOLTAGE:DC 10, 0.00001\"";
    let text = format!(
        "labcraft 1\n\nuse core\nuse string\n\nfn main(x: f64) -> (y: f64, line: string) {{\n    y = core.add(x, 1.0)\n    line = string.concat({long}, \"A\")\n}}\n"
    );
    let drawn = drawing(&text, &ViewState::default());
    let (ctx, mut canvas) = canvas_of(&drawn);
    let field = |canvas: &mut Canvas, to: &str, time: f64, id: &str| {
        let pill = pill_of(&drawn, to);
        let pill = Rect::from_min_max(canvas.screen_of(pill.min), canvas.screen_of(pill.max));
        double_click(&ctx, canvas, pill.center(), time);
        for step in 1..4 {
            frame_shown(&ctx, canvas, time + 0.3 + f64::from(step) * 0.1, Vec::new(), &Shown::default());
        }
        let area = ctx.memory(|memory| memory.area_rect(egui::Id::unique(id))).unwrap();
        canvas.close_field();
        (area, pill)
    };
    let inside = "labcraft-field-in-its-box";
    let (one, pill) = field(&mut canvas, "y.b", 0.1, inside);
    assert!((one.max.x - pill.max.x).abs() < 0.5 && (one.width() - pill.width()).abs() < 0.5, "{one:?} over {pill:?}");
    let (whole, pill) = field(&mut canvas, "line.parts.0", 2.0, inside);
    let inner = long.chars().count() as f32 - 2.0;
    assert!((whole.max.x - pill.max.x).abs() < 0.5, "{whole:?} over {pill:?}");
    assert!(whole.width() >= 7.5 + inner * 10.0 * 1233.0 / 2048.0 + 4.0 - 0.5, "{whole:?}");
    canvas.set_viewport(0.5, Vec2::ZERO);
    frame_with(&ctx, &mut canvas, 4.0, Vec::new());
    let (over, _) = field(&mut canvas, "line.parts.0", 5.0, "labcraft-field-in-place");
    assert!(over.width() >= inner * 8.0 + 24.0, "{over:?}");
}

/// Notation 2.6: a click on the box of an inline constant gives its terminal the focus, what Delete clears, and selects
/// nothing (decision of the owner, 2026-12-17).
#[test]
fn a_click_on_a_constant_gives_its_terminal_the_focus() {
    let drawn = drawing(TWO, &ViewState::default());
    let (ctx, mut canvas) = canvas_of(&drawn);
    click(&ctx, &mut canvas, pill_of(&drawn, "a.b").center(), 0.1);
    assert_eq!(canvas.constant_in_focus(), Some(("a.b".to_owned(), None)));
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
        at: Some(at),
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
    let expected = Intent::PutBack { constant: "duration".to_owned(), to: "e1.duration".to_owned(), arm: None, value: "200 ms".to_owned() };
    assert_eq!(intents.last(), Some(&expected), "{intents:?}");
    canvas.cancel_move();
    assert!(node("limit").home.is_none());
    let (from, _) = home_by("limit");
    let intents = drag_with(&ctx, &mut canvas, (from, from + Vec2::new(0.0, 24.0)), 1.0, &none);
    assert!(intents.iter().any(|intent| matches!(intent, Intent::Move { .. })), "{intents:?}");
    assert!(!intents.iter().any(|intent| matches!(intent, Intent::PutBack { .. })), "{intents:?}");
}

/// A function whose one constant, `duration`, an open wire leaves, beside the input that reads it.
const LEFT_OPEN: &str = "labcraft 1\n\nuse time\n\nfn main() -> (err: error) {\n    duration = 200 ms\n    err = time.wait(duration)\n}\n\n\
                         layout {\n    node duration at (0, 120)\n    wire duration -> ? at (220, 96)\n}\n";

/// Notation 2.7, "Moving": an open wire leaves `duration`, so the drag to the place that its box would have on its terminal, its
/// right edge 8 before a dot of 3, only moves the constant.
#[test]
fn a_constant_that_an_open_wire_leaves_is_only_moved() {
    let drawn = Arc::new(drawing(LEFT_OPEN, &ViewState::default()));
    let boxed = drawn.placed.iter().find(|node| node.name == "duration").and_then(|node| node.constant).map(fields::units).unwrap();
    let terminal = port_of(&drawn, "err.duration", true);
    let by = Vec2::new(terminal.x - 11.0 - boxed.max.x, terminal.y - boxed.center().y);
    let (ctx, mut canvas) = canvas_of(&drawn);
    let intents = drag_with(&ctx, &mut canvas, (boxed.center(), boxed.center() + by), 0.2, &Shown::default());
    assert!(intents.iter().any(|intent| matches!(intent, Intent::Move { nodes, .. } if *nodes == ["duration"])), "{intents:?}");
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
            if *size == (width, 32) && *at == Some((snap(area.min.x, origin.0), snap(area.min.y, origin.1))) && first.0 == "line.parts.0"),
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
    assert_eq!(intents, vec![Intent::ResizeConstant { constant: "parts".to_owned(), size: (width, 32), at: None }]);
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
        assert!(matches!(intents.as_slice(), [Intent::Say(text)] if text.to_string().contains(said)), "{intents:?}");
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
    assert_eq!(intents, vec![Intent::ResizeConstant { constant: "k".to_owned(), size: (96, 80), at: None }]);
}

/// A text of one line on a terminal, `line.parts.0`, and the same named, `parts`, its box 12 high.
const LINES: [&str; 2] = [
    "labcraft 1\n\nuse string\n\nfn main() -> (line: string) {\n    line = string.concat(\"MEAS:VOLT\", \"A\")\n}\n",
    "labcraft 1\n\nuse string\n\nfn main() -> (line: string) {\n    parts = \"MEAS:VOLT\"\n    line = string.concat(parts, \"A\")\n}\n\nlayout {\n    node parts at (80, 40)\n}\n",
];

/// The pointer over `at`, once the canvas has seen it there.
fn cursor_at(ctx: &egui::Context, canvas: &mut Canvas, at: Pos2) -> egui::CursorIcon {
    frame_shown(ctx, canvas, 0.2, vec![egui::Event::PointerMoved(at)], &Shown::default());
    let mut output = ctx.run_ui(input(0.3), |ui| {
        canvas.show(ui, Theme::Light, &Shown::default());
    });
    let cursor = output.platform_output.cursor_icon;
    output.shapes.clear();
    output.drop_without_applying_deltas();
    cursor
}

/// The box of the text of `LINES`, on its terminal or named.
fn line_box(drawn: &Drawing) -> Rect {
    let inline = drawn.ports.iter().find(|port| port.name == "line.parts.0" && port.enlarges).and_then(|port| port.constant);
    let named = || drawn.placed.iter().find(|node| node.name == "parts").and_then(|node| node.constant);
    fields::units(inline.or_else(named).unwrap())
}

/// Notation 2.7, "Size": the box of one line has two strokes, the outer one from (-8, -2) to (-2, -8) of its corner; a drag
/// from the middle or an end of either enlarges it, named or on its terminal, and does not move it (seen by the owner,
/// 2026-12-18). The pointer says it before.
#[test]
fn the_strokes_of_the_corner_of_one_line_take_it() {
    for text in LINES {
        let drawn = Arc::new(drawing(text, &ViewState::default()));
        let area = line_box(&drawn);
        assert_eq!(area.height(), 12.0);
        for off in [Vec2::new(5.0, 5.0), Vec2::new(8.0, 2.0), Vec2::new(2.0, 8.0), Vec2::new(3.5, 3.5)] {
            let (ctx, mut canvas) = canvas_of(&drawn);
            let press = area.max - off;
            let intents = drag_with(&ctx, &mut canvas, (press, press + Vec2::new(16.0, 16.0)), 0.2, &Shown::default());
            let sized = |intent: &Intent| matches!(intent, Intent::ResizeConstant { at: None, .. } | Intent::NamedConstant { size: Some(_), .. });
            assert!(intents.iter().any(sized) && !intents.iter().any(|intent| matches!(intent, Intent::Move { .. })), "{off:?}: {intents:?}");
            let (ctx, mut canvas) = canvas_of(&drawn);
            assert_eq!(cursor_at(&ctx, &mut canvas, press), egui::CursorIcon::ResizeNwSe, "{off:?}");
        }
    }
}

/// Notation 2.7, "Size": the left edge dragged 20 left gives a box wider by the steps of 8 that put the constant on the
/// grid, 16 high at least, its right edge where it was, so that its wire stays: `parts`, at (80, 40), goes to (64, 40),
/// since 80 - 20 = 60 is nearest 64, and its box is 16 wider. Dragged right, narrower, 16 wide at the least. Let go
/// within half a step, nothing; in the middle of the box, a move as before.
#[test]
fn the_left_edge_of_a_text_changes_its_width() {
    let [inline, named] = LINES;
    let drawn = Arc::new(drawing(named, &ViewState::default()));
    let area = line_box(&drawn);
    let width = area.width().round() as i64;
    let drag = |drawn: &Arc<Drawing>, press: Pos2, by: f32| {
        let (ctx, mut canvas) = canvas_of(drawn);
        drag_with(&ctx, &mut canvas, (press, press + Vec2::new(by, 3.0)), 0.2, &Shown::default())
    };
    let edge = area.left_center() + Vec2::new(2.0, 0.0);
    let sized = |at: (i64, i64), size: (i64, i64)| vec![Intent::ResizeConstant { constant: "parts".to_owned(), size, at: Some(at) }];
    // The name `parts`, of the input it feeds, is not drawn: the box starts where the constant is.
    assert_eq!(drag(&drawn, edge, -20.0), sized((64, 40), (width + 16, 16)));
    let most = (80 + width - 16).div_euclid(8) * 8;
    assert_eq!(drag(&drawn, edge, 500.0), sized((most, 40), (80 + width - most, 16)));
    let still = drag(&drawn, edge, 2.0);
    assert!(!still.iter().any(|intent| matches!(intent, Intent::ResizeConstant { .. } | Intent::Move { .. })), "{still:?}");
    let (ctx, mut canvas) = canvas_of(&drawn);
    assert_eq!(cursor_at(&ctx, &mut canvas, edge), egui::CursorIcon::ResizeHorizontal);
    let (ctx, mut canvas) = canvas_of(&drawn);
    assert_ne!(cursor_at(&ctx, &mut canvas, area.center()), egui::CursorIcon::ResizeHorizontal);
    assert!(drag(&drawn, area.center(), -20.0).iter().any(|intent| matches!(intent, Intent::Move { .. })));
    // On its terminal it becomes a named constant, its right edge where the box ended.
    let drawn = Arc::new(drawing(inline, &ViewState::default()));
    let area = line_box(&drawn);
    let origin = drawn.bodies.first().map_or((0, 0), |body| body.origin);
    let intents = drag(&drawn, area.left_center() + Vec2::new(2.0, 0.0), -20.0);
    let [Intent::NamedConstant { name, at: Some(at), size: Some(size), second: None, .. }] = intents.as_slice() else { panic!("{intents:?}") };
    let right = area.max.x - origin.0 as f32 / 100.0;
    assert_eq!((name.as_str(), at.0 % 8, at.1 % 8, size.1), ("parts", 0, 0, 16));
    assert!(((at.0 + size.0) as f32 - right).abs() <= 1.0, "{at:?} {size:?} {right}");
    assert!((area.min.x - origin.0 as f32 / 100.0 - 20.0 - at.0 as f32).abs() <= 4.0, "{at:?}");
}

/// Notation 2.6 and 2.7: a text has a corner and a dot, which do not take each other's press. Its box is 12 high: the dot,
/// 3 right of it, is 6 from its bottom, past the 4 around the corner that are its own.
#[test]
fn the_dot_of_a_text_starts_a_wire_beside_its_corner() {
    let drawn = Arc::new(drawing(LINES[0], &ViewState::default()));
    let area = line_box(&drawn);
    assert_eq!(area.height(), 12.0);
    let taken = |at: Pos2, reach: f32| lifting::handle_under(&drawn, at, reach, &|_| true, &|_| true);
    for reach in [2.0, 4.0, 8.0] {
        for up in [0.0, 1.5] {
            let found = taken(lifting::dot_of(area) - Vec2::new(0.0, up), reach);
            assert!(matches!(found, Some(lifting::Handle::Dot(..))), "{reach} {up}: {found:?}");
        }
        let found = taken(area.max + Vec2::splat(2.0), reach);
        assert!(matches!(found, Some(lifting::Handle::Size(lifting::Pull::Corner, ..))), "{reach}: {found:?}");
    }
}

/// Notation 2.7, "Size": an array on one line has no left edge to pull, since enlarged it has a line for each element;
/// once enlarged, it has one.
#[test]
fn an_array_has_a_left_edge_once_enlarged() {
    let edge = |source: &str| {
        let drawn = drawing(source, &ViewState::default());
        let node = drawn.placed.iter().find(|node| node.name == "k").unwrap();
        let area = fields::units(node.constant.unwrap());
        lifting::handle_under(&drawn, area.left_center() + Vec2::new(1.0, 0.0), 4.0, &|_| true, &|_| true)
    };
    assert!(matches!(edge(ARRAY), Some(lifting::Handle::Size(lifting::Pull::Left, ..))), "{:?}", edge(ARRAY));
    assert_eq!(edge(&ARRAY.replace(" size (80, 64)", "")), None);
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

/// The entry "Attach to its input" of the menu of a named constant (notation 2.6), hovered then clicked: what the canvas
/// paints meanwhile, its tooltip among it, and what the click asks for. The constant by the line that writes it.
fn attach(text: &str, line: &str) -> (Vec<String>, Vec<Intent>) {
    let drawn = drawing(text, &ViewState::default());
    let at = text.lines().position(|found| found.trim() == line).map(|before| before + 1);
    let node = drawn.placed.iter().find(|node| Some(node.line as usize) == at).unwrap_or_else(|| panic!("no node `{line}`:\n{text}"));
    let boxed = node.constant.map(fields::units).unwrap();
    let (menu, chosen) = gestures::menu_entry(&drawn, boxed.center(), "Attach");
    chosen.unwrap_or_else(|| panic!("no entry on `{line}`:\n{text}\n{menu:?}"))
}

/// A function whose body is `body`: `x` a number and `on` a boolean, `y` a number.
fn function(body: &str) -> String {
    format!("labcraft 1\n\nuse core\n\nfn main(x: f64, on: bool) -> (y: f64) {{\n{body}}}\n")
}

/// "Attach to its input" of `k = 1.5` is greyed in each `body`: its tooltip is `why`, and a click asks for nothing.
fn greyed(why: &str, bodies: &[&str]) {
    for body in bodies {
        let (hovered, intents) = attach(&function(body), "k = 1.5");
        assert!(hovered.iter().any(|said| said == why), "{body}\n{hovered:?}");
        assert_eq!(intents, Vec::new(), "{body}");
    }
}

/// `k = 1.5`, which `a` reads in an arm inside a loop, two bodies down. The loop writes `next s = {next}`, where `t` is what
/// the arms yield.
fn in_a_loop(next: &str) -> String {
    let arms = "            true => {\n                a = core.add(s, k)\n                yield a\n            }\n            false => yield s\n";
    format!("    k = 1.5\n    y = for i in 0..3, carry s = 0.5 {{\n        t = match on {{\n{arms}        }}\n        next s = {next}\n    }}\n")
}

/// Notation 2.6: two inputs read the constant, or an input and what its going would take away from: the `after:` of a call,
/// in another arm too, or in the loop around the arm that reads it, or a line that gives the constant a new name (R-4), read
/// or not.
#[test]
fn a_constant_that_several_read_is_not_attached() {
    greyed(
        "Several places read it: its value goes back on one alone",
        &[
            "    k = 1.5\n    a = core.add(x, k)\n    y = core.mul(a, k)\n",
            "    k = 1.5\n    a = core.add(x, k)\n    y = core.abs(a, after: k)\n",
            "    k = 1.5\n    d = k\n    a = core.add(x, k)\n    y = core.mul(a, d)\n",
            "    k = 1.5\n    d = k\n    y = core.add(x, k)\n",
            "    k = 1.5\n    y = match on {\n        true => {\n            a = core.add(x, k)\n            yield a\n        }\n        \
             false => {\n            b = core.abs(x, after: k)\n            yield b\n        }\n    }\n",
            &in_a_loop("core.abs(t, after: k)"),
        ],
    );
}

/// Notation 2.6: nothing reads the constant; nor where the `k` that an arm reads is its own (R-3).
#[test]
fn a_constant_that_nothing_reads_is_not_attached() {
    greyed(
        "Nothing reads it: it has no input to go back to",
        &[
            "    k = 1.5\n    y = core.add(x, 1.0)\n",
            "    k = 1.5\n    y = match on {\n        true => {\n            k = 2.5\n            a = core.add(x, k)\n            yield a\n        \
             }\n        false => yield x\n    }\n",
        ],
    );
}

const TAKES_NONE: &str = "What reads it, such as an output of the function, the header of a structure, an `after:`, an array written in a call \
                          or a line that gives it a new name, takes no constant";

/// Notation 2.6: what reads the constant takes none from the canvas: an output of the function, which the line of the constant
/// itself can bind, the header of a structure (what a `match` looks at, the end of a range), an `after:`, lines that give the
/// constant a new name (R-4), read or not.
#[test]
fn a_constant_whose_reader_takes_none_is_not_attached() {
    greyed(
        TAKES_NONE,
        &[
            "    k = 1.5\n    y = k\n",
            "    k = 1.5\n    y = core.abs(x, after: k)\n",
            "    k = 1.5\n    d = k\n    y = core.add(x, d)\n",
            "    k = 1.5\n    d = k\n    y = core.add(x, 1.0)\n",
            "    k = 1.5\n    d = k\n    e = k\n    y = core.add(x, 1.0)\n",
        ],
    );
    for (line, body) in [
        ("sel = true", "    sel = true\n    y = match sel {\n        true => yield x\n        false => yield 1.0\n    }\n"),
        ("y = 1.5", "    y = 1.5\n"),
        ("n = 3", "    n = 3\n    y = for i in 0..n, carry s = 0.5 {\n        next s = x\n    }\n"),
    ] {
        let (hovered, intents) = attach(&function(body), line);
        assert!(hovered.iter().any(|said| said == TAKES_NONE), "{body}\n{hovered:?}");
        assert_eq!(intents, Vec::new(), "{body}");
    }
}

/// Notation 2.6: an array written in a call or in a `yield` holds the constant, whose value would take the place of the whole
/// array; also one element alone, and an array whose text is above the limit of a field (`LITERAL_BYTES`, 4096).
#[test]
fn a_constant_inside_an_array_written_in_a_call_is_not_attached() {
    let sum = |values: &str| format!("labcraft 1\n\nuse array\n\nfn main() -> (y: f64) {{\n    k = 1.5\n    y = array.sum({values})\n}}\n");
    let long = format!("[k{}]", ", 2.0".repeat(1500));
    let arms = "labcraft 1\n\nfn main(on: bool) -> (y: [f64]) {\n    k = 1.5\n    y = match on {\n        true => yield [k, 2.0]\n        \
                false => yield [1.0]\n    }\n}\n";
    for text in [sum("[k, 2.0]"), sum("[k]"), sum(&long), arms.to_owned()] {
        let (hovered, intents) = attach(&text, "k = 1.5");
        assert!(hovered.iter().any(|said| said == TAKES_NONE), "{text}\n{hovered:?}");
        assert_eq!(intents, Vec::new(), "{text}");
    }
}

/// Notation 3.4: the constant of an argument that the callee does not have has nothing to edit. Enter on its terminal and a double-click
/// on its pill say it, and what Delete does. The constant of a field that the type does not have is edited as another.
#[test]
fn what_the_callee_does_not_have_is_said_and_opens_no_field() {
    let step = "labcraft 1\n\ntype Step = struct { low: f64 }\n";
    for (lines, input, said) in [
        ("y = core.mul(x, 0.5, wait: 30 s)", "y.wait", Some("`core.mul` has no input `wait`: Delete takes it away")),
        ("s = Step { low: x, middle: 1.0 }\n    y = s.low", "s.middle", None),
    ] {
        let main = format!("labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {{\n    {lines}\n}}\n");
        let drawn = drawing_of(&[("main.lcf", &main), ("Step.lct", step)], &ViewState::default());
        let port = index_of(&drawn, input);
        let pill = drawn.ports[port].constant.map(fields::units).expect("its pill").center();
        let expected: Vec<String> = said.map(str::to_owned).into_iter().collect();
        let says = |intents: Vec<Intent>| {
            let said = intents.into_iter().filter_map(|intent| if let Intent::Say(said) = intent { Some(said.to_string()) } else { None });
            said.collect::<Vec<_>>()
        };
        let (ctx, mut canvas) = canvas_of(&drawn);
        assert_eq!(says(double_click(&ctx, &mut canvas, pill, 0.2)), expected, "{lines}");
        assert_eq!(canvas.field_open(), said.is_none(), "{lines}");
        let (ctx, mut canvas) = canvas_of(&drawn);
        click(&ctx, &mut canvas, Pos2::new(1.0, 1.0), 0.1);
        canvas.port_focus = Some(port);
        let (_, _, intents) = frame_shown(&ctx, &mut canvas, 1.0, vec![key(egui::Key::Enter, egui::Modifiers::NONE)], &Shown::default());
        assert_eq!(says(intents), expected, "{lines}");
        assert_eq!(canvas.field_open(), said.is_none(), "{lines}");
    }
}

/// A named constant too long for a field (`LITERAL_BYTES`, 4096), whose text the drawing does not give, would be cut.
#[test]
fn a_constant_too_long_for_a_field_is_not_attached() {
    let line = format!("k = \"{}\"", "x".repeat(5000));
    let text = format!("labcraft 1\n\nuse string\n\nfn main(t: string) -> (y: string) {{\n    {line}\n    y = string.concat(t, k)\n}}\n");
    let (hovered, intents) = attach(&text, &line);
    assert!(hovered.iter().any(|said| *said == fields::cut_constant_why().to_string()), "{:?}", hovered.last());
    assert_eq!(intents, Vec::new());
}

/// "Detach the constant" of the menu of a right-click at `at`: what a click on it asks for; none without that entry.
fn detach(drawn: &Arc<Drawing>, at: Pos2) -> Option<Vec<Intent>> {
    let (menu, chosen) = gestures::menu_entry(drawn, at, "DetachConstant");
    assert!(menu.iter().any(|entry| entry.starts_with("OfNode ")), "the menu is open: {menu:?}");
    chosen.map(|(_, intents)| intents)
}

/// Notation 2.6: "Detach the constant" asks for the named constant that the drag of the box makes, named as the drag names
/// it, in the frame of its node, an arm too, and with no place.
#[test]
fn the_menu_detaches_the_constant_of_an_input() {
    let asked = |to: &str, value: &str, within: InFrame| {
        let first = (to.to_owned(), None);
        let (value, name) = (value.to_owned(), "constant".to_owned());
        vec![Intent::NamedConstant { value, name, at: None, within, first, second: None, size: None, replace: false, accept_mismatch: false }]
    };
    let drawn = drawing(TWO, &ViewState::default());
    assert_eq!(detach(&drawn, pill_of(&drawn, "a.b").center()), Some(asked("a.b", "1.0", InFrame::default())));
    let drawn = drawing(IN_ARM, &ViewState::default());
    let arm = InFrame { inside: Some("y".to_owned()), arm: Some("true".to_owned()) };
    assert_eq!(detach(&drawn, pill_of(&drawn, "s.b").center()), Some(asked("s.b", "1.5", arm)));
}

/// Notation 2.6: no "Detach the constant" on an input that holds no constant (a wire, a default), one too long for a field,
/// which none can write again, nor one of a structure, which no drag takes off its terminal (2.7, "Moving").
#[test]
fn the_menu_detaches_nothing_where_no_drag_does() {
    let drawn = drawing(TWO, &ViewState::default());
    assert_eq!(detach(&drawn, port_of(&drawn, "a.a", true)), None, "a wire");
    let drawn = drawing_of(&PICKED, &ViewState::default());
    assert_eq!(detach(&drawn, port_of(&drawn, "m.low", true)), None, "a default");
    let text = format!("labcraft 1\n\nuse string\n\nfn main(t: string) -> (y: string) {{\n    y = string.concat(t, \"{}\")\n}}\n", "x".repeat(5000));
    let drawn = drawing(&text, &ViewState::default());
    let at = port_of(&drawn, "y.parts.1", true);
    assert!(gestures::menu_entry(&drawn, at, "RemoveConstant").1.is_some(), "it holds a constant");
    assert_eq!(detach(&drawn, at), None, "a constant too long for a field");
    let drawn = drawing(&function("    y = match on {\n        true => yield 1.5\n        false => yield x\n    }\n"), &ViewState::default());
    let at = drawn.ports.iter().find(|port| port.name == "y" && port.arm == "true").and_then(|port| port.constant).map(fields::units).unwrap();
    assert!(gestures::menu_entry(&drawn, at.center(), "RemoveConstant").1.is_some(), "it holds a constant");
    assert_eq!(detach(&drawn, at.center()), None, "a `yield`");
}

/// Notation 2.6: "Attach to its input" asks for what the drop of the constant on its terminal does, a name chosen or not, a
/// size or not; the `yield` that reads it, with its arm; an input in a body inside, or in a body inside that one.
#[test]
fn the_menu_attaches_a_constant_to_the_input_that_reads_it() {
    let asked = |constant: &str, to: &str, arm: Option<&str>, value: &str| {
        let (constant, to, arm, value) = (constant.to_owned(), to.to_owned(), arm.map(str::to_owned), value.to_owned());
        vec![Intent::PutBack { constant, to, arm, value }]
    };
    assert_eq!(attach(HOMES, "duration = 200 ms").1, asked("duration", "e1.duration", None, "200 ms"));
    assert_eq!(attach(HOMES, "limit = 1 s").1, asked("limit", "err.duration", None, "1 s"));
    let sized = LINES[1].replace("at (80, 40)", "at (80, 40) size (120, 32)");
    assert_eq!(attach(&sized, "parts = \"MEAS:VOLT\"").1, asked("parts", "line.parts.0", None, "\"MEAS:VOLT\""));
    let arm = function("    k = 1.5\n    y = match on {\n        true => yield x\n        false => yield k\n    }\n");
    assert_eq!(attach(&arm, "k = 1.5").1, asked("k", "y", Some("false"), "1.5"));
    let body = "        true => {\n            a = core.add(x, k)\n            yield a\n        }\n        false => yield x\n    }\n";
    assert_eq!(attach(&function(&format!("    k = 1.5\n    y = match on {{\n{body}")), "k = 1.5").1, asked("k", "a.b", None, "1.5"));
    assert_eq!(attach(&function(&in_a_loop("t")), "k = 1.5").1, asked("k", "a.b", None, "1.5"));
    // An array on a line of its own is a node, with an input for each element (notation 3.3).
    let array = function("    k = 1.5\n    a = [x, k]\n    y = core.add(x, 1.0)\n");
    assert_eq!(attach(&array, "k = 1.5").1, asked("k", "a.1", None, "1.5"));
}

/// A function whose constant `duration` one input reads, where an arm gives its name to the wire of `w`: `read` is what the
/// call of that arm reads.
fn hidden(read: &str) -> String {
    format!(
        "labcraft 1\n\nuse time\n\nfn main(armed: bool, w: duration) -> (err: error) {{\n    duration = 200 ms\n    \
         e1 = time.wait(duration)\n    err = match armed {{\n        true => {{\n            duration = w\n            \
         e2 = time.wait({read}, err: e1)\n            yield e2\n        }}\n        false => yield e1\n    }}\n}}\n"
    )
}

/// Notation 2.6: in an arm, a line that gives a wire the name of the constant hides the constant there (R-3): what reads the
/// name in that arm does not read the constant, which goes back on its one input. A command names the constant by its line,
/// since two lines have its name (commands.md 9.2).
#[test]
fn a_constant_whose_name_an_arm_gives_to_a_wire_is_attached() {
    let asked = Intent::PutBack { constant: "@6".to_owned(), to: "e1.duration".to_owned(), arm: None, value: "200 ms".to_owned() };
    for read in ["duration", "1 s"] {
        assert_eq!(attach(&hidden(read), "duration = 200 ms").1, vec![asked.clone()], "{read}");
    }
}

/// Notation 2.6: an open wire leaves the constant, which stays; also where two bodies bind the name from which the wire starts
/// (`LC5006`). The reasons that another reader gives come first.
#[test]
fn a_constant_that_an_open_wire_leaves_is_not_attached() {
    let open = "\nlayout {\n    wire duration -> ? at (220, 96)\n}\n";
    let why = "A wire of `duration` is left open: remove it first";
    for text in [LEFT_OPEN.to_owned(), format!("{}{open}", hidden("duration"))] {
        let (hovered, intents) = attach(&text, "duration = 200 ms");
        assert!(hovered.iter().any(|said| said == why), "{text}\n{hovered:?}");
        assert_eq!(intents, Vec::new(), "{text}");
    }
    let unread = LEFT_OPEN.replace("time.wait(duration)", "time.wait(1 s)");
    let (hovered, _) = attach(&unread, "duration = 200 ms");
    assert!(hovered.iter().any(|said| said == "Nothing reads it: it has no input to go back to"), "{hovered:?}");
}

/// An input that reads a name which is an input and an output of the function reads the input (R-2), beside the line `err = e1`,
/// which gives its wire to the output.
#[test]
fn a_name_that_is_an_input_and_an_output_is_read_from_the_input() {
    let main = "labcraft 1\n\nuse time\n\nfn main(err: error) -> (err: error) {\n    e1 = time.wait(1 s, err: err)\n    err = e1\n}\n";
    let drawn = drawing(main, &ViewState::default());
    let reader = drawn.ports.iter().find(|port| port.input && port.name == "e1.err").unwrap();
    let source = crate::wiring::source_of(&drawn, reader).and_then(|at| drawn.ports.get(at)).unwrap();
    assert_eq!((source.name.as_str(), source.placed), ("err", None));
}

/// Notation 2.6: another node than a named constant has no "Attach to its input", nor has the hole of one not written yet.
#[test]
fn only_a_named_constant_is_attached() {
    for (body, name) in [("    y = core.add(x, 1.0)\n", "y"), ("    k = ?\n    y = core.add(x, k)\n", "k")] {
        let drawn = drawing(&function(body), &ViewState::default());
        let (menu, chosen) = gestures::menu_entry(&drawn, centre_of(&drawn, name), "Attach");
        assert!(menu.iter().any(|entry| entry == "Label"), "the menu is open: {menu:?}");
        assert!(chosen.is_none(), "{menu:?}");
    }
}

/// Notation 2.7 (#1466): the reason of a refused constant is a note with a background and a border, whole in the canvas and
/// never over the field: under it, above it at the bottom of the canvas. It goes once the user types again, and with Escape.
#[test]
fn the_reason_of_a_refused_constant_stays_whole_beside_its_field() {
    let text = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    y = core.add(x, 1.0)\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let reason = "\"abc\" is not a number that this input can have: write digits, with a point for the decimals, as in 2.5";
    let pill = pill_of(&drawn, "y.b");
    for zoom in [1.0, 2.0] {
        // Where the box is on the canvas, and whether the reason goes above it.
        for (right, bottom) in [(false, false), (true, false), (false, true), (true, true)] {
            let (ctx, mut canvas) = canvas_of(&drawn);
            let screen = ctx.content_rect();
            let x = if right { screen.max.x - 30.0 } else { screen.center().x };
            let y = if bottom { screen.max.y - 30.0 } else { screen.center().y };
            let start = canvas.screen_of(Pos2::ZERO).to_vec2();
            canvas.set_viewport(zoom, pill.center().to_vec2() - (Vec2::new(x, y) - start) / zoom);
            frame_with(&ctx, &mut canvas, 0.1, Vec::new());
            let at = canvas.screen_of(pill.center());
            double_click(&ctx, &mut canvas, at, 0.2);
            frame_with(&ctx, &mut canvas, 0.6, Vec::new());
            canvas.field_refused(says!("{reason}", reason = reason));
            frame_with(&ctx, &mut canvas, 0.7, Vec::new());
            let (shapes, _) = frame_with(&ctx, &mut canvas, 0.8, Vec::new());
            let field = ctx.memory(|memory| memory.area_rect(egui::Id::unique("labcraft-field-in-its-box"))).unwrap();
            let (clip, note) = note_of(&shapes, reason).expect("the reason, with its background");
            let case = format!("zoom {zoom}, right {right}, bottom {bottom}: {note:?}, field {field:?}, canvas {clip:?}");
            assert!(screen.contains_rect(clip) && clip.contains_rect(note), "{case}");
            assert!(!note.intersects(field), "{case}");
            assert_eq!(note.max.y <= field.min.y, bottom, "{case}");
            let gone = if right { egui::Event::Text("1".to_owned()) } else { key(egui::Key::Escape, egui::Modifiers::NONE) };
            frame_with(&ctx, &mut canvas, 0.9, vec![gone]);
            let (shapes, _) = frame_with(&ctx, &mut canvas, 1.0, Vec::new());
            assert_eq!(note_of(&shapes, reason), None, "{case}");
        }
    }
}

/// The clip and the background of the note that says `text`.
fn note_of(shapes: &[egui::epaint::ClippedShape], text: &str) -> Option<(Rect, Rect)> {
    let at = shapes.iter().position(|shape| matches!(&shape.shape, egui::Shape::Text(said) if said.galley.text() == text))?;
    let egui::Shape::Rect(back) = &shapes.get(at.checked_sub(1)?)?.shape else { return None };
    let egui::Shape::Text(said) = &shapes.get(at)?.shape else { return None };
    let whole = back.fill.is_opaque() && back.stroke.width > 0.0 && back.rect.contains_rect(said.visual_bounding_rect());
    whole.then_some((shapes.get(at)?.clip_rect, back.rect))
}
