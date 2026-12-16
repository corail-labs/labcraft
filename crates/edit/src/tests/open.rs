//! The open wire and the size of a constant (commands.md 9.11, spec 11): `wire.leave`, `node.resize`, and what the other
//! commands do with each. Every expected text is written by hand, from the canonical order of spec 5.2: the entries `node`
//! by name, then `wire`, an open one among the wires of its value.

use super::{FILE, Table, connect, delete, gives, refused, run, text};
use crate::{EditError, Edited, Files, Judge, Limits, Lookup, Op, Place, Point, apply};

fn point(x: i64, y: i64) -> Point {
    Point { x, y }
}

fn leave(from: &str, at: (i64, i64), via: &[(i64, i64)]) -> Op {
    let via = via.iter().map(|&(x, y)| point(x, y)).collect();
    Op::WireLeave { file: FILE.to_owned(), from: from.to_owned(), within: Default::default(), at: point(at.0, at.1), via }
}

fn leave_inside(from: &str, inside: Option<&str>, arm: Option<&str>) -> Op {
    let within = crate::Within { inside: inside.map(str::to_owned), arm: arm.map(str::to_owned) };
    Op::WireLeave { file: FILE.to_owned(), from: from.to_owned(), within, at: point(8, 8), via: Vec::new() }
}

fn unwire(wire: &str, at: Option<(i64, i64)>) -> Op {
    Op::WireDisconnect { file: FILE.to_owned(), wire: wire.to_owned(), arm: None, at: at.map(|(x, y)| point(x, y)) }
}

fn route(wire: &str, at: Option<(i64, i64)>, via: &[(i64, i64)]) -> Op {
    let via = via.iter().map(|&(x, y)| point(x, y)).collect();
    Op::WireRoute { file: FILE.to_owned(), wire: wire.to_owned(), arm: None, at: at.map(|(x, y)| point(x, y)), via }
}

fn resize(node: &str, size: Option<(i64, i64)>) -> Op {
    Op::NodeResize { file: FILE.to_owned(), node: node.to_owned(), size: size.map(|(w, h)| point(w, h)) }
}

fn rename(value: &str, name: &str) -> Op {
    Op::ValueRename { file: FILE.to_owned(), value: value.to_owned(), name: name.to_owned() }
}

fn set(constant: &str, value: &str) -> Op {
    Op::ConstantSet { file: FILE.to_owned(), constant: constant.to_owned(), value: value.to_owned() }
}

fn arrange(nodes: Option<&[&str]>, wires: &[&str]) -> Op {
    Op::LayoutArrange {
        file: FILE.to_owned(),
        nodes: nodes.map(|nodes| nodes.iter().map(|node| (*node).to_owned()).collect()),
        wires: wires.iter().map(|wire| labcraft_types::WireName::new((*wire).to_owned())).collect(),
        terminals: Vec::new(),
        within: Default::default(),
    }
}

/// A judge that draws the node of line 6, `names` of [`CONSTANTS`], at (24, 40).
struct Drawn;

impl Judge for Drawn {
    fn callable(&self, file: &str, call: &str) -> Lookup {
        Table.callable(file, call)
    }
    fn errors(&self, file: &str, text: &str) -> Vec<labcraft_types::Diagnostic> {
        Table.errors(file, text)
    }
    fn places(&self, _: &str, _: &str) -> Vec<Place> {
        vec![Place { line: 6, name: "names".to_owned(), at: point(24, 40), absolute: point(24, 40) }]
    }
}

fn run_drawn(before: &str, op: Op) -> Result<Edited, EditError> {
    let before = text(before);
    let mut files = Files::new();
    files.insert(FILE, &before);
    apply(&files, &op, &Drawn, &Limits::default())
}

const TWO: &str = "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.abs(x)\n    y = core.abs(a)\n}\n";

fn two(entries: &str) -> String {
    format!("{TWO}\nlayout {{\n{entries}}}\n")
}

// wire.leave

#[test]
fn a_wire_is_left_open_with_its_bends_and_its_end() {
    let edited = gives(TWO, leave("a", (220, 96), &[(110, 56), (110, 96)]), &two("    wire a -> ? via (110, 56) (110, 96) at (220, 96)\n"));
    assert_eq!(edited.names.get("wire").map(String::as_str), Some("a -> ?"));
    assert!(edited.renamed.is_empty());
    // An input of the function too, with no bend.
    gives(TWO, leave("x", (-8, 96), &[]), &two("    wire x -> ? at (-8, 96)\n"));
}

#[test]
fn the_same_end_replaces_and_another_end_adds() {
    let before = two("    wire a -> ? via (110, 56) at (220, 96)\n");
    gives(&before, leave("a", (220, 96), &[]), &two("    wire a -> ? at (220, 96)\n"));
    gives(&before, leave("a", (300, 96), &[]), &two("    wire a -> ? via (110, 56) at (220, 96)\n    wire a -> ? at (300, 96)\n"));
}

#[test]
fn an_open_wire_starts_at_a_whole_value() {
    let labelled = TWO.replace("    a = ", "    #first: a = ");
    for from in ["#first", "1.5", "\"text\"", "[1, 2]", "true", "a.volts"] {
        let error = refused(&labelled, leave(from, (8, 8), &[]), "params.invalid");
        assert_eq!(error.parameter, Some("from"), "{from}");
    }
    let error = refused(TWO, leave("b", (8, 8), &[]), "edit.unknown");
    assert_eq!(error.parameter, Some("from"));
    // Its coordinates are those of the section (spec 11): a million at most.
    refused(TWO, leave("a", (1_000_001, 8), &[]), "params.invalid");
    refused(TWO, leave("a", (8, 8), &[(0, -1_000_001)]), "params.invalid");
}

#[test]
fn an_output_without_a_name_gets_one() {
    // The output of `core.abs`, `result`, says nothing: the function names the value (N-14).
    let before = "use core\n\nfn f(x: f64) -> (y: f64) {\n    _ = core.abs(x)\n    y = x\n}\n";
    let after = "use core\n\nfn f(x: f64) -> (y: f64) {\n    abs = core.abs(x)\n    y = x\n}\n\nlayout {\n    wire abs -> ? at (8, 8)\n}\n";
    let edited = gives(before, leave("@6.result", (8, 8), &[]), after);
    assert_eq!(edited.names.get("wire").map(String::as_str), Some("abs -> ?"));
}

/// A `for` whose body binds `a`, as the body of the function does: no name of `layout` tells them apart (spec 11).
const TWICE: &str = "use core\n\nfn f(x: f64, v: [f64]) -> (y: f64) {\n    _ = for e in v {\n        a = core.abs(e)\n        b = core.abs(a)\n        collect b\n    }\n    a = core.abs(x)\n    y = core.abs(a)\n}\n";

#[test]
fn a_name_of_several_bodies_is_told_apart() {
    // The value of the body of the function keeps its name: the one of the structure takes the suffix of N-14.
    let outer = "use core\n\nfn f(x: f64, v: [f64]) -> (y: f64) {\n    _ = for e in v {\n        a2 = core.abs(e)\n        b = core.abs(a2)\n        collect b\n    }\n    a = core.abs(x)\n    y = core.abs(a)\n}\n\nlayout {\n    wire a -> ? at (8, 8)\n}\n";
    let edited = gives(TWICE, leave("a", (8, 8), &[]), outer);
    let renamed: Vec<(&str, &str)> = edited.renamed.iter().map(|renamed| (renamed.from.as_str(), renamed.to.as_str())).collect();
    assert_eq!(renamed, [("a", "a2")]);
    // The value of the structure, named by its node, takes the name itself.
    let inner = outer.replace("wire a -> ?", "wire a2 -> ?");
    let edited = gives(TWICE, leave("@7.result", (8, 8), &[]), &inner);
    assert_eq!(edited.names.get("wire").map(String::as_str), Some("a2 -> ?"));
    assert_eq!(edited.renamed.len(), 1);
}

#[test]
fn a_carry_of_the_name_of_the_output_of_its_loop_takes_its_own() {
    let before = "use core\n\nfn f(v: [f64]) -> (n: f64) {\n    n = for e in v, carry n = 0.0 {\n        next n = core.add(n, e)\n    }\n}\n";
    let after = "use core\n\nfn f(v: [f64]) -> (n: f64) {\n    n = for e in v, carry n2 = 0.0 {\n        next n2 = core.add(n2, e)\n    }\n}\n\nlayout {\n    wire n -> ? at (8, 8)\n}\n";
    gives(before, leave("n", (8, 8), &[]), after);
    // The carry itself, by its loop (decision of the owner, 2026-12-16).
    let edited = gives(before, leave_inside("n", Some("n"), None), &after.replace("wire n ->", "wire n2 ->"));
    assert_eq!(edited.names.get("wire").map(String::as_str), Some("n2 -> ?"));
    let error = refused(before, leave_inside("v", Some("n"), None), "edit.unknown");
    assert_eq!(error.parameter, Some("from"));
    assert_eq!(refused(before, leave_inside("n", None, Some("_")), "params.invalid").parameter, Some("arm"));
    assert_eq!(refused(before, leave_inside("n", Some("n"), Some("_")), "params.invalid").parameter, Some("arm"));
}

#[test]
fn a_name_of_a_pattern_is_named_by_its_arm() {
    let before = "use core\n\nfn f(c: Reading) -> (y: f64) {\n    y = match c {\n        Reading.None => yield 0.0\n        Reading.Value(v) => {\n            n = core.add(v, 1.0)\n            yield n\n        }\n    }\n}\n";
    gives(before, leave_inside("n", Some("y"), Some("Reading.Value(v)")), &format!("{before}\nlayout {{\n    wire n -> ? at (8, 8)\n}}\n"));
    gives(before, leave_inside("v", Some("y"), Some("Reading.Value(v)")), &format!("{before}\nlayout {{\n    wire v -> ? at (8, 8)\n}}\n"));
    // Bound in two arms, the name alone says neither.
    let twice = before.replace("yield 0.0", "{\n            n = core.add(1.0, 1.0)\n            yield n\n        }");
    let error = refused(&twice, leave("n", (8, 8), &[]), "edit.ambiguous");
    assert_eq!((error.parameter, error.expected), (Some("from"), vec!["@6".to_owned()]));
    // The first arm, without `arm`, binds nothing.
    refused(before, leave_inside("n", Some("y"), None), "edit.unknown");
}

// The commands that name an open wire.

#[test]
fn an_open_wire_is_removed_by_its_name_and_its_end() {
    let one = two("    wire a -> ? at (220, 96)\n");
    gives(&one, unwire("a -> ?", None), TWO);
    gives(&one, unwire("a -> ?", Some((220, 96))), TWO);
    let several = two("    wire a -> ? at (220, 96)\n    wire a -> ? at (300, 96)\n");
    let error = refused(&several, unwire("a -> ?", None), "edit.ambiguous");
    assert_eq!(error.parameter, Some("at"));
    assert_eq!(error.expected, ["[220, 96]", "[300, 96]"]);
    gives(&several, unwire("a -> ?", Some((220, 96))), &two("    wire a -> ? at (300, 96)\n"));
    refused(&several, unwire("a -> ?", Some((1, 1))), "edit.unknown");
    refused(TWO, unwire("a -> ?", None), "edit.unknown");
    // `at` is the end of an open wire: a wire that reaches an input has none.
    refused(TWO, unwire("a -> y", Some((220, 96))), "params.invalid");
}

#[test]
fn an_open_wire_is_routed_and_keeps_its_end() {
    let one = two("    wire a -> ? at (220, 96)\n");
    let bent = two("    wire a -> ? via (110, 96) at (220, 96)\n");
    gives(&one, route("a -> ?", None, &[(110, 96)]), &bent);
    let several = two("    wire a -> ? at (220, 96)\n    wire a -> ? at (300, 96)\n");
    refused(&several, route("a -> ?", None, &[(110, 96)]), "edit.ambiguous");
    gives(
        &several,
        route("a -> ?", Some((300, 96)), &[(110, 96)]),
        &two("    wire a -> ? at (220, 96)\n    wire a -> ? via (110, 96) at (300, 96)\n"),
    );
    // Arranged, it loses its bends and keeps its end (9.11).
    gives(&bent, arrange(None, &["a -> ?"]), &one);
    gives(&bent, arrange(None, &[]), &one);
}

// What the other commands do with it.

#[test]
fn an_open_wire_follows_a_rename_and_goes_with_its_node() {
    let before = two("    wire a -> ? at (220, 96)\n");
    let renamed =
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    b = core.abs(x)\n    y = core.abs(b)\n}\n\nlayout {\n    wire b -> ? at (220, 96)\n}\n";
    gives(&before, rename("a", "b"), renamed);
    gives(&before, delete(&["a"]), "use core\n\nfn f(x: f64) -> (y: f64) {\n    y = core.abs()\n}\n");
    // The node that reads the value is another matter: the open wire stays.
    let edited = run(&text(&before), delete(&["y"])).unwrap_or_else(|error| panic!("{error:?}"));
    assert!(edited.texts.get(FILE).is_some_and(|text| text.contains("wire a -> ? at (220, 96)")), "{:?}", edited.texts);
}

#[test]
fn a_wire_connected_leaves_the_open_one() {
    // The gesture that wires an open wire removes it itself (9.11, "What a gesture calls").
    let before = "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.abs(x)\n    y = core.abs(?)\n}\n\nlayout {\n    wire a -> ? at (220, 96)\n}\n";
    gives(before, connect("a", "y.x"), &two("    wire a -> ? at (220, 96)\n"));
}

// node.resize

const CONSTANTS: &str =
    "use core\n\nfn f(x: f64) -> (y: f64, t: string) {\n    names = [\"a\", \"b\"]\n    note = \"CONF\"\n    y = core.abs(x)\n    t = note\n}\n";

fn constants(entries: &str) -> String {
    format!("{CONSTANTS}\nlayout {{\n{entries}}}\n")
}

#[test]
fn a_size_goes_on_the_entry_of_the_constant() {
    let placed = constants("    node names at (24, 40)\n");
    let sized = constants("    node names at (24, 40) size (96, 48)\n");
    let edited = gives(&placed, resize("names", Some((96, 48))), &sized);
    assert_eq!(edited.names.get("node").map(String::as_str), Some("names"));
    gives(&sized, resize("names", Some((16, 16))), &constants("    node names at (24, 40) size (16, 16)\n"));
    // `null`: the place stays.
    gives(&sized, resize("names", None), &placed);
    // With no entry, where it stands.
    let edited = run_drawn(CONSTANTS, resize("names", Some((96, 48)))).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(edited.texts.get(FILE).map(String::as_str), Some(text(&sized).as_str()));
}

#[test]
fn only_a_text_or_an_array_has_a_size_of_one_line_at_least() {
    let placed = constants("    node names at (24, 40)\n    node y at (90, 40)\n");
    let error = refused(&placed, resize("y", Some((96, 48))), "params.invalid");
    assert_eq!(error.parameter, Some("node"));
    for (w, h) in [(15, 48), (96, 15), (0, 0), (-96, 48)] {
        let error = refused(&placed, resize("names", Some((w, h))), "params.invalid");
        assert_eq!(error.parameter, Some("size"));
        assert!(error.message.contains("[16, 16]"), "{}", error.message);
    }
    refused(&placed, resize("nowhere", Some((96, 48))), "edit.unknown");
}

#[test]
fn a_new_value_keeps_the_size_it_can_have() {
    let before = constants("    node names at (24, 40) size (96, 48)\n");
    gives(&before, set("names", "\"CONF?\""), &before.replace("[\"a\", \"b\"]", "\"CONF?\""));
    // A number has none: its place stays.
    gives(&before, set("names", "240"), &constants("    node names at (24, 40)\n").replace("[\"a\", \"b\"]", "240"));
}

#[test]
fn a_size_follows_its_constant_and_goes_when_it_is_arranged() {
    let before = constants("    node names at (24, 40) size (96, 48)\n");
    gives(&before, rename("names", "labels"), &before.replace("names", "labels"));
    gives(&before, arrange(Some(&["names"]), &[]), CONSTANTS);
    let moved = Op::NodeMove { file: FILE.to_owned(), nodes: vec!["names".to_owned()], by: point(8, 16) };
    gives(&before, moved, &constants("    node names at (32, 56) size (96, 48)\n"));
}

/// The bends of the wires of a carry to the lines of its loop, which end at the loop, follow the name it takes.
#[test]
fn the_routes_of_a_carry_follow_its_new_name() {
    let before = "use core\n\nfn f(v: [f64]) -> (n: f64, m: [f64]) {\n    n, m = for e in v, carry n = 0.0 {\n        next n = core.add(1.0, e)\n        collect n\n    }\n}\n\nlayout {\n    wire n -> n via (90, 90)\n}\n";
    let after = "use core\n\nfn f(v: [f64]) -> (n: f64, m: [f64]) {\n    n, m = for e in v, carry n2 = 0.0 {\n        next n2 = core.add(1.0, e)\n        collect n2\n    }\n}\n\nlayout {\n    wire n2 -> ? at (8, 8)\n    wire n2 -> n via (90, 90)\n}\n";
    gives(before, leave_inside("n", Some("n"), None), after);
}

#[test]
fn a_branch_arranged_straightens_the_wires_of_its_heads() {
    let program = |via: &str| {
        format!(
            "use core\n\nfn f(v: [f64]) -> (y: [f64]) {{\n    y = for e in v {{\n        a = core.abs(e)\n        collect a\n    }}\n}}\n\nlayout {{\n    wire e -> ?{via} at (90, 90)\n}}\n"
        )
    };
    let inside = Op::LayoutArrange {
        file: FILE.to_owned(),
        nodes: None,
        wires: Vec::new(),
        terminals: Vec::new(),
        within: crate::Within { inside: Some("y".to_owned()), arm: None },
    };
    gives(&program(" via (40, 40)"), inside, &program(""));
}

#[test]
fn an_open_wire_has_no_arm() {
    let one = two("    wire a -> ? at (220, 96)\n");
    let arm = Some("true".to_owned());
    let off = Op::WireDisconnect { file: FILE.to_owned(), wire: "a -> ?".to_owned(), arm: arm.clone(), at: None };
    assert_eq!(refused(&one, off, "params.invalid").parameter, Some("arm"));
    let bent = Op::WireRoute { file: FILE.to_owned(), wire: "a -> ?".to_owned(), arm, at: None, via: vec![point(8, 8)] };
    assert_eq!(refused(&one, bent, "params.invalid").parameter, Some("arm"));
}

/// Two entries with one end (`LC5007`) are one wire for each command, and one is left at most.
#[test]
fn two_entries_with_one_end_are_one_wire() {
    let twice = two("    wire a -> ? at (220, 96)\n    wire a -> ? via (8, 8) at (220, 96)\n");
    gives(&twice, unwire("a -> ?", None), TWO);
    gives(&twice, unwire("a -> ?", Some((220, 96))), TWO);
    gives(&twice, leave("a", (220, 96), &[]), &two("    wire a -> ? at (220, 96)\n"));
    gives(&twice, route("a -> ?", None, &[(110, 96)]), &two("    wire a -> ? via (110, 96) at (220, 96)\n"));
}

/// The size of a constant is judged once for constants that name one another, and a name in many bodies is told apart in one walk:
/// with thousands of each, this test takes minutes when each one walks the function again.
#[test]
fn many_constants_and_many_bodies_are_walked_once() {
    let many = 3000;
    let lines: String = (1..many).map(|at| format!("    a{at} = [a{}]\n", at - 1)).collect();
    let entries: String = (0..many).map(|at| format!("    node a{at} at (0, {at}) size (96, 48)\n")).collect();
    let chained = format!("use core\n\nfn f(x: f64) -> (y: f64) {{\n    a0 = [1.0]\n{lines}    y = core.abs(x)\n}}\n\nlayout {{\n{entries}}}\n");
    let edited = run(&text(&chained), leave("x", (8, 8), &[])).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(edited.texts.get(FILE).map(|text| text.matches(" size (96, 48)").count()), Some(many));
    let loops = "    _ = for e in v {\n        t = core.abs(e)\n        collect t\n    }\n".repeat(1500);
    let bodies = format!("use core\n\nfn f(x: f64, v: [f64]) -> (y: f64) {{\n{loops}    t = core.abs(x)\n    y = core.abs(t)\n}}\n");
    let edited = run(&text(&bodies), leave("t", (8, 8), &[])).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(edited.renamed.len(), 1500);
}
