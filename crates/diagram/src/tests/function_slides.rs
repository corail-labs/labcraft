//! The squares of the function that slide along its edges (#1497, architecture 12.4): what the preview draws is what the drawing after the drop
//! draws, the entry `input x at y` or `output y at y` of each height written by hand (spec 11).

use super::{drawing_seen, drawn_as_after_the_drop};
use crate::{Drawing, Port, Shape, ViewState, preview_slide};

/// Inputs of each kind: one that a call gives, read by three nodes, one with a default, an array with one, one with a long name that nothing
/// reads, and the error, with its `none`; its outputs, the error too.
const KINDS: &str = "labcraft 1

use core
use time

fn main(x: f64[V], gain: f64 = 2.5, steps: [f64] = [1.0, 2.0], a_name_that_is_rather_long: bool, err: error = none) -> (y: f64[V], z: f64[V], err: error) {
    a = core.mul(x, gain)
    b = core.add(x, a)
    c = core.sub(b, x)
    y = core.neg(c)
    z = core.abs(b)
    err = time.wait(1 s, err: err)
}
";

/// The heights of the terminals of [`KINDS`], 80 between two of an edge, its nodes and its frame, which a slide does not change.
const HEIGHTS: [(&str, i64); 8] = [
    ("input x", 40),
    ("input gain", 120),
    ("input steps", 200),
    ("input a_name_that_is_rather_long", 280),
    ("input err", 400),
    ("output y", 40),
    ("output z", 120),
    ("output err", 400),
];
const NODES: &str = "frame size (960, 560)\n    node a at (320, 96)\n    node b at (440, 160)\n    node c at (560, 96)\n    node y at (680, 0)\n    node z at (680, 200)\n    node err at (440, 480)";

fn seen(program: &str) -> Drawing {
    // A wire left open, and a hole written as a default.
    drawing_seen(&[("main.lcf", program)], &["LC2101", "LC3017", "LC5025"], &ViewState::default())
}

/// The terminal of the function that an entry names, by its place among the ports.
fn at_of(drawing: &Drawing, terminal: &str) -> usize {
    let (kind, name) = terminal.split_once(' ').unwrap();
    let found = |port: &Port| port.frame && port.placed.is_none() && port.caption == name && port.input == (kind == "output");
    drawing.ports.iter().position(found).unwrap_or_else(|| panic!("no {terminal}"))
}

/// Slides `terminal` of `head`, its others at `heights`, to `to`: the preview is the drawing after the drop, when the drop moves nothing else
/// (checked). The groups drawn otherwise.
fn holds_after_the_drop(head: &str, heights: &[(&str, i64)], rest: &str, terminal: &str, to: i64) -> usize {
    let of = |y: Option<i64>| {
        let entry = |&(name, at): &(&str, i64)| format!("    {name} at {}\n", y.filter(|_| name == terminal).unwrap_or(at));
        let entries: String = heights.iter().map(entry).collect();
        seen(&format!("{head}\nlayout {{\n{entries}{rest}}}\n"))
    };
    let (before, after) = (of(None), of(Some(to)));
    let (_, from) = heights.iter().find(|(name, _)| *name == terminal).unwrap();
    let what = format!("{terminal} from {from} to {to}, {rest}");
    let at = at_of(&before, terminal);
    let another = before.ports.iter().zip(&after.ports).enumerate().find(|(index, (was, now))| *index != at && (was.x, was.y) != (now.x, now.y));
    assert!(another.is_none(), "the drop moved another terminal, {another:?}: {what}");
    assert_eq!(after.ports[at].y - before.ports[at].y, (to - from) * 100, "{what}");
    let preview = preview_slide(&before, at, (to - from) * 100);
    drawn_as_after_the_drop(&before, &after, &preview, &what);
    preview.len()
}

/// The square, its name, its unit, what stands outside and its wires, to one node or to several: nothing changes shape at the drop. Above, below
/// and past another one of its edge.
#[test]
fn a_square_of_the_function_that_slides_is_drawn_as_after_the_drop() {
    let nodes = format!("    {NODES}\n");
    let edge = |terminal: &str| terminal.starts_with("input ");
    for (terminal, _) in HEIGHTS {
        for to in [24, 32, 72, 80, 160, 240, 320, 344] {
            if HEIGHTS.iter().any(|&(other, y)| other != terminal && edge(other) == edge(terminal) && (y - to).abs() < 24) {
                continue;
            }
            let wired = !matches!(terminal, "input steps" | "input a_name_that_is_rather_long");
            // At least the edges, and the wire when one reaches it.
            let least = 1 + usize::from(wired);
            assert!(holds_after_the_drop(KINDS, &HEIGHTS, &nodes, terminal, to) >= least, "{terminal} to {to}");
        }
    }
}

/// A `?` written as a default, a function reference, and an open wire, which starts at the square: each follows.
#[test]
fn a_hole_a_reference_and_an_open_wire_follow_the_square() {
    let head = "labcraft 1

use core

fn main(x: f64, gain: f64 = ?, f: fn(f64) -> (f64)) -> (y: f64) {
    y = core.mul(x, gain)
}
";
    let heights = [("input x", 40), ("input gain", 120), ("input f", 200), ("output y", 80)];
    for open in ["", "    wire x -> ? at (200, 240)\n", "    wire x -> ? via (120, 160) (120, 240) at (200, 240)\n"] {
        let rest = format!("    frame size (480, 320)\n    node y at (320, 0)\n{open}");
        for (terminal, to) in [("input x", 56), ("input x", 16), ("input gain", 144), ("input f", 280), ("output y", 112)] {
            holds_after_the_drop(head, &heights, &rest, terminal, to);
        }
    }
}

/// The default of each type, whose box has its own shape outside.
#[test]
fn a_default_of_each_type_follows_the_square() {
    let defaults = [
        ("f64", "2.5"),
        ("f64[V]", "2.5 V"),
        ("i32", "3"),
        ("bool", "true"),
        ("string", "\"a text\""),
        ("duration", "10 ms"),
        ("error", "none"),
        ("[f64]", "[1.0, 2.0]"),
        ("[[f64]]", "[[1.0], [2.0, 3.0]]"),
        ("[bool]", "[true, false]"),
        ("[string]", "[\"a\", \"b\"]"),
    ];
    for (ty, default) in defaults {
        let head = format!("labcraft 1\n\nuse core\n\nfn main(x: f64, k: {ty} = {default}) -> (y: f64) {{\n    y = core.neg(x)\n}}\n");
        let rest = "    frame size (480, 320)\n    node y at (320, 0)\n";
        for to in [72, 200] {
            assert!(holds_after_the_drop(&head, &[("input x", 40), ("input k", 120), ("output y", 40)], rest, "input k", to) > 0, "{ty}");
        }
    }
}

/// By hand: the square is 12 wide across the edge, its terminal 8 inside; a move by nothing draws nothing, and an element parameter has no square.
#[test]
fn a_move_by_nothing_and_an_element_parameter_draw_nothing_otherwise() {
    let entries: String = HEIGHTS.iter().map(|(name, at)| format!("    {name} at {at}\n")).collect();
    let drawing = seen(&format!("{KINDS}\nlayout {{\n{entries}}}\n"));
    for (terminal, _) in HEIGHTS {
        assert!(preview_slide(&drawing, at_of(&drawing, terminal), 0).is_empty(), "{terminal}");
    }
    let drawing = seen("labcraft 1\n\nuse ui\n\nfn main(x: f64, shown: element f64) -> () {\n    put = ui.set(shown, x)\n}\n");
    assert!(preview_slide(&drawing, at_of(&drawing, "input shown"), 800).is_empty());
}

/// Two inputs that the file writes 8 apart, and an input and an output at one height in a narrow function: one slides, the other stays.
#[test]
fn a_square_of_the_function_slides_alone() {
    let texts = |shapes: &[Shape]| {
        let of = |shape: &Shape| match shape {
            Shape::Text { y, runs, .. } => Some((runs.iter().map(|run| run.text.as_str()).collect::<String>(), *y)),
            _ => None,
        };
        shapes.iter().filter_map(of).collect::<Vec<_>>()
    };
    let near = "labcraft 1\n\nfn main(x: f64, k: f64) -> (y: f64) {\n    y = x\n}\n\nlayout {\n    input x at 80\n    input k at 88\n    output y at 80\n}\n";
    let narrow =
        "labcraft 1\n\nfn main(x: f64) -> (an_output: f64) {\n    an_output = x\n}\n\nlayout {\n    input x at 80\n    output an_output at 80\n}\n";
    for (program, terminal, name) in
        [(near, "input x", "x"), (near, "input k", "k"), (near, "output y", "y"), (narrow, "input x", "x"), (narrow, "output an_output", "an_output")]
    {
        let drawing = seen(program);
        let edges = drawing.groups.iter().position(|group| group.terminals.is_some()).unwrap();
        let preview = preview_slide(&drawing, at_of(&drawing, terminal), 4_800);
        let (_, shapes) = preview.iter().find(|(index, _)| *index == edges).expect("the edges");
        let moved: Vec<_> = texts(&drawing.groups[edges].shapes).into_iter().zip(texts(shapes)).filter(|(was, now)| was != now).collect();
        // Its name, and the `?` outside of an input.
        assert!(moved.iter().all(|((text, was), (_, now))| (text == name || text == "?") && now - was == 4_800), "{terminal}: {moved:?}");
        assert!(moved.iter().any(|((text, _), _)| text == name), "{terminal}: {moved:?}");
    }
}

/// A body past the budget of the preview keeps no routing: the wires of the square go square to where it is, and the square follows.
#[test]
fn past_the_budget_the_wires_of_the_function_go_square() {
    let entries: String = HEIGHTS.iter().map(|(name, at)| format!("    {name} at {at}\n")).collect();
    let mut drawing = seen(&format!("{KINDS}\nlayout {{\n{entries}    {NODES}\n}}\n"));
    drawing.routing.iter_mut().for_each(|routing| *routing = Default::default());
    for (terminal, count) in [("input x", 3), ("output y", 1)] {
        let at = at_of(&drawing, terminal);
        let (x, y, is_output) = (drawing.ports[at].x, drawing.ports[at].y, drawing.ports[at].input);
        let preview = preview_slide(&drawing, at, 2_400);
        let ends = |at: (i64, i64)| {
            let shapes = preview.iter().flat_map(|(_, shapes)| shapes);
            let end = |points: &Vec<(i64, i64)>| if is_output { points.last().copied() } else { points.first().copied() };
            shapes.filter(|shape| matches!(shape, Shape::Wire { points, .. } if end(points) == Some(at))).count()
        };
        assert_eq!((ends((x, y + 2_400)), ends((x, y))), (count, 0), "{terminal}");
    }
}
