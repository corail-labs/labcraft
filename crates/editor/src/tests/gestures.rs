//! Four gestures tried first that did nothing (#380; notation 2.4, 2.6; decisions of the owner, 2026-11-30). What is
//! expected is worked out by hand from those rules: a double-click on an input that holds nothing opens the field of
//! "Constant…", empty; one on the pill of a named constant opens its value as the file writes it, for `constant.set`; a
//! wire from a value of an arm dropped on the inner right edge of that arm asks for `structure.add_yield` of that arm,
//! by its patterns as the text writes them; a plain drag from the dot of a terminal of the frame draws a wire, and a drag
//! on its name, or Alt and a drag on its dot, moves it.

use super::*;
use crate::menu::Target;

/// `core.add` with its second input left out (`LC2101`): an input that holds nothing.
const MISSING: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = core.add(x)\n    y = a\n}\n";

/// A named constant, `k = 2.5`, that feeds `core.mul`.
const NAMED: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    k = 2.5\n    y = core.mul(x, k)\n}\n";

/// The texts of the node `name`, where each starts on its baseline, and the capsule around it (or `Rect::NOTHING`), in
/// units, read from the drawing itself.
fn texts_of_node(drawing: &Drawing, name: &str) -> Vec<(String, Pos2, Rect)> {
    let placed = drawing.placed.iter().position(|node| node.name == name).unwrap_or_else(|| panic!("no node {name}"));
    let shapes: Vec<&labcraft_diagram::Shape> =
        drawing.groups.iter().filter(|group| group.placed == Some(placed) && group.is_node()).flat_map(|group| &group.shapes).collect();
    let capsules: Vec<Rect> = shapes
        .iter()
        .filter_map(|shape| match shape {
            labcraft_diagram::Shape::Rect { paint, .. } | labcraft_diagram::Shape::Poly { paint, closed: true, .. }
                if paint.fill_token() == Some("pill.fill") =>
            {
                Some(constants::box_of(shape))
            }
            _ => None,
        })
        .collect();
    let mut found = Vec::new();
    for shape in shapes {
        if let labcraft_diagram::Shape::Text { x, y, runs, .. } = shape {
            let text: String = runs.iter().map(|run| run.text.as_str()).collect();
            let at = Pos2::new(*x as f32, *y as f32) / 100.0;
            let capsule = capsules.iter().find(|capsule| capsule.x_range().contains(at.x + 1.0) && capsule.y_range().contains(at.y - 2.0));
            found.push((text, at, capsule.copied().unwrap_or(Rect::NOTHING)));
        }
    }
    found
}

/// A double-click on the dot of `a.b`, which holds nothing, opens the field of "Constant…", empty (notation 2.6).
#[test]
fn a_double_click_on_an_input_that_holds_nothing_opens_an_empty_field() {
    let drawn = drawing(MISSING, &ViewState::default());
    let port = drawn.ports.iter().find(|port| port.name == "a.b" && port.input).expect("the input a.b");
    assert_eq!(port.holds, labcraft_diagram::Holds::Missing);
    // On its terminal, then on the `?` drawn left of it (2.5).
    let hole = port.constant.map(fields::units).expect("its hole").center();
    for at in [port_of(&drawn, "a.b", true), hole] {
        let (ctx, mut canvas) = canvas_of(&drawn);
        let intents = double_click(&ctx, &mut canvas, at, 0.1);
        assert!(intents.iter().all(|intent| !matches!(intent, Intent::Field { .. })), "{intents:?}");
        assert_eq!(
            canvas.field.as_ref().map(|field| (field.kind.clone(), field.text.clone())),
            Some((FieldKind::Constant { to: "a.b".to_owned(), arm: None, held: false }, String::new())),
            "{at:?}"
        );
    }
}

/// The pill of `k = 2.5` opens a field for its value, `2.5` as the file writes it, which `constant.set` writes; its name
/// still opens the field of its name (notation 2.6).
#[test]
fn a_double_click_on_the_pill_of_a_named_constant_opens_its_value() {
    let drawn = drawing(NAMED, &ViewState::default());
    let node = drawn.placed.iter().find(|node| node.name == "k").expect("the named constant k");
    assert_eq!(node.literal, "2.5");
    let texts = texts_of_node(&drawn, "k");
    let pill = texts.iter().find(|(text, _, capsule)| text == "2.5" && *capsule != Rect::NOTHING).map(|(.., capsule)| *capsule).expect("its pill");
    let (ctx, mut canvas) = canvas_of(&drawn);
    double_click(&ctx, &mut canvas, pill.center(), 0.1);
    assert_eq!(
        canvas.field.as_ref().map(|field| (field.kind.clone(), field.text.clone())),
        Some((FieldKind::NamedConstant { constant: "k".to_owned() }, "2.5".to_owned()))
    );
    // Its name: a rename, as before.
    canvas.close_field();
    let (_, name, _) = texts.iter().find(|(text, _, capsule)| text == "k" && *capsule == Rect::NOTHING).expect("its name");
    double_click(&ctx, &mut canvas, *name + Vec2::new(2.0, -4.0), 1.0);
    assert_eq!(canvas.field.as_ref().map(|field| field.kind.clone()), Some(FieldKind::Rename { value: "k".to_owned() }));
}

/// The name of a named constant and the label of a node, each too long to be drawn whole (notation 2.3), open their field, with
/// the whole text (#206).
#[test]
fn a_double_click_on_a_name_drawn_cut_opens_its_field() {
    let (name, label) = ("n".repeat(45), format!("#{}", "l".repeat(45)));
    let text = format!(
        "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {{\n    {name} = 2.5\n    {label}: _ = core.neg(x)\n    y = core.mul(x, {name})\n}}\n"
    );
    let drawn = drawing(&text, &ViewState::default());
    for (whole, start) in [(name, "nnnnn"), (label, "#llll")] {
        let texts = texts_of_node(&drawn, &whole);
        let (shown, at, _) = texts.iter().find(|(text, ..)| text.starts_with(start)).expect("its text");
        assert!(shown.chars().count() < whole.len(), "drawn cut: {shown}");
        let (ctx, mut canvas) = canvas_of(&drawn);
        double_click(&ctx, &mut canvas, *at + Vec2::new(2.0, -4.0), 0.1);
        let opened = canvas.field.as_ref().map(|field| (field.kind.clone(), field.text.clone()));
        assert_eq!(opened, Some((FieldKind::Rename { value: whole.clone() }, whole)));
    }
}

/// The label above a node that gives a value opens the field of the label, not of the value (notation 2.6, #206).
#[test]
fn a_double_click_on_the_label_of_a_node_that_gives_a_value_opens_the_label() {
    let text = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    #half: a = core.mul(x, 0.5)\n    y = core.neg(a)\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let texts = texts_of_node(&drawn, "a");
    let (_, at, _) = texts.iter().find(|(text, ..)| text == "#half:").expect("its label");
    let (ctx, mut canvas) = canvas_of(&drawn);
    double_click(&ctx, &mut canvas, *at + Vec2::new(2.0, -4.0), 0.1);
    let opened = canvas.field.as_ref().map(|field| (field.kind.clone(), field.text.clone()));
    assert_eq!(opened, Some((FieldKind::Rename { value: "#half".to_owned() }, "#half".to_owned())));
}

/// The inner right edge of the body of the arm `patterns` of the structure `y`, in units: its x, and a height in it at
/// least 16 from every terminal of that edge.
fn arm_edge(drawing: &Drawing, patterns: &str) -> Pos2 {
    let (index, body) = drawing.bodies.iter().enumerate().find(|(_, body)| body.arm == patterns).expect("the arm");
    let (x, y, width, height) = body.frame;
    let right = (x + width) as f32 / 100.0;
    let (top, bottom) = (y as f32 / 100.0, (y + height) as f32 / 100.0);
    let edge: Vec<f32> = drawing.ports.iter().filter(|port| port.body == index && port.frame).map(|port| port.y as f32 / 100.0).collect();
    let free = (0..)
        .map(|step| top + 8.0 + step as f32 * 4.0)
        .take_while(|at| *at < bottom)
        .find(|at| edge.iter().all(|port| (port - at).abs() >= 16.0))
        .expect("a free height on the edge");
    Pos2::new(right, free)
}

/// A wire from `a`, a value of the arm `1`, dropped on the inner right edge of that arm asks for `structure.add_yield`
/// of `y`, arm `1`, value `a` (notation 2.6, "An output of a `match` or a `handle`").
#[test]
fn a_wire_from_an_arm_dropped_on_its_right_edge_asks_for_a_yield() {
    let drawn = drawing(ARMS, &ViewState::default());
    let (ctx, mut canvas) = canvas_of(&drawn);
    let to = arm_edge(&drawn, "1");
    let intents = drag_with(&ctx, &mut canvas, (port_of(&drawn, "a", false), to), 1.0, &Shown::default());
    // Unfolded, the placement chooses its height.
    assert_eq!(intents, vec![Intent::AddYield { structure: "y".to_owned(), arm: "1".to_owned(), value: "a".to_owned(), y: None }]);
}

/// In tabs, the edge of an arm that is not shown takes nothing; the arm shown takes it.
#[test]
fn an_arm_in_tabs_takes_a_yield_only_when_shown() {
    let tabs = drawing(ARMS, &ViewState { tabs: true, ..ViewState::default() });
    let source = tabs.ports.iter().find(|port| port.name == "a" && !port.input).expect("the output a");
    let at = arm_edge(&tabs, "1");
    let second = tabs.arms.iter().position(|arm| arm.arm == 1).expect("the second arm in tabs");
    let hidden = parts::edge_drop(&tabs, (source, None), at, 6.0, false, &|within| within != Some(second));
    assert_eq!(hidden, None);
    let shown = parts::edge_drop(&tabs, (source, None), at, 6.0, false, &|_| true);
    let Some(Intent::AddYield { structure, arm, value, y: Some(_) }) = shown else { panic!("{shown:?}") };
    assert_eq!((structure.as_str(), arm.as_str(), value.as_str()), ("y", "1", "a"));
}

/// Where the name of the terminal of the frame `caption` is drawn, in units: the middle of its text.
fn name_of_terminal(drawing: &Drawing, caption: &str) -> Pos2 {
    drawing
        .groups
        .iter()
        .filter(|group| group.terminals.is_some() && group.placed.is_none())
        .flat_map(|group| &group.shapes)
        .find_map(|shape| match shape {
            labcraft_diagram::Shape::Text { x, y, size, width, runs, .. }
                if runs.iter().map(|run| run.text.as_str()).collect::<String>() == caption =>
            {
                Some(Pos2::new((*x + *width / 2) as f32 / 100.0, (*y - i64::from(*size) / 3) as f32 / 100.0))
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("no name {caption}"))
}

/// From the dot of `x`, an input of the function, a plain drag draws a wire to `a.b`, which holds `1.0` (replaced); Alt
/// and a drag on the dot, or a drag on its name, move it along its edge, up by 48 to the place on the grid of 8 nearest
/// there, from the origin of the frame (notation 2.4, spec 11). From the dot of the output `y`, a wire back to `a`.
#[test]
fn a_terminal_of_the_frame_draws_a_wire_from_its_dot_and_moves_by_its_name() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(WIRED, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let shown = Shown::default();
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &shown);
    let x = port_of(&drawn, "x", false);
    let intents = drag_with(&ctx, &mut canvas, (x, port_of(&drawn, "a.b", true)), 1.0, &shown);
    assert_eq!(intents, vec![wiring_of("x", "a.b", true)]);
    let intents = drag_with(&ctx, &mut canvas, (port_of(&drawn, "output y", true), port_of(&drawn, "a", false)), 2.0, &shown);
    assert_eq!(intents, vec![wiring_of("a", "output y", true)]);
    let origin = drawn.bodies[0].origin.1 as f32 / 100.0;
    let expected = ((x.y - origin - 48.0) / 8.0).round() as i64 * 8;
    let moved = vec![Intent::MoveTerminal { terminal: "input x".to_owned(), y: expected }];
    let intents = drag_holding(&ctx, &mut canvas, (x, x - Vec2::new(0.0, 48.0)), 3.0, egui::Modifiers::ALT, &shown);
    assert_eq!(intents, moved);
    let name = name_of_terminal(&drawn, "x");
    let intents = drag_with(&ctx, &mut canvas, (name, name - Vec2::new(0.0, 48.0)), 4.0, &shown);
    assert_eq!(intents, moved);
}

/// At a zoom of 0.25, the reach of the dot of `x` (24 units) covers its name, 12 from it: a drag on the name still moves
/// it, since the name goes first (notation 2.6).
#[test]
fn a_drag_on_the_name_of_a_terminal_of_the_frame_moves_it_at_a_small_zoom() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(WIRED, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(0.25, Vec2::ZERO);
    let shown = Shown::default();
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &shown);
    let name = name_of_terminal(&drawn, "x");
    let x = port_of(&drawn, "x", false);
    // On the screen, a unit is a quarter of a point: 48 units up are 12 points.
    let screen = |unit: Pos2| Pos2::new(unit.x * 0.25, unit.y * 0.25);
    let intents = drag_with(&ctx, &mut canvas, (screen(name), screen(name) - Vec2::new(0.0, 12.0)), 1.0, &shown);
    let origin = drawn.bodies[0].origin.1 as f32 / 100.0;
    let expected = ((x.y - origin - 48.0) / 8.0).round() as i64 * 8;
    assert_eq!(intents, vec![Intent::MoveTerminal { terminal: "input x".to_owned(), y: expected }]);
}

/// A named constant too long for a field (`LITERAL_BYTES`, 4096) carries no literal: a double-click on its pill opens
/// nothing, as for an inline constant (notation 2.6).
#[test]
fn a_named_constant_too_long_for_a_field_has_no_literal() {
    let long = format!("labcraft 1\n\nfn main() -> (y: string) {{\n    k = \"{}\"\n    y = k\n}}\n", "a".repeat(5000));
    let drawn = drawing(&long, &ViewState::default());
    let node = drawn.placed.iter().find(|node| node.name == "k").expect("the named constant k");
    assert_eq!(node.literal, "");
}

/// Alt and a drag on the dot of the output `y` of the function move it along the right edge (notation 2.6).
#[test]
fn alt_and_a_drag_on_the_dot_of_an_output_of_the_frame_move_it() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(WIRED, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let shown = Shown::default();
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &shown);
    let y = port_of(&drawn, "output y", true);
    let intents = drag_holding(&ctx, &mut canvas, (y, y + Vec2::new(0.0, 48.0)), 1.0, egui::Modifiers::ALT, &shown);
    let origin = drawn.bodies[0].origin.1 as f32 / 100.0;
    let expected = ((y.y - origin + 48.0) / 8.0).round() as i64 * 8;
    assert_eq!(intents, vec![Intent::MoveTerminal { terminal: "output y".to_owned(), y: expected }]);
}

/// The menu of a structure opened by a right-click on the terminal of each of its parts has that part to remove (notation
/// 2.6, "Removing a part"), on either edge for a carry, and knows whether the body reads it; so have that of the terminal of the
/// structure on the other side of the square, which names no part (#741), and that of the square between them. Away from a terminal,
/// it has none.
#[test]
fn a_right_click_on_the_terminal_of_a_part_offers_to_remove_it() {
    let text = "labcraft 1\n\nuse core\n\nfn main(xs: [f64]) -> (n: i32, all: [f64], top: f64) {\n    n, m, all, top = for v in xs, k in 0..3, carry n = 0, carry m = 0.0 {\n        w = core.abs(v)\n        next m = w\n        next n = core.add(n, 1)\n        collect w\n        last w\n    }\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let of_the_frame: Vec<&labcraft_diagram::Port> = drawn.ports.iter().filter(|port| port.frame && port.placed.is_some()).collect();
    let menu_at = |at: Pos2| {
        let (placed, port) = match menus::right_clicked(&drawn, at).0 {
            Target::Port(port) | Target::Square(port) => (drawn.ports[port].placed.unwrap(), Some(port)),
            Target::Node { placed, arm: None } => (placed, None),
            other => panic!("{other:?}"),
        };
        let menu = crate::parts::PartsMenu::of(&drawn, placed, None, port, &|_| true).unwrap();
        (menu.part, menu.read_inside)
    };
    for (caption, part, read) in [
        ("v", "in v", true),
        ("k", "in k", false),
        ("n", "carry n", true),
        ("m", "carry m", false),
        ("next n", "carry n", true),
        ("next m", "carry m", false),
        ("all", "collect all", false),
        ("top", "last top", false),
    ] {
        let port = of_the_frame.iter().find(|port| port.caption == caption).unwrap_or_else(|| panic!("no terminal {caption}"));
        let at = Pos2::new(port.x as f32, port.y as f32) / 100.0;
        // The one outside is 8 from the edge, as the one inside.
        let out = Vec2::new(if port.input { 16.0 } else { -16.0 }, 0.0);
        for at in [at, at + out / 2.0, at + out] {
            assert_eq!(menu_at(at), (Some(part.to_owned()), read), "{caption} at {at}");
        }
    }
    // The header of the structure, above its terminals.
    let placed = of_the_frame[0].placed.and_then(|placed| drawn.placed.get(placed)).unwrap();
    let header = Pos2::new(placed.x as f32, placed.y as f32) / 100.0 + Vec2::new(60.0, 8.0);
    assert_eq!(menu_at(header), (None, false));
}

/// The only `in` clause of a `for` is greyed, which `structure.remove_part` refuses (commands.md 6.7): the `for` is deleted
/// instead.
#[test]
fn the_only_clause_of_a_for_is_not_removed() {
    let text = "labcraft 1\n\nuse core\n\nfn main(xs: [f64]) -> (all: [f64]) {\n    all = for v in xs {\n        w = core.abs(v)\n        collect w\n    }\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let (_, chosen) = terminal_menu(&drawn, "all", "v", "RemoveClause v");
    let (hovered, intents) = chosen.unwrap();
    assert!(hovered.iter().any(|said| said == "It is the only clause of the `for`: delete the `for` instead"), "{hovered:?}");
    assert_eq!(intents, Vec::new());
}

/// A loop whose carry `n` starts from a constant and whose body has one node with an input that holds nothing.
const CARRY: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64, xs: [f64]) -> (y: f64) {\n    s = core.abs(x)\n    n = for v in xs, carry n = 1.0 {\n        w = core.add(n, 2.0)\n        next n = n\n    }\n    y = 0.0\n}\n";

/// The terminal `name` of the frame of the loop of [`CARRY`], or of the loop itself, in units.
fn of_the_loop(drawing: &Drawing, frame: bool, input: bool, name: &str) -> Pos2 {
    let port = drawing.ports.iter().find(|port| port.frame == frame && port.input == input && port.name == name && port.placed.is_some());
    let port = port.unwrap_or_else(|| panic!("no terminal {name}"));
    Pos2::new(port.x as f32, port.y as f32) / 100.0
}

/// At the `↻` of a carry, the loop and its frame have each a terminal, 8 from the edge: a wire drawn from there into the loop
/// starts from the value of the carry, or goes back from its `next`, and one drawn out of it from its first value, or from the output of
/// the loop; so does one from an `in` clause (notation 2.6; decision of the owner, 2026-12-19, #741). By a drag and by
/// clicks.
#[test]
fn a_wire_from_a_carry_is_that_of_the_side_it_goes_to() {
    let drawn = drawing(CARRY, &ViewState::default());
    let (carry, next) = (of_the_loop(&drawn, true, false, "n"), of_the_loop(&drawn, true, true, "n.next.n"));
    assert_eq!(carry - Vec2::new(16.0, 0.0), of_the_loop(&drawn, false, true, "n.n"), "the two are on one square");
    assert_eq!(next + Vec2::new(16.0, 0.0), of_the_loop(&drawn, false, false, "n"), "the two are on one square");
    let clause = of_the_loop(&drawn, true, false, "v");
    let cases = [
        ("the value of the carry", carry, port_of(&drawn, "w.b", true), ("n", "w.b")),
        ("its first value", carry, port_of(&drawn, "s", false), ("s", "n.n")),
        ("its next", next, port_of(&drawn, "w", false), ("w", "n.next.n")),
        // The carry has the same name inside: the output is named after its node (commands.md 9.2).
        ("the output of the loop", next, port_of(&drawn, "output y", true), ("n.n", "output y")),
        ("an element", clause, port_of(&drawn, "w.b", true), ("v", "w.b")),
    ];
    for (what, from, to, (source, reader)) in cases {
        let wire = |intents: Vec<Intent>| {
            intents.into_iter().find_map(|intent| match intent {
                Intent::Wire { from, to, .. } => Some((from, to)),
                _ => None,
            })
        };
        let expected = Some((source.to_owned(), reader.to_owned()));
        let (ctx, mut canvas) = canvas_of(&drawn);
        assert_eq!(wire(drag_with(&ctx, &mut canvas, (from, to), 0.2, &on_wire())), expected, "{what}, by a drag");
        let (ctx, mut canvas) = canvas_of(&drawn);
        assert_eq!(wire(click_with(&ctx, &mut canvas, from, 0.2, egui::Modifiers::NONE, &on_wire()).1), None, "{what}");
        assert_eq!(wire(click_with(&ctx, &mut canvas, to, 1.0, egui::Modifiers::NONE, &on_wire()).1), expected, "{what}, by clicks");
    }
}

/// A click on the `↻` where a wire by clicks started gives it up, whichever of its two terminals the pointer has chosen.
#[test]
fn a_second_click_on_a_carry_gives_the_wire_up() {
    let drawn = drawing(CARRY, &ViewState::default());
    let carry = of_the_loop(&drawn, true, false, "n");
    let (ctx, mut canvas) = canvas_of(&drawn);
    click_with(&ctx, &mut canvas, carry, 0.2, egui::Modifiers::NONE, &on_wire());
    frame_with(&ctx, &mut canvas, 1.0, vec![egui::Event::PointerMoved(carry + Vec2::new(40.0, 0.0))]);
    assert!(canvas.wiring.as_ref().is_some_and(|wiring| drawn.ports[wiring.from].frame), "inside, it starts from the value of the carry");
    let intents = click_with(&ctx, &mut canvas, carry, 2.0, egui::Modifiers::NONE, &on_wire()).1;
    assert!(canvas.wiring.is_none() && intents.is_empty(), "{intents:?}");
}

/// The terminals of the right edge take a wire a little past it, and so does the edge for a `collect` (notation 2.6): there,
/// a wire from the left `↻` or from an element stays that of the value inside.
#[test]
fn a_wire_from_a_carry_ends_on_the_edge_of_its_loop() {
    let text = "labcraft 1\n\nuse core\n\nfn main(xs: [f64]) -> (y: f64) {\n    n, m = for v in xs, carry n = 1.0, carry m = 2.0 {\n        w = core.add(n, 2.0)\n        next m = m\n        next n = w\n    }\n    y = 0.0\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let next = of_the_loop(&drawn, true, true, "n.next.m");
    let header = of_the_loop(&drawn, true, true, "n.next.n").y.min(next.y) - 24.0;
    for past in [-3.0, 0.0, 3.0] {
        for source in ["n", "v"] {
            let from = of_the_loop(&drawn, true, false, source);
            let to = next + Vec2::new(past, 0.0);
            let (ctx, mut canvas) = canvas_of(&drawn);
            let intents = drag_with(&ctx, &mut canvas, (from, to), 0.2, &on_wire());
            let wired = intents.iter().any(|intent| matches!(intent, Intent::Wire { from, to, .. } if from == source && to == "n.next.m"));
            assert!(wired, "{source}, {past} past the terminal: {intents:?}");
            // The edge is 8 past the terminal inside.
            let edge = Pos2::new(next.x + 8.0 + past, header);
            for clicks in [false, true] {
                let (ctx, mut canvas) = canvas_of(&drawn);
                let intents = if clicks {
                    click_with(&ctx, &mut canvas, from, 0.2, egui::Modifiers::NONE, &on_wire());
                    frame_with(&ctx, &mut canvas, 0.8, vec![egui::Event::PointerMoved(from + Vec2::new(30.0, 0.0))]);
                    click_with(&ctx, &mut canvas, edge, 1.0, egui::Modifiers::NONE, &on_wire()).1
                } else {
                    drag_with(&ctx, &mut canvas, (from, edge), 0.2, &on_wire())
                };
                let collects = intents.iter().any(|intent| matches!(intent, Intent::AddCollect { value, .. } if value == source));
                assert!(collects, "{source}, {past} past the edge, clicks {clicks}: {intents:?}");
            }
        }
    }
}

/// Led inside, the wire holds the value of the carry: Delete gives it up and leaves the first value; a new drawing keeps it
/// on that side of its own loop, and one without that loop ends it, though another loop has a carry of that name.
#[test]
fn a_wire_led_inside_a_loop_stays_that_of_its_carry() {
    let body = "carry n = 1.0 {\n        w = core.add(n, 2.0)\n        next n = w\n    }\n";
    let text = |first: &str, second: &str| {
        let of = |name: &str, shown: &str| if shown.is_empty() { String::new() } else { format!("    #{name}: {shown} = for v in xs, {body}") };
        format!("labcraft 1\n\nuse core\n\nfn main(xs: [f64]) -> (y: f64) {{\n{}{}    y = 0.0\n}}\n", of("one", first), of("two", second))
    };
    let drawn = drawing(&text("n", "k"), &ViewState::default());
    // The first value of the carry of the loop `k`, drawn first.
    let carry = of_the_loop(&drawn, false, true, "k.n");
    assert_eq!(drawn.placed[0].name, "k");
    let led = || {
        let (ctx, mut canvas) = canvas_of(&drawn);
        click_with(&ctx, &mut canvas, carry, 0.2, egui::Modifiers::NONE, &on_wire());
        frame_with(&ctx, &mut canvas, 1.0, vec![egui::Event::PointerMoved(carry + Vec2::new(36.0, 0.0))]);
        canvas
    };
    let from = |canvas: &Canvas| {
        let drawing = canvas.drawing.clone().unwrap();
        canvas
            .wiring
            .as_ref()
            .map(|wiring| (drawing.ports[wiring.from].frame, drawing.ports[wiring.from].input, drawing.ports[wiring.from].name.clone()))
    };
    let mut canvas = led();
    assert_eq!(from(&canvas), Some((true, false, "n".to_owned())));
    assert!(!canvas.give_up_wire(), "nothing to empty");
    assert!(canvas.wiring.is_none());
    let mut canvas = led();
    canvas.set_drawing(drawing(&text("n", "k").replace("y = 0.0", "y = 1.0"), &ViewState::default()), false);
    assert_eq!(from(&canvas), Some((true, false, "n".to_owned())));
    let mut canvas = led();
    canvas.set_drawing(drawing(&text("n", ""), &ViewState::default()), false);
    assert_eq!(from(&canvas), None);
}

/// The `?` of a hole stands for its terminal: a wire starts from it and ends on it, by a drag and by clicks, for an output
/// of an arm as for an input of a node (notation 2.6, #741). Its double-click still opens the field of the constant.
#[test]
fn the_mark_of_a_hole_takes_a_wire() {
    let text = "labcraft 1\n\nuse core\n\nfn main(x: f64, on: bool) -> (y: f64) {\n    a = core.abs(x)\n    b = core.add(x, ?)\n    y = match on {\n        true => yield b\n        false => yield ?\n    }\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let source = port_of(&drawn, "a", false);
    for (reader, arm) in [("b.b", ""), ("y", "false")] {
        let hole = drawn.ports.iter().find(|port| port.input && port.name == reader && port.arm == arm && port.placed.is_some()).unwrap();
        let terminal = Pos2::new(hole.x as f32, hole.y as f32) / 100.0;
        let area = hole.constant.map(fields::units).expect("its `?`");
        let mark = Pos2::new(area.min.x + 2.0, area.center().y);
        assert!(mark.distance(terminal) > wiring::SNAP, "{reader}: the far side of its `?` is out of the reach of its terminal");
        for (what, from, to) in [("from it", mark, source), ("to it", source, mark)] {
            let wired = |intents: &[Intent]| {
                intents.iter().any(|intent| {
                    matches!(intent, Intent::Wire { from, to, arm: of, .. } if from == "a" && to == reader && of.as_deref().unwrap_or_default() == arm)
                })
            };
            let (ctx, mut canvas) = canvas_of(&drawn);
            let intents = drag_with(&ctx, &mut canvas, (from, to), 0.2, &on_wire());
            assert!(wired(&intents), "{reader}, {what}, by a drag: {intents:?}");
            let (ctx, mut canvas) = canvas_of(&drawn);
            click_with(&ctx, &mut canvas, from, 0.2, egui::Modifiers::NONE, &on_wire());
            let intents = click_with(&ctx, &mut canvas, to, 1.0, egui::Modifiers::NONE, &on_wire()).1;
            assert!(wired(&intents), "{reader}, {what}, by clicks: {intents:?}");
        }
    }
    let hole = drawn.ports.iter().find(|port| port.name == "b.b").and_then(|port| port.constant).map(fields::units).unwrap();
    let (ctx, mut canvas) = canvas_of(&drawn);
    double_click(&ctx, &mut canvas, hole.center(), 0.2);
    let kind = canvas.field.as_ref().map(|field| field.kind.clone());
    assert_eq!(kind, Some(FieldKind::Constant { to: "b.b".to_owned(), arm: None, held: false }));
    assert!(canvas.wiring.is_none());
}

/// The notch where a value enters a structure stands for that value (notation 2.6, #741): a wire from an output of an arm
/// that does not read it yet ends there, and one starts there, by a drag and by clicks, in tabs as unfolded.
#[test]
fn the_notch_of_a_value_starts_and_ends_a_wire() {
    let text = "labcraft 1\n\nuse core\n\nfn main(x: f64, on: bool) -> (y: f64) {\n    y = match on {\n        true => {\n            a = core.abs(x)\n            yield a\n        }\n        false => yield ?\n    }\n}\n";
    for tabs in [false, true] {
        let drawn = drawing(text, &ViewState { tabs, ..ViewState::default() });
        let shown = Shown { arms: drawn.arms.iter().map(|arm| (arm.structure.clone(), 1)).collect(), ..on_wire() };
        let centre = |port: &labcraft_diagram::Port| Pos2::new(port.x as f32, port.y as f32) / 100.0;
        let hole = centre(drawn.ports.iter().find(|port| port.input && port.name == "y" && port.arm == "false").unwrap());
        let notch = centre(drawn.ports.iter().find(|port| port.input && !port.frame && port.name.is_empty() && port.caption == "x").unwrap());
        for (what, from, to) in [("to the notch", hole, notch), ("from the notch", notch, hole)] {
            let wired = |intents: &[Intent]| {
                let is = |intent: &Intent| matches!(intent, Intent::Wire { from, to, arm, .. } if from == "x" && to == "y" && arm.as_deref() == Some("false"));
                intents.iter().any(is)
            };
            let fresh = || {
                let (ctx, mut canvas) = canvas_of(&drawn);
                frame_shown(&ctx, &mut canvas, 0.1, Vec::new(), &shown);
                (ctx, canvas)
            };
            let (ctx, mut canvas) = fresh();
            let intents = drag_with(&ctx, &mut canvas, (from, to), 0.2, &shown);
            assert!(wired(&intents), "{what}, by a drag, tabs {tabs}: {intents:?}");
            let (ctx, mut canvas) = fresh();
            click_with(&ctx, &mut canvas, from, 0.2, egui::Modifiers::NONE, &shown);
            frame_shown(&ctx, &mut canvas, 0.8, vec![egui::Event::PointerMoved(to)], &shown);
            let end = canvas.wiring.as_ref().and_then(|wiring| wiring.ends(&drawn).first().copied());
            assert!(end.is_some_and(|(a, b)| a.distance(notch) < 4.5 || b.distance(notch) < 0.5), "{what}: it shows up to the notch, {end:?}");
            let intents = click_with(&ctx, &mut canvas, to, 1.0, egui::Modifiers::NONE, &shown).1;
            assert!(wired(&intents), "{what}, by clicks, tabs {tabs}: {intents:?}");
        }
    }
}

/// The notch of `x` on the structure `node`, and a function of the points of `drawn`, for the tests of notches.
fn notch_of(drawn: &Drawing, node: &str, value: &str) -> Pos2 {
    let of = |port: &&labcraft_diagram::Port| port.placed.and_then(|placed| drawn.placed.get(placed)).is_some_and(|placed| placed.name == node);
    let port = drawn.ports.iter().filter(of).find(|port| port.input && !port.frame && port.name.is_empty() && port.caption == value);
    let port = port.unwrap_or_else(|| panic!("no notch of {value} on {node}"));
    Pos2::new(port.x as f32, port.y as f32) / 100.0
}

/// A wire from a notch is that of the value that the structure reads there: of a name that is an input and an output of the
/// function, the input (R-2); of a value from further out than the frame of the structure, that value. Its bends are its
/// own: the wire that enters by the notch keeps its route (spec 11: one entry per frame).
#[test]
fn a_wire_from_a_notch_is_that_of_the_value_read_there() {
    let both = "labcraft 1\n\nuse core\n\nfn main(x: f64, on: bool) -> (x: f64, y: f64) {\n    y = match on {\n        true => {\n            a = core.abs(x)\n            yield a\n        }\n        false => yield ?\n    }\n    x = core.neg(y)\n}\n";
    let nested = "labcraft 1\n\nuse core\n\nfn main(x: f64, on: bool, vs: [f64]) -> (z: [f64]) {\n    z = for v in vs {\n        y = match on {\n            true => {\n                a = core.abs(x)\n                yield a\n            }\n            false => yield ?\n        }\n        collect y\n    }\n}\n";
    for text in [both, nested] {
        let drawn = drawing(text, &ViewState::default());
        let hole = drawn.ports.iter().find(|port| port.input && port.name == "y" && port.arm == "false").unwrap();
        let hole = Pos2::new(hole.x as f32, hole.y as f32) / 100.0;
        let notch = notch_of(&drawn, "y", "x");
        for (what, from, to) in [("from the notch", notch, hole), ("to the notch", hole, notch)] {
            let (ctx, mut canvas) = canvas_of(&drawn);
            let intents = drag_with(&ctx, &mut canvas, (from, to), 0.2, &on_wire());
            assert!(matches!(intents.as_slice(), [Intent::Wire { from, to, .. }] if from == "x" && to == "y"), "{what}: {intents:?}");
        }
        // A bend inside the arm, then the hole: no route is written for the wire outside.
        let (ctx, mut canvas) = canvas_of(&drawn);
        click_with(&ctx, &mut canvas, notch, 0.2, egui::Modifiers::NONE, &on_wire());
        click_with(&ctx, &mut canvas, hole - Vec2::new(40.0, 0.0), 1.0, egui::Modifiers::NONE, &on_wire());
        let bends: Vec<(i64, i64)> = canvas.wiring.as_ref().unwrap().bends.iter().map(|bend| bend.via).collect();
        assert_eq!(bends.len(), 1);
        let intents = click_with(&ctx, &mut canvas, hole, 2.0, egui::Modifiers::NONE, &on_wire()).1;
        let Some(Intent::Wire { routes, .. }) = intents.iter().find(|intent| matches!(intent, Intent::Wire { .. })) else { panic!("{intents:?}") };
        assert_eq!(routes.iter().map(|(_, via)| via.clone()).collect::<Vec<_>>(), [bends], "{routes:?}");
    }
}

/// Spec R-3: the notch of `m` on `w` shows the `a` of the function, which `m = a` reads, in the body of a `for` whose clause binds an `a` of its
/// own. A wire from that notch is that of the value read there, not of the clause: it leaves no loop.
#[test]
fn a_wire_from_a_notch_is_not_that_of_a_value_that_has_its_text() {
    let text = "labcraft 1\n\nuse core\n\nfn main(a: f64, on: bool, xs: [f64]) -> (v: f64, y: f64) {\n    m = a\n    v = core.neg(?)\n    y = for a in xs {\n        w = match on {\n            true => {\n                t = core.abs(m)\n                yield t\n            }\n            false => yield 0.0\n        }\n        u = core.add(a, w)\n        last u\n    }\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let (ctx, mut canvas) = canvas_of(&drawn);
    let intents = drag_with(&ctx, &mut canvas, (notch_of(&drawn, "w", "a"), port_of(&drawn, "v.x", true)), 0.2, &on_wire());
    assert_eq!(intents, vec![wiring_of("a", "v.x", false)]);
}

/// `x` read in an arm of a `match`: it enters there by a notch.
const READ_IN_AN_ARM: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64, on: bool) -> (y: f64) {\n    y = match on {\n        true => {\n            a = core.abs(x)\n            yield a\n        }\n        false => yield ?\n    }\n}\n";

/// A second click on the notch gives the wire up, as on a terminal, and the setting "click on a terminal" on `select`
/// starts none. The hint there is that of an output, not of the wire that ends there.
#[test]
fn a_notch_is_a_terminal_to_the_clicks_and_the_hints() {
    let drawn = drawing(READ_IN_AN_ARM, &ViewState::default());
    let notch = notch_of(&drawn, "y", "x");
    let none = on_wire();
    let (ctx, mut canvas) = canvas_of(&drawn);
    click_with(&ctx, &mut canvas, notch, 0.2, egui::Modifiers::NONE, &none);
    assert!(canvas.wiring.is_some());
    let intents = click_with(&ctx, &mut canvas, notch, 1.0, egui::Modifiers::NONE, &none).1;
    assert!(canvas.wiring.is_none() && intents.iter().all(|intent| !matches!(intent, Intent::Say(_))), "{intents:?}");
    let selects = Shown { click_terminal: ClickTerminal::Select, ..on_wire() };
    let (ctx, mut canvas) = canvas_of(&drawn);
    click_with(&ctx, &mut canvas, notch, 0.2, egui::Modifiers::NONE, &selects);
    assert!(canvas.wiring.is_none(), "the setting only selects");
    let hints = Shown { gesture_hints: true, ..on_wire() };
    let (ctx, mut canvas) = canvas_of(&drawn);
    frame_shown(&ctx, &mut canvas, 0.1, vec![egui::Event::PointerMoved(notch)], &hints);
    let hint = canvas.hint().map(str::to_owned).unwrap_or_default();
    assert!(hint.contains("wire") && !hint.contains("segment"), "{hint}");
}

/// Delete gives up a wire started on a notch and goes no further: the wires of the value elsewhere stay.
#[test]
fn delete_gives_up_a_wire_from_a_notch_alone() {
    let drawn = drawing(READ_IN_AN_ARM, &ViewState::default());
    let (ctx, mut canvas) = canvas_of(&drawn);
    click_with(&ctx, &mut canvas, notch_of(&drawn, "y", "x"), 0.2, egui::Modifiers::NONE, &on_wire());
    assert!(canvas.wiring_by_clicks());
    assert!(!canvas.give_up_wire(), "Delete goes no further");
    assert!(canvas.wiring.is_none() && canvas.port_focus.is_none(), "{:?}", canvas.port_focus);
}

/// A drawing that changes under the gesture, as when an agent edits the program, moves the start of the wire with its notch,
/// where a second click still gives it up.
#[test]
fn a_wire_from_a_notch_keeps_its_start_in_a_new_drawing() {
    let drawn = drawing(READ_IN_AN_ARM, &ViewState::default());
    let (ctx, mut canvas) = canvas_of(&drawn);
    let none = on_wire();
    let before = notch_of(&drawn, "y", "x");
    click_with(&ctx, &mut canvas, before, 0.2, egui::Modifiers::NONE, &none);
    let changed = drawing(&READ_IN_AN_ARM.replace("    y = match", "    z = core.abs(x)\n    w = core.abs(z)\n    y = match"), &ViewState::default());
    let after = notch_of(&changed, "y", "x");
    assert_ne!(before, after, "the structure moved");
    canvas.set_drawing(changed.clone(), false);
    assert_eq!(canvas.wiring.as_ref().and_then(|wiring| wiring.start), Some(after));
    let gone = READ_IN_AN_ARM.replace("core.abs(x)", "core.abs(1.0)");
    canvas.set_drawing(drawing(&gone, &ViewState::default()), false);
    assert!(canvas.wiring.is_none(), "no arm reads the value any more");
    let (ctx, mut canvas) = canvas_of(&drawn);
    click_with(&ctx, &mut canvas, before, 0.2, egui::Modifiers::NONE, &none);
    canvas.set_drawing(changed, false);
    click_with(&ctx, &mut canvas, after, 1.0, egui::Modifiers::NONE, &none);
    assert!(canvas.wiring.is_none(), "the second click gives it up");
}

/// The whole square of a notch is the start of the wire that leaves its terminal outside (notation 5): a second click gives the wire up
/// on its middle, 8 right of that terminal, as on it; on the canvas beside it, it does not. So it is for an arm, and for a loop.
#[test]
fn a_second_click_on_the_square_of_a_notch_gives_the_wire_up() {
    let of_a_loop = "labcraft 1\n\nuse core\n\nfn main(x: f64, xs: [f64]) -> (y: f64) {\n    y = for v in xs {\n        a = core.add(v, x)\n        last a\n    }\n}\n";
    for text in [READ_IN_AN_ARM, of_a_loop] {
        let drawn = drawing(text, &ViewState::default());
        let notch = notch_of(&drawn, "y", "x");
        for (second, gone) in [((8.0, 0.0), true), ((8.0, 4.0), true), ((-12.0, 14.0), false)] {
            let (ctx, mut canvas) = canvas_of(&drawn);
            click_with(&ctx, &mut canvas, notch, 0.2, egui::Modifiers::NONE, &on_wire());
            assert!(canvas.wiring.is_some());
            click_with(&ctx, &mut canvas, notch + Vec2::from(second), 1.0, egui::Modifiers::NONE, &on_wire());
            assert_eq!(canvas.wiring.is_none(), gone, "then {second:?}\n{text}");
        }
    }
}

/// The whole square of a carry takes a wire (notation 5): one from outside for its first value, one from inside for its `next`, across the
/// 12 of the square; beside it, the edge of a `for` still takes a clause.
#[test]
fn the_whole_square_of_a_carry_takes_a_wire() {
    let drawn = drawing(CARRY, &ViewState::default());
    let (first, next) = (of_the_loop(&drawn, false, true, "n.n"), of_the_loop(&drawn, true, true, "n.next.n"));
    let cases = [
        ("s", port_of(&drawn, "s", false), first + Vec2::new(8.0, 0.0), "n.n"),
        ("w", port_of(&drawn, "w", false), next + Vec2::new(8.0, 0.0), "n.next.n"),
    ];
    for (source, from, middle, reader) in cases {
        for across in [-5.0, 0.0, 5.0] {
            let (ctx, mut canvas) = canvas_of(&drawn);
            let intents = drag_with(&ctx, &mut canvas, (from, middle + Vec2::new(across, 0.0)), 0.2, &on_wire());
            let wired = intents.iter().any(|intent| matches!(intent, Intent::Wire { from, to, .. } if from == source && to == reader));
            assert!(wired, "{source}, {across} from the middle: {intents:?}");
        }
    }
}

/// A double-click on the square of a carry opens the field of its first value (notation 2.7), as on its terminal outside.
#[test]
fn a_double_click_on_the_square_of_a_carry_opens_its_first_value() {
    let drawn = drawing(CARRY, &ViewState::default());
    let first = of_the_loop(&drawn, false, true, "n.n");
    for across in [0.0, 8.0, 13.0] {
        let (ctx, mut canvas) = canvas_of(&drawn);
        double_click(&ctx, &mut canvas, first + Vec2::new(across, 0.0), 0.2);
        let kind = canvas.field.as_ref().map(|field| field.kind.clone());
        assert_eq!(kind, Some(FieldKind::Constant { to: "n.n".to_owned(), arm: None, held: true }), "{across}");
    }
}

/// The menu of the notch of `value` on the structure `node`, right-clicked `aside` units beside it, then its entry
/// "Make it a carry" hovered and clicked: what the canvas paints while it is hovered, and what the click asks for; none
/// without that entry.
fn make_a_carry(drawn: &Arc<Drawing>, node: &str, value: &str, aside: f32) -> Option<Hovered> {
    menu_entry(drawn, notch_of(drawn, node, value) + Vec2::new(aside, 0.0), "MakeCarry").1
}

/// What an entry of a menu painted while it was hovered, and what a click on it asked for.
type Hovered = (Vec<String>, Vec<Intent>);

/// The menu of a right-click at `at`: its texts; then, when it has `entry`, that entry hovered and clicked.
pub(super) fn menu_entry(drawn: &Arc<Drawing>, at: Pos2, entry: &str) -> (Vec<String>, Option<Hovered>) {
    let (ctx, mut canvas) = canvas_of(drawn);
    right_click(&ctx, &mut canvas, at, 0.1);
    let (menu, _) = frame_with(&ctx, &mut canvas, 0.3, Vec::new());
    let Some(at) = painted_at(&menu, entry).first().map(|at| *at + Vec2::new(8.0, 5.0)) else { return (texts(&menu), None) };
    frame_with(&ctx, &mut canvas, 0.4, vec![egui::Event::PointerMoved(at)]);
    // The pointer rests there: the tooltip comes.
    let hovered = (1..6).map(|step| frame_with(&ctx, &mut canvas, 0.4 + f64::from(step) * 0.5, Vec::new()).0).last().unwrap_or_default();
    let intents = click_with(&ctx, &mut canvas, at, 4.0, egui::Modifiers::NONE, &Shown::default()).1;
    (texts(&menu), Some((texts(&hovered), intents)))
}

/// #785: the notch of a value on a loop offers "Make it a carry", on either side of the edge, whatever the wires of the
/// value are there: several readers in the body, a route by hand.
#[test]
fn the_notch_of_a_loop_offers_to_make_its_value_a_carry() {
    let body = "    y = for x in xs {\n        t = core.add(x, k)\n        m = match t {\n            0 => yield k\n            _ => yield t\n        }\n        last m\n    }\n}\n";
    let text = format!("labcraft 1\n\nuse core\n\nfn main(xs: [i32], k: i32) -> (y: i32) {{\n{body}");
    let routed = format!("{text}\nlayout {{\n    wire k -> y via (60, 200) (60, 220)\n}}\n");
    let asked = vec![Intent::MakeCarry { structure: "y".to_owned(), value: "k".to_owned() }];
    for text in [&text, &routed] {
        let drawn = drawing(text, &ViewState::default());
        for aside in [-3.0, 0.0, 3.0] {
            let (_, intents) = make_a_carry(&drawn, "y", "k", aside).unwrap_or_else(|| panic!("no entry {aside} beside the notch:\n{text}"));
            assert_eq!(intents, asked, "{aside}\n{text}");
        }
    }
    // The same value at the notch of the `match` of the body: a `match` has no carry.
    let drawn = drawing(&text, &ViewState::default());
    assert!(make_a_carry(&drawn, "m", "k", 0.0).is_none());
}

/// #785: on a `for parallel` the entry is greyed, and its tooltip says why; a click on it asks for nothing.
#[test]
fn the_notch_of_a_for_parallel_says_why_it_makes_no_carry() {
    let text = "labcraft 1\n\nuse core\n\nfn main(xs: [f64], k: f64) -> (all: [f64]) {\n    all = for parallel x in xs {\n        t = core.add(x, k)\n        collect t\n    }\n}\n";
    let (hovered, intents) = make_a_carry(&drawing(text, &ViewState::default()), "all", "k", 0.0).unwrap();
    assert!(hovered.iter().any(|text| text == "A `for parallel` takes no carry (spec 6.2)"), "{hovered:?}");
    assert_eq!(intents, Vec::new());
}

/// A carry of an `error` stops a `loop` on the first one (spec 6.3), which its tooltip says, as "Make it a carry" of a
/// `last` does (decisions of the owner, 2026-11-18 and 2026-12-20); not for a loop that continues on an error.
#[test]
fn a_carry_of_an_error_says_that_the_loop_will_stop() {
    let text = "labcraft 1\n\nuse time\n\nfn main(e: error) -> (last_e: error) {\n    last_e = loop {\n        e2 = time.wait(10 ms, err: e)\n        last e2\n        until false\n    }\n}\n";
    let says = |text: &str| {
        let (hovered, intents) = make_a_carry(&drawing(text, &ViewState::default()), "last_e", "e", 0.0).unwrap();
        assert_eq!(intents, vec![Intent::MakeCarry { structure: "last_e".to_owned(), value: "e".to_owned() }]);
        hovered.iter().any(|text| text.starts_with("This loop will stop on the first error"))
    };
    assert!(says(text));
    assert!(!says(&text.replace("loop {", "loop continue_on_error {")));
    // An array of errors stops nothing.
    assert!(!says(&text.replace("(e: error)", "(e: [error])")));
}

/// A line that gives the value a new name (`gain = k`, R-4) draws no node: the notch shows `k`, and the carry takes the
/// name that the body reads. Read under both, the value has two notches, the first for the first that the body reads.
#[test]
fn a_value_read_under_another_name_is_carried_under_that_name() {
    let text = "labcraft 1\n\nuse core\n\nfn main(xs: [f64], k: f64) -> (y: f64) {\n    gain = k\n    y = for x in xs {\n        t = core.mul(x, gain)\n        last t\n    }\n}\n";
    let (_, intents) = make_a_carry(&drawing(text, &ViewState::default()), "y", "k", 0.0).unwrap();
    assert_eq!(intents, vec![Intent::MakeCarry { structure: "y".to_owned(), value: "gain".to_owned() }]);
    let both = text.replace("        last t\n", "        u = core.add(t, k)\n        last u\n");
    let (_, intents) = make_a_carry(&drawing(&both, &ViewState::default()), "y", "k", 0.0).unwrap();
    assert_eq!(intents, vec![Intent::MakeCarry { structure: "y".to_owned(), value: "gain".to_owned() }]);
}

/// Where a wire routed by hand enters a `match`, which has no carry, the menu is that of the notch, as a click takes it.
#[test]
fn the_notch_of_a_loop_takes_no_other_menu() {
    let text = "labcraft 1\n\nuse core\n\nfn main(n: i32, k: f64) -> (y: f64) {\n    y = match n {\n        0 => yield 1.0\n        _ => {\n            t = core.abs(k)\n            yield t\n        }\n    }\n}\n\nlayout {\n    wire k -> y via (40, 200) (40, 220)\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let (target, menu) = menus::right_clicked(&drawn, notch_of(&drawn, "y", "k"));
    assert!(matches!(target, Target::Port(port) if crate::wiring::is_notch(&drawn, &drawn.ports[port])), "{target:?}");
    assert_eq!(menu[0].iter().map(|line| line.entry).collect::<Vec<_>>(), [Entry::AddNode, Entry::StartWire]);
}

/// The terminal of the frame of the structure `node` captioned `caption` (`k`, `next k`), right-clicked: the texts of its
/// menu; then, when it has `entry`, that entry hovered and clicked: what the canvas paints while it is hovered, and what
/// the click asks for.
fn terminal_menu(drawn: &Arc<Drawing>, node: &str, caption: &str, entry: &str) -> (Vec<String>, Option<Hovered>) {
    let of = |port: &&labcraft_diagram::Port| port.placed.and_then(|placed| drawn.placed.get(placed)).is_some_and(|placed| placed.name == node);
    let port = drawn.ports.iter().filter(of).find(|port| port.frame && port.caption == caption).unwrap_or_else(|| panic!("no terminal {caption}"));
    menu_entry(drawn, Pos2::new(port.x as f32, port.y as f32) / 100.0, entry)
}

/// #808: the menu of a carry by side (decision of the owner, 2026-12-20). On the left edge, where its initial value enters,
/// "Make it a notch", which gives the carry up for that value; on the right edge, where its `next` comes, "Make it a
/// collect" and "Make it a last"; "Remove carry" on both. Also where the wire of the terminal is routed by hand, whose
/// menu would hide it.
#[test]
fn the_menu_of_a_carry_has_its_entries_by_side() {
    let text = "labcraft 1\n\nuse core\n\nfn main(xs: [f64], k: f64) -> (y: f64) {\n    k2, y = for x in xs, carry k = k {\n        t = core.add(x, k)\n        next k = t\n        last t\n    }\n}\n";
    let routed = format!("{text}\nlayout {{\n    wire k -> k2 via (40, 200) (40, 260)\n    wire t -> k2.k via (200, 200) (200, 260)\n}}\n");
    let asked = vec![Intent::InlineCarry { structure: "k2".to_owned(), carry: "k".to_owned() }];
    for text in [text, &routed] {
        let drawn = drawing(text, &ViewState::default());
        let (menu, chosen) = terminal_menu(&drawn, "k2", "k", "MakeNotch");
        let (hovered, intents) = chosen.unwrap_or_else(|| panic!("no entry on the left:\n{text}\n{menu:?}"));
        assert_eq!(intents, asked, "{text}");
        assert!(menu.iter().any(|entry| entry == "RemoveCarry k"), "{menu:?}");
        assert!(!menu.iter().any(|entry| entry == "MakeCollect" || entry == "ArrangeWire"), "{menu:?}");
        assert!(!hovered.iter().any(|text| text.starts_with("This loop")), "{hovered:?}");
        let (menu, chosen) = terminal_menu(&drawn, "k2", "next k", "MakeLast");
        assert!(chosen.is_some(), "no entry on the right:\n{text}\n{menu:?}");
        assert!(menu.iter().any(|entry| entry == "RemoveCarry k") && menu.iter().any(|entry| entry == "MakeCollect"), "{menu:?}");
        assert!(!menu.iter().any(|entry| entry == "MakeNotch"), "{menu:?}");
    }
}

/// #808: greyed, with the reason that `structure.inline_carry` gives, a carry that starts from a hole and one read where a
/// binding of the body hides the name of its initial value (R-3); a click asks for nothing. A carry of a constant is not
/// greyed (decision of the owner, 2026-12-21), nor one that a body binding that name does not read.
#[test]
fn a_carry_that_cannot_be_a_notch_says_why() {
    let text = |clause: &str, body: &str| {
        format!(
            "labcraft 1\n\nuse core\n\nfn main(xs: [f64], k: f64) -> (y: f64) {{\n    acc, y = for x in xs, {clause} {{\n{body}        next acc = x\n        last x\n    }}\n}}\n"
        )
    };
    let why = |text: &str| {
        let drawn = drawing(text, &ViewState::default());
        let (menu, chosen) = terminal_menu(&drawn, "acc", "acc", "MakeNotch");
        let (hovered, intents) = chosen.unwrap_or_else(|| panic!("no entry:\n{text}\n{menu:?}"));
        let said: Vec<String> = hovered.into_iter().filter(|said| said.starts_with("The carry") || said.starts_with("A reader")).collect();
        (said, intents.is_empty())
    };
    let hole = "The carry `acc` starts from a hole: there is no outer value to read".to_owned();
    assert_eq!(why(&text("carry acc: f64 = ?", "")), (vec![hole], true));
    let hidden = "A reader of the carry `acc` stands where the body binds another `k` (R-3): it would read that one".to_owned();
    for body in [
        "        k = core.abs(x)\n        t = core.add(acc, k)\n",
        "        z = for k in xs {\n            u = core.add(k, acc)\n            last u\n        }\n",
    ] {
        assert_eq!(why(&text("carry acc = k", body)), (vec![hidden.clone()], true), "{body}");
    }
    // A type written on a carry from a constant has no place on a named constant (decision of the owner, 2026-12-21);
    // on a carry from an outer value it changes nothing.
    let typed = "The carry `acc` writes its type, which a named constant cannot keep: its readers could read another type".to_owned();
    for clause in ["carry acc: f64 = 0.0", "carry acc: [f64] = []"] {
        assert_eq!(why(&text(clause, "")), (vec![typed.clone()], true), "{clause}");
    }
    for clause in ["carry acc = k", "carry acc = 0.0", "carry acc: f64 = k"] {
        let body = "        z = for k in xs {\n            last k\n        }\n        t = core.add(acc, z)\n";
        assert_eq!(why(&text(clause, body)), (Vec::new(), false), "{clause}");
    }
    // An array is a node, also when its elements read values (spec 5.1): what a body binds hides nothing from its readers (#832).
    for clause in ["carry acc: [f64] = [k]", "carry acc: [f64] = [k, 1.0]"] {
        assert_eq!(why(&text(clause, "")), (vec![typed.clone()], true), "{clause}");
    }
    for clause in ["carry acc = [k]", "carry acc = [k, 1.0]"] {
        let body = "        k = core.abs(x)\n        t = array.sum(acc)\n";
        assert_eq!(why(&text(clause, body)), (Vec::new(), false), "{clause}");
    }
}

/// Why "Make it a notch" of the carry `carry` of the loop `out` is greyed, in the function of the lines `lines`; none when the entry asks for
/// `structure.inline_carry`.
fn why_no_notch(lines: &str, carry: &str) -> Option<String> {
    let text = format!(
        "labcraft 1\n\nuse array\nuse core\nuse notifier\n\nfn main(xs: [f64], k: f64, n: i32, step: Limits, spare: Limits, on: bool) -> (y: f64) {{\n{lines}}}\n"
    );
    let files = [("main.lcf", text.as_str()), ("Limits.lct", "labcraft 1\n\ntype Limits = struct { low: f64 }\n")];
    let (checked, _) = checked_of(&files);
    assert!(checked.report.diagnostics().is_empty(), "{text}{:?}", checked.report.diagnostics());
    let (menu, chosen) = terminal_menu(&drawing_of(&files, &ViewState::default()), "out", carry, "MakeNotch");
    let (hovered, intents) = chosen.unwrap_or_else(|| panic!("no entry:\n{text}{menu:?}"));
    if intents == [Intent::InlineCarry { structure: "out".to_owned(), carry: carry.to_owned() }] {
        return None;
    }
    assert_eq!(intents, Vec::new(), "{text}");
    Some(hovered.into_iter().find(|said| said.starts_with("A reader")).unwrap_or_else(|| "greyed with no reason".to_owned()))
}

/// The reason that commands.md 6.7 gives for `structure.inline_carry`: a reader of `acc` would read the `hidden` of its body (R-3).
fn reads_another(hidden: &str) -> Option<String> {
    Some(format!("A reader of the carry `acc` stands where the body binds another `{hidden}` (R-3): it would read that one"))
}

/// The loop `out`, whose carry `acc` starts from `initial`; `body` ends with its `next` and its `last`.
fn carried(initial: &str, body: &str) -> String {
    format!("    out, y = for x in xs, carry acc = {initial} {{\n{body}    }}\n")
}

/// A `match` of the body of that loop, whose arm `true` holds `lines`, its `yield` last.
fn in_an_arm(lines: &str) -> String {
    format!("        m = match on {{\n            true => {{\n{lines}            }}\n            false => yield x\n        }}\n")
}

/// The end of the body of a loop that gives nothing its readers wait for.
const NEXT_AND_LAST: &str = "        next acc = x\n        last x\n";

/// Spec R-3 and commands.md 6.7: a line that gives a wire a second name (`k = x`) binds that name in its body, and hides the outer value
/// there though the line draws no node. A reader of the carry there, or in a structure of that body, would read the line in place of the
/// initial value: the entry is greyed with the reason of the command, whatever reads the carry, a `yield`, a `next` or a `last` too.
#[test]
fn a_carry_read_where_a_line_names_a_wire_as_its_initial_value_says_why() {
    let line = "        k = x\n";
    let reads_in_the_arm = "                u = core.add(acc, k)\n                yield u\n";
    let rows = [
        (carried("k", "        k = x\n        t = core.add(acc, k)\n        next acc = x\n        last t\n"), "k"),
        (carried("k", &format!("{}{NEXT_AND_LAST}", in_an_arm(&format!("                k = x\n{reads_in_the_arm}")))), "k"),
        (carried("k", &format!("{line}{}{NEXT_AND_LAST}", in_an_arm(reads_in_the_arm))), "k"),
        (
            carried(
                "k",
                &format!(
                    "{}{NEXT_AND_LAST}",
                    in_an_arm(
                        "                k = x\n                ts = for i in xs {\n                    u = core.add(acc, i)\n                    last u\n                }\n                yield ts\n"
                    )
                ),
            ),
            "k",
        ),
        (carried("k", &format!("{}{NEXT_AND_LAST}", in_an_arm("                k = x\n                yield acc\n"))), "k"),
        (
            format!(
                "    out, held, y = for x in xs, carry acc = k, carry prev = 0.0 {{\n{line}        next acc = x\n        next prev = acc\n        last x\n    }}\n"
            ),
            "k",
        ),
        (carried("k", &format!("{line}        next acc = x\n        last acc\n")), "k"),
        (carried("step.low", "        step = spare\n        t = core.add(acc, step.low)\n        next acc = x\n        last t\n"), "step"),
        // The carry is the second element of an array that a `last` or a `yield` reads.
        (format!("    out, _, y = for x in xs, carry acc = k {{\n{line}        next acc = x\n        last [k, acc]\n        last x\n    }}\n"), "k"),
        (
            carried(
                "k",
                &format!(
                    "        all = match on {{\n            true => {{\n                k = x\n                yield [k, acc]\n            }}\n            false => yield [x]\n        }}\n{NEXT_AND_LAST}"
                ),
            ),
            "k",
        ),
        // The carry is a notifier, the source of an arm of an `events`, which the `events` reads in the body of the loop (spec 6.5).
        (
            format!(
                "    other = notifier.new(initial: false)\n    quit = notifier.new(initial: false)\n{}",
                carried(
                    "quit",
                    "        h = events {\n            acc(v) => yield v\n        }\n        quit = other\n        next acc = other\n        last x\n"
                )
            ),
            "quit",
        ),
        // The initial value is itself a second name, outside the loop.
        (format!("    j = k\n{}", carried("j", &format!("        j = x\n        t = core.add(acc, j)\n{NEXT_AND_LAST}"))), "j"),
    ];
    let mut wrong = Vec::new();
    for (lines, hidden) in &rows {
        let said = why_no_notch(lines, "acc");
        if said != reads_another(hidden) {
            wrong.push(format!("{lines}{said:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Commands.md 6.7: what reads the carry reads its initial value, whatever that reader is. A line that gives the carry, or a field of it, a
/// second name (`m = acc`) reads it, and so do an `after:` (R-15), the end of a range and each element of an array. Where the body binds
/// another value of the name of the initial value, by a node or by a line, that reader would read it (R-3).
#[test]
fn a_carry_read_by_a_second_name_an_order_or_a_part_of_an_input_says_why() {
    let mut rows = vec![
        (
            carried("step", "        m = acc.low\n        step = spare\n        t = core.add(m, x)\n        next acc = step\n        last t\n"),
            "step",
        ),
        (
            carried("n", "        n = 2\n        z = for i in 0..acc {\n            last i\n        }\n        next acc = n\n        last x\n"),
            "n",
        ),
        (
            "    j = core.quotient(n, 2)\n    out, y = for x in xs, carry acc = n {\n        n = j\n        z = for i in n..acc {\n            last i\n        }\n        next acc = n\n        last x\n    }\n"
                .to_owned(),
            "n",
        ),
    ];
    for body in [
        "        k = core.abs(x)\n        m = acc\n",
        &in_an_arm("                j = acc\n                k = core.abs(x)\n                u = core.add(j, k)\n                yield u\n"),
        "        k = core.abs(x)\n        t = core.abs(k, after: acc)\n",
        "        k = core.abs(x)\n        t = core.abs(x, after: (k, acc))\n",
        "        core.abs(x, after: acc)\n        k = core.abs(x)\n",
        &in_an_arm("                k = core.abs(x)\n                u = core.abs(k, after: acc)\n                yield u\n"),
        "        k = core.abs(x)\n        t = array.sum([k, acc])\n",
    ] {
        rows.push((carried("k", &format!("{body}{NEXT_AND_LAST}")), "k"));
    }
    let mut wrong = Vec::new();
    for (lines, hidden) in &rows {
        let said = why_no_notch(lines, "acc");
        if said != reads_another(hidden) {
            wrong.push(format!("{lines}{said:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Spec R-3 and commands.md 6.7: the entry asks for its command where no reader of the carry sees another `k`. The line `k = x` stands in an
/// arm that reads no carry, or outside the loop; a line in an arm gives the name of the carry itself, which the readers there read; the
/// carry is read by a second name, or waited for, where no other `k` is.
#[test]
fn a_carry_whose_readers_all_see_its_initial_value_can_be_a_notch() {
    let two_arms = |reads: &str| {
        format!(
            "        m = match on {{\n            true => {{\n                k = x\n                yield k\n            }}\n            false => {{\n{reads}            }}\n        }}\n{NEXT_AND_LAST}"
        )
    };
    let alone = in_an_arm("                k = x\n                yield k\n");
    let own = |lines: &str| format!("{}{NEXT_AND_LAST}", in_an_arm(&format!("                acc = x\n{lines}                yield u\n")));
    let rows = [
        (carried("k", &format!("{alone}        t = core.add(acc, m)\n{NEXT_AND_LAST}")), "acc"),
        (carried("k", &own("                k = x\n                u = core.add(acc, k)\n")), "acc"),
        (carried("k", &own("                k = core.abs(x)\n                u = core.add(acc, k)\n")), "acc"),
        (carried("k", &own("                k = x\n                m2 = acc\n                u = core.add(k, m2)\n")), "acc"),
        (carried("k", &own("                k = x\n                u = core.abs(k, after: acc)\n")), "acc"),
        (format!("    j = k\n{}", carried("j", &format!("        t = core.add(acc, x)\n{NEXT_AND_LAST}"))), "acc"),
        (
            format!(
                "    b = match on {{\n        true => {{\n            k = step.low\n            yield k\n        }}\n        false => yield 0.0\n    }}\n{}",
                carried("k", &format!("        t = core.add(acc, b)\n{NEXT_AND_LAST}"))
            ),
            "acc",
        ),
        (carried("k", &format!("        m = acc\n        t = core.add(m, x)\n{NEXT_AND_LAST}")), "acc"),
        (carried("k", &two_arms("                j = acc\n                yield j\n")), "acc"),
        (carried("k", &format!("        t = core.abs(x, after: acc)\n{NEXT_AND_LAST}")), "acc"),
        (carried("k", &two_arms("                u = core.abs(x, after: acc)\n                yield u\n")), "acc"),
        // `h` reads the carry where no other `k` is, and what reads `h` in the arm reads no carry.
        (
            carried(
                "k",
                &format!(
                    "        h = acc\n{}{NEXT_AND_LAST}",
                    in_an_arm(
                        "                k = x\n                ts = for i in xs {\n                    u = core.add(h, i)\n                    last u\n                }\n                yield ts\n"
                    )
                ),
            ),
            "acc",
        ),
        // A node that binds the `next` of the carry does not read the carry.
        (carried("k", "        k = core.abs(x)\n        next acc = core.add(x, k)\n        last x\n"), "acc"),
        // The carry has the name of its initial value: what reads the `k` of the arm reads no carry.
        (
            format!(
                "    out, y = for x in xs, carry k = k {{\n{}        next k = x\n        last x\n    }}\n",
                in_an_arm("                k = x\n                u = core.abs(k)\n                yield u\n")
            ),
            "k",
        ),
    ];
    let mut wrong = Vec::new();
    for (lines, carry) in &rows {
        if let Some(said) = why_no_notch(lines, carry) {
            wrong.push(format!("{lines}{said}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A carry of an `error` stops a `loop` on the first one (spec 6.3): its tooltip says that the loop no longer stops, as
/// "Make it a collect" says it (decision of the owner, 2026-12-20).
#[test]
fn an_error_carry_made_a_notch_says_that_the_loop_no_longer_stops() {
    let text = "labcraft 1\n\nuse time\n\nfn main(e: error) -> (y: error) {\n    y = loop carry err = e {\n        e2 = time.wait(10 ms, err: err)\n        next err = e2\n        until false\n    }\n}\n";
    let (_, chosen) = terminal_menu(&drawing(text, &ViewState::default()), "y", "err", "MakeNotch");
    let (hovered, intents) = chosen.unwrap();
    assert!(hovered.iter().any(|text| text.starts_with("This loop no longer stops on the first error")), "{hovered:?}");
    assert_eq!(intents, vec![Intent::InlineCarry { structure: "y".to_owned(), carry: "err".to_owned() }]);
}

/// After the review of #808: a loop beside, which reads the output of the carry and binds the name of its initial value,
/// reads no carry, and greys nothing.
#[test]
fn a_reader_of_the_output_outside_greys_nothing() {
    let text = "labcraft 1\n\nuse core\n\nfn main(xs: [f64], k: f64) -> (z: f64) {\n    acc, y = for x in xs, carry acc = k {\n        next acc = x\n        last x\n    }\n    z = for k in xs {\n        u = core.add(k, acc)\n        last u\n    }\n}\n";
    let (menu, chosen) = terminal_menu(&drawing(text, &ViewState::default()), "acc", "acc", "MakeNotch");
    let (_, intents) = chosen.unwrap_or_else(|| panic!("no entry: {menu:?}"));
    assert_eq!(intents, vec![Intent::InlineCarry { structure: "acc".to_owned(), carry: "acc".to_owned() }]);
}

/// After the code review of #808: a carry of a field is judged by the value of the path (`step` of `step.low`), as the
/// command judges it.
#[test]
fn a_carry_of_a_field_is_judged_by_its_value() {
    let text = "labcraft 1\n\nuse core\n\nfn main(xs: [f64], step: Step) -> (y: f64) {\n    lo, y = for x in xs, carry lo = step.low {\n        step = core.abs(x)\n        t = core.add(lo, step)\n        next lo = x\n        last t\n    }\n}\n";
    let (menu, chosen) = terminal_menu(&drawing(text, &ViewState::default()), "lo", "lo", "MakeNotch");
    let (hovered, intents) = chosen.unwrap_or_else(|| panic!("no entry: {menu:?}"));
    let hidden = "A reader of the carry `lo` stands where the body binds another `step` (R-3): it would read that one";
    assert!(hovered.iter().any(|said| said == hidden), "{hovered:?}");
    assert_eq!(intents, Vec::new());
}

/// #829: "Type…" in the menu of the terminal of a carry, on either edge, asks for the list of types of that carry; "No
/// type" is offered when the carry writes a type, and not when it starts from a hole or `[]`, which give it none.
#[test]
fn the_type_of_a_carry_is_changed_from_its_terminal() {
    let text = |clause: &str| {
        format!(
            "labcraft 1\n\nuse core\n\nfn main(xs: [f64], k: f64, n: i32) -> (y: f64) {{\n    acc, y = for x in xs, {clause} {{\n        t = core.add(x, acc)\n        next acc = t\n        last t\n    }}\n}}\n"
        )
    };
    let asked = |no_type: NoType, now: &str| {
        vec![Intent::PickCarryType { structure: "acc".to_owned(), carry: "acc".to_owned(), no_type, now: Some(now.to_owned()) }]
    };
    // Refused where it would change the type (decision of the owner, 2026-12-22): `0` is an `i32` (spec 3.4), `n` too.
    let refused = |start: &str| {
        NoType::Refused(format!("Its initial value has the type `{start}`: without its written type the carry `acc` would have it, not `f64`"))
    };
    let cases = [
        ("carry acc = k", NoType::Absent),
        ("carry acc: f64 = 0.0", NoType::Offered),
        ("carry acc: f64 = k", NoType::Offered),
        ("carry acc: f64 = 0", refused("i32")),
        ("carry acc: f64 = n", refused("i32")),
        ("carry acc: f64 = ?", NoType::Absent),
        ("carry acc: [f64] = []", NoType::Absent),
    ];
    for (clause, no_type) in cases {
        let drawn = drawing(&text(clause), &ViewState::default());
        for caption in ["acc", "next acc"] {
            let (menu, chosen) = terminal_menu(&drawn, "acc", caption, "Type");
            let (_, intents) = chosen.unwrap_or_else(|| panic!("no entry on {caption}:\n{clause}\n{menu:?}"));
            let now = if clause.contains("[f64]") { "[f64]" } else { "f64" };
            assert_eq!(intents, asked(no_type.clone(), now), "{clause}, {caption}");
        }
    }
    // An input that spells the unit otherwise has the type that the carry writes (spec 3.3).
    let spelled = "labcraft 1\n\nfn main(xs: [f64[mV/V]], k: f64[mV/V]) -> (y: f64[mV/V]) {\n    acc, y = for x in xs, carry acc: f64[mV/V] = k {\n        next acc = x\n        last acc\n    }\n}\n";
    let (menu, chosen) = terminal_menu(&drawing(spelled, &ViewState::default()), "acc", "acc", "Type");
    let (_, intents) = chosen.unwrap_or_else(|| panic!("no entry: {menu:?}"));
    assert_eq!(intents, asked(NoType::Offered, "f64[mm/m]"));
    // A `collect` has no type of its own to change.
    let collect = "labcraft 1\n\nfn main(xs: [f64]) -> (y: [f64]) {\n    y = for x in xs {\n        collect x\n    }\n}\n";
    let (menu, chosen) = terminal_menu(&drawing(collect, &ViewState::default()), "y", "y", "Type");
    assert!(chosen.is_none(), "{menu:?}");
}

/// A wire drawn back from an input onto the right edge of a structure whose arms are unfolded asks it an output, where the placement puts it; in
/// tabs, at the height of the drop. The first arm names the command (notation 2.6, "An output asked from outside").
#[test]
fn an_input_asks_unfolded_arms_an_output_without_a_height() {
    let text = "labcraft 1\n\nuse core\n\nfn main(k: i32, x: f64) -> (y: f64) {\n    n = core.neg(?)\n    y = match k {\n        1 => yield x\n        _ => yield 2.0\n    }\n}\n";
    for tabs in [false, true] {
        let drawn = drawing(text, &ViewState { tabs, ..ViewState::default() });
        let node = drawn.placed.iter().find(|node| node.name == "y").expect("the structure");
        let to = Pos2::new((node.x + node.width) as f32, (node.y + node.height) as f32) / 100.0 - Vec2::new(0.0, 14.0);
        let (ctx, mut canvas) = canvas_of(&drawn);
        let intents = drag_with(&ctx, &mut canvas, (port_of(&drawn, "n.x", true), to), 1.0, &Shown::default());
        let [Intent::AskOutput { structure, made, name, y, to, .. }] = intents.as_slice() else { panic!("{intents:?}") };
        assert_eq!((structure.as_str(), name.as_str(), to.as_str()), ("y", "x2", "n.x"));
        assert_eq!(*made, crate::Made::Yield { arm: "1".to_owned() });
        assert_eq!(y.is_some(), tabs);
    }
}

/// What the input asks is read where the drawing does not type it: the start of a carry has the type of the carry, and a `last` in a loop the one
/// declared for the output of the function that it gives, whose names are taken (N-14). The text of a selector, which has no type,
/// is no name: the output is then `value`.
#[test]
fn an_input_asks_by_the_type_that_it_takes() {
    let of = |ty: &str, rest: &str| {
        format!("labcraft 1\n\nuse core\n\nfn main(xs: [f64]) -> ({ty}) {{\n    out = for v in xs {{\n        collect v\n    }}\n{rest}}}\n")
    };
    let carry = |ty: &str, start: &str| of("", &format!("    total = loop carry s: {ty} = {start} {{\n        until true\n    }}\n"));
    let selector = |text: &str| of("", &format!("    total = match {text} {{\n        _ => yield 1.0\n    }}\n"));
    let given = |ty: &str, part: &str| {
        let inner = "        inner = for v in xs {\n            collect v\n        }\n";
        of(&format!("latest: {ty}"), &format!("    latest = loop {{\n{inner}        {part} ?\n        until true\n    }}\n"))
    };
    use crate::Made::{Carry, Collect, Last};
    let cases = [
        (carry("f64", "0.0"), "out", "s2", Last),
        (carry("[f64]", "?"), "out", "s2", Collect),
        (carry("error", "none"), "out", "s2", Carry),
        (selector("?"), "out", "value", Collect),
        (selector("true"), "out", "value", Collect),
        (given("f64", "last"), "inner", "latest2", Last),
        (given("[f64]", "last"), "inner", "latest2", Collect),
        (given("[f64]", "collect"), "inner", "latest2", Last),
    ];
    for (text, structure, name, made) in cases {
        let drawn = drawing(&text, &ViewState::default());
        let of_the_other = |port: &&labcraft_diagram::Port| {
            let node = port.placed.and_then(|placed| drawn.placed.get(placed)).map_or("", |node| node.name.as_str());
            port.input && !port.name.is_empty() && if structure == "inner" { port.part.ends_with(" latest") } else { node == "total" && !port.frame }
        };
        let input = drawn.ports.iter().find(of_the_other).unwrap_or_else(|| panic!("no input in {text}"));
        let node = drawn.placed.iter().find(|node| node.name == structure).expect("the structure");
        let to = Pos2::new((node.x + node.width) as f32, (node.y + node.height) as f32) / 100.0 - Vec2::new(0.0, 14.0);
        let (ctx, mut canvas) = canvas_of(&drawn);
        let intents = drag_with(&ctx, &mut canvas, (crate::wiring::centre(input), to), 1.0, &Shown::default());
        let [Intent::AskOutput { name: named, made: makes, .. }] = intents.as_slice() else { panic!("{intents:?} for {text}") };
        assert_eq!((named.as_str(), makes), (name, &made), "{text}");
    }
}
