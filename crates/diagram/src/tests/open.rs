//! An open wire drawn (visual notation 2.7, spec 11): dashed in `mark.invalid` from its value through its bends to a hollow
//! end, with the tooltip of that end, in the frame of its value.

use super::{checked, in_body, index_of};
use crate::shape::Pattern;
use crate::svg;
use crate::{DiagramLimits, Drawing, Drawn, Group, Shape, ViewState, draw};

const PLAIN: &str = "labcraft 1

use core

fn main(a: f64, c: bool) -> (y: f64) {
    w = core.neg(a)
    y = loop carry v = w {
        half = core.mul(v, 0.5)
        next v = half
        until c
    }
}
";

/// The drawing of `main.lcf`, its open wires being errors that leave it drawn.
fn drawing_of(main: &str) -> Drawing {
    let (checked, names) = checked(&[("main.lcf", main)]);
    let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, &ViewState::default(), &DiagramLimits::default()) else {
        panic!()
    };
    drawing
}

fn with(entries: &str) -> Drawing {
    drawing_of(&format!("{PLAIN}\nlayout {{\n{entries}}}\n"))
}

pub(super) fn open_of(drawing: &Drawing) -> Vec<&Group> {
    drawing.groups.iter().filter(|group| group.wire.as_ref().is_some_and(|wire| wire.left_open.is_some())).collect()
}

/// The points of the wire, and the centre of its hollow end.
fn shapes_of(group: &Group) -> (Vec<(i64, i64)>, (i64, i64)) {
    let points = group.shapes.iter().find_map(|shape| match shape {
        Shape::Wire { points, style } => {
            assert_eq!((style.token, style.pattern), ("mark.invalid", Pattern::Dashed));
            Some(points.clone())
        }
        _ => None,
    });
    let end = group.shapes.iter().find_map(|shape| match shape {
        Shape::Circle { x, y, paint, .. } => {
            assert!(paint.stroke.is_some());
            Some((*x, *y))
        }
        _ => None,
    });
    (points.unwrap(), end.unwrap())
}

#[test]
fn an_open_wire_goes_through_its_bends_to_its_end() {
    let drawing = with("    wire w -> ? via (200, 300) at (260, 340)\n");
    let origin = drawing.bodies[0].origin;
    let at = |x: i64, y: i64| (origin.0 + x * 100, origin.1 + y * 100);
    let [group] = open_of(&drawing)[..] else { panic!("one open wire") };
    let (points, end) = shapes_of(group);
    assert_eq!(end, at(260, 340));
    assert_eq!(points.last(), Some(&at(260, 340)));
    assert!(points.contains(&at(200, 300)), "{points:?}");
    assert!(points.windows(2).all(|pair| pair[0].0 == pair[1].0 || pair[0].1 == pair[1].1), "{points:?}");
    // It leaves where the wire of `w` that reaches the loop leaves.
    let wired = drawing.groups.iter().filter_map(|group| group.wire.as_ref()).find(|wire| wire.value == "w" && !wire.readers.is_empty()).unwrap();
    assert_eq!(points.first(), wired.readers[0].1.first());
    // The frame of the function holds its end.
    assert!(in_body(&drawing, 0, end));
    let hint = drawing.hints.iter().find(|hint| hint.text == "`w` goes nowhere yet").unwrap();
    assert_eq!((hint.x + hint.width / 2, hint.y + hint.height / 2), end);
    let svg = svg(&drawing, crate::Theme::Both);
    assert!(svg.contains("<g data-wire=\"w\" data-from=\"w.result\">"), "{svg}");
}

#[test]
fn an_open_wire_of_a_loop_stays_in_its_frame() {
    // Right of what the loop holds and above its corner: its frame grows to hold the end, as it does for a node.
    let drawing = with("    wire half -> ? at (700, -60)\n");
    let body = drawing.placed.iter().find(|placed| placed.key == "y").unwrap().holds[0];
    let [group] = open_of(&drawing)[..] else { panic!("one open wire") };
    let (points, end) = shapes_of(group);
    let origin = drawing.bodies[body].origin;
    assert_eq!(end, (origin.0 + 70_000, origin.1 - 6_000));
    assert!(points.iter().all(|&point| in_body(&drawing, body, point)), "{points:?} in {:?}", drawing.bodies[body].frame);
}

#[test]
fn an_input_starts_at_the_edge_of_its_frame_and_a_carry_at_its_terminal_inside() {
    let drawing = with("    wire a -> ? at (300, 300)\n");
    let [group] = open_of(&drawing)[..] else { panic!("one open wire") };
    assert_eq!(shapes_of(group).0[0].0, drawing.bodies[0].frame.0);
    let drawing = with("    wire v -> ? at (300, 300)\n");
    let body = drawing.placed.iter().find(|placed| placed.key == "y").unwrap().holds[0];
    let [group] = open_of(&drawing)[..] else { panic!("one open wire") };
    // The square of 12 on the edge, and its terminal of 6 a unit over it: 6 + 3 - 1 (notation 5).
    assert_eq!(shapes_of(group).0[0].0, drawing.bodies[body].frame.0 + 800);
}

#[test]
fn one_end_is_drawn_once_and_a_name_of_two_bodies_not_at_all() {
    let drawing = with("    wire w -> ? at (300, 300)\n    wire w -> ? via (1, 1) at (300, 300)\n    wire w -> ? at (300, 340)\n");
    assert_eq!(open_of(&drawing).len(), 2);
    let twice = PLAIN.replace("half", "w");
    let drawing = drawing_of(&format!("{twice}\nlayout {{\n    wire w -> ? at (300, 300)\n}}\n"));
    assert!(open_of(&drawing).is_empty());
}

/// `docs/cli.md` 7.2: the mark of `LC5025` is the open wire itself; the wire of the same value that reaches its node is sound.
#[test]
fn the_mark_of_an_open_wire_leaves_the_other_wires_of_its_value() {
    // `w` is a line, `v` a carry, `a` an input, `y` an output.
    for name in ["w", "v", "a", "y"] {
        let main = format!("{PLAIN}\nlayout {{\n    wire {name} -> ? at (300, 300)\n}}\n");
        let (checked, _) = checked(&[("main.lcf", &main)]);
        let mut drawing = drawing_of(&main);
        crate::mark(&mut drawing, checked.report.diagnostics());
        let [mark] = &drawing.marks[..] else { panic!("{:?}", drawing.marks) };
        assert_eq!(mark.code, "LC5025");
        let [group] = open_of(&drawing)[..] else { panic!("one open wire") };
        assert_eq!(mark.shapes, group.shapes, "{name}");
    }
    // Of two open wires of one value, each error marks its own.
    let main = format!("{PLAIN}\nlayout {{\n    wire w -> ? at (300, 300)\n    wire w -> ? at (300, 340)\n}}\n");
    let (checked, _) = checked(&[("main.lcf", &main)]);
    let mut drawing = drawing_of(&main);
    crate::mark(&mut drawing, checked.report.diagnostics());
    let marked: Vec<_> = drawing.marks.iter().map(|mark| &mark.shapes).collect();
    assert_eq!(marked, open_of(&drawing).into_iter().map(|group| &group.shapes).collect::<Vec<_>>());
}
