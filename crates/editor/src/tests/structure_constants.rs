//! Constants on the inputs of a structure (notation 2.6; decision of the owner, 2026-12-20, #741): what a `yield`, an
//! `until`, a `next` and the initial value of a carry take from the menu, Enter and a double-click, as an input of a node
//! does. What is expected is worked out by hand from that rule and from commands.md 9.2, which names each of them.

use super::*;
use crate::menu::Target;

/// Each arm of `y` and the parts of `z`, some with a hole, some with a constant.
const PARTS: &str = "labcraft 1\n\nfn f(x: f64, on: bool) -> (y: f64, z: f64) {\n    y = match on {\n        true => yield ?\n        false => yield 1.5\n    }\n    z = loop carry s = 0.5, carry t: bool = ? {\n        next s = 2.5\n        next t = ?\n        until ?\n    }\n}\n";

fn index_of(drawing: &Drawing, name: &str, arm: &str) -> usize {
    let found = drawing.ports.iter().position(|port| port.input && port.name == name && port.arm == arm);
    found.unwrap_or_else(|| panic!("no input {name} of the arm `{arm}`"))
}

/// The box of the constant or of the hole that the input holds, in units.
fn box_at(drawing: &Drawing, name: &str, arm: &str) -> Rect {
    let port = &drawing.ports[index_of(drawing, name, arm)];
    fields::units(port.constant.unwrap_or_else(|| panic!("{name} draws no box")))
}

fn constant(to: &str, arm: &str, held: bool) -> FieldKind {
    FieldKind::Constant { to: to.to_owned(), arm: (!arm.is_empty()).then(|| arm.to_owned()), held }
}

/// What a gesture opened: a field with its text, or the list of the values of a type.
fn opened(canvas: &Canvas, intents: &[Intent]) -> Option<(FieldKind, String, Option<String>)> {
    let listed = intents.iter().find_map(|intent| match intent {
        Intent::PickConstant { kind, ty, current, .. } => Some((kind.clone(), current.clone(), Some(ty.clone()))),
        _ => None,
    });
    listed.or_else(|| canvas.field.as_ref().map(|field| (field.kind.clone(), field.text.clone(), None)))
}

/// The inputs of the four kinds, the text a field opens with or the type whose values a list gives: a constant opens with
/// itself, a hole with nothing; a boolean has its list, as on an input of a node.
fn cases() -> Vec<(&'static str, &'static str, bool, &'static str, Option<&'static str>)> {
    vec![
        ("y", "true", false, "", None),
        ("y", "false", true, "1.5", None),
        ("z.s", "", true, "0.5", None),
        ("z.t", "", false, "", Some("bool")),
        ("z.next.s", "", true, "2.5", None),
        ("z.next.t", "", false, "", Some("bool")),
        ("z.until", "", false, "", Some("bool")),
    ]
}

/// A double-click in the middle of the box, where the `?` is, opens the field or the list of that input, of its arm.
#[test]
fn a_double_click_on_the_box_of_an_input_of_a_structure_edits_it() {
    let drawn = drawing(PARTS, &ViewState::default());
    for (name, arm, held, text, ty) in cases() {
        let (ctx, mut canvas) = canvas_of(&drawn);
        let intents = double_click(&ctx, &mut canvas, box_at(&drawn, name, arm).center(), 0.1);
        let expected = (constant(name, arm, held), text.to_owned(), ty.map(str::to_owned));
        assert_eq!(opened(&canvas, &intents), Some(expected), "{name} {arm}");
        assert!(canvas.wiring.is_none(), "{name}: the wire that the first click began is gone");
    }
    // A boolean written changes, as on an input of a node (notation 2.7).
    let drawn =
        drawing("labcraft 1\n\nfn f(on: bool) -> (b: bool) {\n    b = loop carry u = on {\n        until true\n    }\n}\n", &ViewState::default());
    let (ctx, mut canvas) = canvas_of(&drawn);
    let intents = double_click(&ctx, &mut canvas, box_at(&drawn, "b.until", "").center(), 0.1);
    assert!(intents.contains(&Intent::Write { kind: constant("b.until", "", true), text: "false".to_owned() }), "{intents:?}");
}

/// Enter on the input in focus, and "Constant…" in its menu, open the same.
#[test]
fn enter_and_the_menu_edit_an_input_of_a_structure() {
    let drawn = drawing(PARTS, &ViewState::default());
    for (name, arm, held, text, ty) in cases() {
        let expected = Some((constant(name, arm, held), text.to_owned(), ty.map(str::to_owned)));
        let (ctx, mut canvas) = canvas_of(&drawn);
        click(&ctx, &mut canvas, Pos2::new(1.0, 1.0), 0.1);
        canvas.port_focus = Some(index_of(&drawn, name, arm));
        let (_, _, intents) = frame_shown(&ctx, &mut canvas, 0.5, vec![key(egui::Key::Enter, egui::Modifiers::NONE)], &Shown::default());
        assert_eq!(opened(&canvas, &intents), expected, "Enter on {name} {arm}");

        let (ctx, mut canvas) = canvas_of(&drawn);
        right_click(&ctx, &mut canvas, box_at(&drawn, name, arm).center(), 0.1);
        let (shapes, _) = frame_with(&ctx, &mut canvas, 0.3, Vec::new());
        let entries = texts(&shapes);
        assert_eq!(entries.iter().any(|entry| entry == "RemoveConstant"), held, "{name} {arm}: {entries:?}");
        let at = painted_at(&shapes, "Constant").first().copied().unwrap_or_else(|| panic!("{name} {arm}: {entries:?}"));
        let (_, intents) = click_with(&ctx, &mut canvas, at + Vec2::splat(4.0), 0.4, egui::Modifiers::NONE, &Shown::default());
        assert_eq!(opened(&canvas, &intents), expected, "the menu of {name} {arm}");
    }
}

/// "Remove the constant" and Delete name the arm of a `yield` (commands.md 6.7); a click on its box gives it the focus, as
/// on a node.
#[test]
fn the_constant_of_an_arm_is_removed_with_its_arm() {
    let drawn = drawing(PARTS, &ViewState::default());
    let at = box_at(&drawn, "y", "false").center();
    let (ctx, mut canvas) = canvas_of(&drawn);
    right_click(&ctx, &mut canvas, at, 0.1);
    let (shapes, _) = frame_with(&ctx, &mut canvas, 0.3, Vec::new());
    let entry = painted_at(&shapes, "RemoveConstant")[0] + Vec2::splat(4.0);
    let (_, intents) = click_with(&ctx, &mut canvas, entry, 0.4, egui::Modifiers::NONE, &Shown::default());
    assert!(intents.contains(&Intent::ClearConstant { to: "y".to_owned(), arm: Some("false".to_owned()) }), "{intents:?}");
    let (ctx, mut canvas) = canvas_of(&drawn);
    click(&ctx, &mut canvas, at, 0.1);
    assert_eq!(canvas.constant_in_focus(), Some(("y".to_owned(), Some("false".to_owned()))));
    // The constant of a `next`, which the drawing joins to its terminal by a wire of its own: Delete removes the constant
    // alone, no wire that `wire.disconnect` would refuse.
    let (ctx, mut canvas) = canvas_of(&drawn);
    click(&ctx, &mut canvas, box_at(&drawn, "z.next.s", "").center(), 0.1);
    assert_eq!(canvas.constant_in_focus(), Some(("z.next.s".to_owned(), None)));
    assert_eq!(canvas.wires_of_terminal(None), []);
}

/// The output of a loop and the `next` of its carry have each a terminal, one on each side of their square, and each its menu;
/// that of the `next` is on its box too.
#[test]
fn the_output_and_the_next_have_each_their_menu() {
    let drawn = drawing(PARTS, &ViewState::default());
    let output = drawn.ports.iter().find(|port| !port.input && port.name == "z").unwrap();
    let next = &drawn.ports[index_of(&drawn, "z.next.s", "")];
    assert_eq!((next.x + 1_600, next.y), (output.x, output.y), "one on each side of the edge");
    let (ctx, mut canvas) = canvas_of(&drawn);
    right_click(&ctx, &mut canvas, wiring::centre(output), 0.1);
    let (shapes, _) = frame_with(&ctx, &mut canvas, 0.3, Vec::new());
    let target = canvas.menu.as_ref().map(|menu| menu.target.clone());
    assert!(matches!(target, Some(Target::Port(port)) if !drawn.ports[port].input), "the output has its menu: {target:?}");
    assert!(painted_at(&shapes, "Constant").is_empty(), "{:?}", texts(&shapes));
    for at in [wiring::centre(next), box_at(&drawn, "z.next.s", "").center()] {
        let (ctx, mut canvas) = canvas_of(&drawn);
        right_click(&ctx, &mut canvas, at, 0.1);
        let (shapes, _) = frame_with(&ctx, &mut canvas, 0.3, Vec::new());
        assert!(!painted_at(&shapes, "Constant").is_empty(), "{:?}", texts(&shapes));
    }
}

/// In tabs, the arms lie on one another: the double-click is on the arm that shows.
#[test]
fn a_double_click_edits_the_arm_that_shows() {
    let text = "labcraft 1\n\nfn f(on: bool) -> (y: f64) {\n    y = match on {\n        true => yield ?\n        false => yield ?\n    }\n}\n";
    let drawn = drawing(text, &ViewState { tabs: true, ..ViewState::default() });
    let key = drawn.arms[0].structure.clone();
    for (rank, arm) in ["true", "false"].into_iter().enumerate() {
        let shown = Shown { arms: [(key.clone(), rank)].into_iter().collect(), ..Shown::default() };
        let (ctx, mut canvas) = canvas_of(&drawn);
        let at = box_at(&drawn, "y", arm).center();
        click_with(&ctx, &mut canvas, at, 0.1, egui::Modifiers::NONE, &shown);
        click_with(&ctx, &mut canvas, at, 0.25, egui::Modifiers::NONE, &shown);
        assert_eq!(canvas.field.as_ref().map(|field| field.kind.clone()), Some(constant("y", arm, false)));
    }
}

/// What the header of a structure reads takes none: the selector of a `match`, what a `for` goes through. No constant of a
/// structure is dragged off its terminal (notation 2.7, "Moving").
#[test]
fn a_header_takes_no_constant_and_none_is_dragged() {
    let text = "labcraft 1\n\nfn f(x: f64, on: bool) -> (y: f64, z: f64) {\n    y = match on {\n        true => yield x\n        false => yield 1.5\n    }\n    z = for i in 0..10, carry s = 0.5 {\n        next s = x\n    }\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let takes = |name: &str, arm: &str| fields::takes_constant(&drawn, &drawn.ports[index_of(&drawn, name, arm)]);
    assert!(!takes("y.0", "") && !takes("z.i", ""));
    assert!(takes("y", "true") && takes("y", "false") && takes("z.s", "") && takes("z.next.s", ""));
    // An output of the function takes a wire alone (commands.md 6.7).
    assert!(!takes("output y", ""));
    for (name, arm) in [("y", "false"), ("z.s", "")] {
        let at = box_at(&drawn, name, arm).center();
        assert!(fields::pill_under(&drawn, at, &|_| true).is_none(), "{name}");
        assert!(fields::box_under(&drawn, at, &|_| true).is_some(), "{name}");
    }
}

/// What a `collect` and a `last` take (decision of the owner, 2026-12-20, #741): the double-click on their box, and Enter
/// on their terminal, open the field of the constant, as on an `until` of the same edge.
#[test]
fn a_collect_and_a_last_take_a_constant() {
    let text = "labcraft 1\n\nuse array\nuse core\n\nfn f(v: [f64]) -> (n: i32, z: f64) {\n    w, l = for a in v {\n        collect ?\n        last 2.5\n    }\n    n = array.len(w)\n    z = core.add(l, l)\n}\n";
    let drawn = drawing(text, &ViewState::default());
    for (part, held, opens) in [("collect", false, ""), ("last", true, "2.5")] {
        let port = drawn.ports.iter().position(|port| port.input && port.frame && port.part.starts_with(part));
        let port = port.unwrap_or_else(|| panic!("no input of the {part}"));
        let name = drawn.ports[port].name.clone();
        let expected = Some((FieldKind::Constant { to: name.clone(), arm: None, held }, opens.to_owned(), None));
        let (ctx, mut canvas) = canvas_of(&drawn);
        let at = fields::units(drawn.ports[port].constant.unwrap_or_else(|| panic!("{part} draws no box"))).center();
        let intents = double_click(&ctx, &mut canvas, at, 0.1);
        assert_eq!(opened(&canvas, &intents), expected, "the double-click on {part} ({name})");
        let (ctx, mut canvas) = canvas_of(&drawn);
        click(&ctx, &mut canvas, Pos2::new(1.0, 1.0), 0.1);
        canvas.port_focus = Some(port);
        let (_, _, intents) = frame_shown(&ctx, &mut canvas, 0.5, vec![key(egui::Key::Enter, egui::Modifiers::NONE)], &Shown::default());
        assert_eq!(opened(&canvas, &intents), expected, "Enter on {part} ({name})");
    }
}
