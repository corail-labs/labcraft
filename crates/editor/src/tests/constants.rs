//! Constants from the canvas (#280; notation 2.6, "Constant…" of the menu of an input, Enter on an input in focus, and
//! the drag from a pill). What is expected is worked out by hand from those rules: the field opens with the constant as
//! the file writes it, the default, or nothing; a pill dropped on a second input names the constant after the input it
//! came from (N-14: `b` is taken by a node, so `b2`), puts it where the pill was on the grid of 8, and wires both
//! inputs, the first one replacing its constant.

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
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawn.clone(), false);
    assert!(canvas.edit_input(index_of(&drawn, "a.a")));
    assert_eq!(canvas.field.as_ref().map(|field| (field.kind.clone(), field.text.clone())), field("a.a"));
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

/// A drag from the pill of `a.b` to `b.b` asks for the named constant `b2 = 1.0` that feeds both; dropped on the
/// empty canvas or on its own input, nothing.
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
    let intents = drag_with(&ctx, &mut canvas, (pill.center(), port_of(&drawn, "b.b", true)), 0.2, &none);
    let expected = Intent::NamedConstant {
        value: "1.0".to_owned(),
        name: "b2".to_owned(),
        at,
        within: InFrame::default(),
        first: ("a.b".to_owned(), None),
        second: ("b.b".to_owned(), None),
        replace: true,
        accept_mismatch: false,
    };
    assert_eq!(intents, vec![expected]);
    canvas.cancel_wire();
    // To the wired input `a.a`: it replaces the wire.
    let intents = drag_with(&ctx, &mut canvas, (pill.center(), port_of(&drawn, "a.a", true)), 1.0, &none);
    assert!(
        matches!(intents.as_slice(), [Intent::NamedConstant { second, replace: true, .. }] if *second == ("a.a".to_owned(), None)),
        "{intents:?}"
    );
    canvas.cancel_wire();
    // Nowhere: nothing is written, and the node does not move.
    let intents = drag_with(&ctx, &mut canvas, (pill.center(), pill.center() + Vec2::new(0.0, 200.0)), 2.0, &none);
    assert!(intents.is_empty(), "{intents:?}");
    // Back on its own input: nothing.
    let intents = drag_with(&ctx, &mut canvas, (pill.center(), port_of(&drawn, "a.b", true)), 3.0, &none);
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
    let intents = drag_with(&ctx, &mut canvas, (pill_of(&drawn, "s.b").center(), port_of(&drawn, "z.b", true)), 0.2, &none);
    assert!(matches!(intents.as_slice(), [Intent::Say(text)] if text.contains("does not see")), "{intents:?}");
}

/// Zoomed out, the reach of a terminal covers its pill: a press inside the capsule still takes the pill.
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
    assert!(matches!(intents.as_slice(), [Intent::NamedConstant { .. }]), "{intents:?}");
}

/// Notation 2.7: a boolean is a toggle, without a text to point at. Its whole box takes the gestures all the same: a
/// double-click changes it, on a terminal, named, or the default of an input of the function, with no field (decision of
/// the owner, 2026-12-17); a drag takes it to a second input.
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
    let intents = drag_with(&ctx, &mut canvas, (inline.center(), port_of(&drawn, "z.b", true)), 0.2, &Shown::default());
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
            Intent::PickConstant { kind, ty, category, current } => Some((kind, ty, category, current)),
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
