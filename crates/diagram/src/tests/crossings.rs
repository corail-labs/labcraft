//! The squares on the edge of a structure where a value crosses it (notation 5): what each draws, and that nothing is drawn over
//! one. Each length is worked out by hand from the notation: a square of 12, a terminal of 6 whose centre is 8 from the edge, so
//! that a number reaches 11 on each side; the bracket of an array 5.5 from the centre of its terminal, 13.5.

use super::drawing_seen;
use crate::crossing::Crossing;
use crate::graph::{Base, Edge, Family, FrameTerminal, Within};
use crate::{Detail, Drawing, Shape, ViewState, extent};

/// Programs that hold a square of each kind, and many of them at once.
const FAMILY: &str = "labcraft 1

use core
use time

fn main(readings: [f64], gain: f64, on: bool, err: error) -> (total: f64, scaled: [f64], latest: f64, y: f64, err: error) {
    total, err, scaled, latest = for r in readings, i in 0..3, carry sum = 0.0, carry e = err {
        s = core.mul(r, gain)
        m = match on {
            true => {
                t = core.add(s, gain)
                yield t
            }
            false => yield sum
        }
        e2 = time.wait(1 ms, err: e)
        next e = e2
        next sum = core.add(sum, m)
        collect s
        last s
    }
    y = core.neg(gain)
}
";

fn terminal(edge: Edge, dimensions: u8, start: Option<&str>) -> FrameTerminal {
    let mut terminal = super::terminal("x", labcraft_types::TyId::ERROR, Base::Number);
    terminal.family = Family { base: Base::Number, dimensions };
    let wired = start.map_or(0, |text| text.matches('\u{B7}').count());
    FrameTerminal { start: start.map(str::to_owned), wired, within: Within::Loop, ..FrameTerminal::new(terminal, edge) }
}

/// The filled circles of a number, their centres across.
fn circles(shapes: &[Shape]) -> Vec<i64> {
    let mut found: Vec<i64> = shapes.iter().filter_map(|shape| if let Shape::Circle { x, .. } = shape { Some(*x) } else { None }).collect();
    found.sort_unstable();
    found
}

/// The one rectangle of `shapes`: from where to where across, and whether it is full.
fn square(shapes: &[Shape]) -> (i64, i64, bool) {
    let [Shape::Rect { x, width, paint, .. }] = shapes else { panic!("one square: {shapes:?}") };
    (*x, x + width, paint.stroke.is_none())
}

#[test]
fn a_square_has_a_terminal_on_each_side_and_is_full_for_a_passage_alone() {
    for (edge, full) in [(Edge::Notch, true), (Edge::Register, false), (Edge::In, false), (Edge::Collect, false), (Edge::Last, false)] {
        let of = terminal(edge, 0, None);
        for right in [false, true] {
            let drawn = Crossing::of(&of).unwrap().drawn((0, 0), right);
            assert_eq!(square(&drawn.square), (-600, 600, full), "{edge:?}");
            assert_eq!(circles(&drawn.fine), [-800, 800], "{edge:?}");
        }
    }
    // What does not cross the edge of its frame has none: an `until`, a value that an arm binds; in an arm, an outer value.
    assert!(Crossing::of(&terminal(Edge::Until, 0, None)).is_none());
    let in_an_arm = FrameTerminal { within: Within::Arm { binds: false }, ..terminal(Edge::Notch, 0, None) };
    assert!(Crossing::of(&in_an_arm).is_none() && in_an_arm.bare());
}

/// The arrow of a carry is in the middle of its square, as large as the other signs: at 13, 1017/2048 of it high from the baseline (read
/// in Hack), 6.46, so that the baseline is 3.23 under the middle; its cell of 1233/2048, 7.83, starts 3.91 before it.
#[test]
fn the_arrow_of_a_carry_is_in_the_middle_of_its_square() {
    let of = terminal(Edge::Register, 0, None);
    let drawn = Crossing::of(&of).unwrap().drawn((0, 0), false);
    let arrow = drawn.fine.iter().find_map(|shape| if let Shape::Text { x, y, size, .. } = shape { Some((*x, *y, *size)) } else { None });
    let (x, y, size) = arrow.expect("the arrow");
    assert_eq!(size, 1300);
    assert!((x + 391).abs() <= 2 && (y - 323).abs() <= 2, "{x}, {y}");
}

/// The array that a `for` takes apart is outside, that of a `collect` too, each with one bracket, on the side of its wire.
#[test]
fn an_array_has_its_bracket_on_the_side_of_its_wire() {
    let brackets = |edge: Edge, dimensions: u8, right: bool| -> Vec<i64> {
        let of = terminal(edge, dimensions, None);
        let drawn = Crossing::of(&of).unwrap().drawn((0, 0), right);
        // An open line whose ends are one above the other: a bracket, whose bar is its second point.
        let bar = |shape: &Shape| match shape {
            Shape::Poly { points, closed: false, .. } if points.len() == 4 && points[0].0 == points[3].0 => Some(points[1].0),
            _ => None,
        };
        drawn.fine.iter().filter_map(bar).collect()
    };
    assert_eq!(brackets(Edge::In, 0, false), [-1350]);
    assert_eq!(brackets(Edge::Collect, 0, true), [1350]);
    assert_eq!(brackets(Edge::Notch, 1, false), [-1350, 1350]);
    assert_eq!(brackets(Edge::Register, 0, false), [0i64; 0]);
}

/// The box of a range reaches as far inside as a square, and grows outside with its text; it has a terminal outside for each
/// bound that a wire gives, a place apart, and none for a range written whole.
#[test]
fn a_range_grows_outside_and_has_a_terminal_for_each_wired_bound() {
    for (text, outside) in [("0..10", 0), ("0..\u{B7}", 1), ("\u{B7}..10", 1), ("\u{B7}..\u{B7}", 2)] {
        let of = terminal(Edge::Range, 0, Some(text));
        let crossing = Crossing::of(&of).unwrap();
        let drawn = crossing.drawn((0, 0), false);
        let (from, to, full) = square(&drawn.square);
        assert!(from < -600 && to == 600 && !full, "{text}: {from} to {to}");
        let mut expected = vec![from - 200; outside];
        expected.push(800);
        assert_eq!(circles(&drawn.fine), expected, "{text}");
        assert_eq!(crossing.outside_at(), if outside == 0 { 0 } else { 200 - from }, "{text}");
        let Shape::Rect { height, .. } = drawn.square[0] else { panic!() };
        assert_eq!(height, if outside == 2 { 2000 } else { 1200 }, "{text}");
    }
}

/// The room left of a loop is that of what it draws there (notation 2.2, 5.1). `0..100`: its six characters of 5.42 with 3 on
/// each side are 38.5, of which 6 are inside, so its box reaches 32.5 outside and its outline 0.75 more: 40 on the grid of 8, less the
/// margin of 8 of a channel. The first column is 16 from the edge of the function, so the loop is at 48; its bounds, in the box, have
/// no pill outside.
#[test]
fn a_constant_range_takes_the_room_of_its_box_alone() {
    let text = "labcraft 1\n\nfn main() -> (y: i32) {\n    y = for i in 0..100 {\n        last i\n    }\n}\n";
    let drawing = drawing_seen(&[("main.lcf", text)], &[], &ViewState::default());
    assert_eq!(drawing.placed[0].x - drawing.bodies[0].frame.0, 4800);
}

/// Hovering a structure shows the value of each wire that enters it (notation 6.1), at the squares as at the terminals of a header, and
/// of a range, whose terminal is further out.
#[test]
fn the_values_at_the_squares_of_a_structure_show() {
    let text = "labcraft 1\n\nuse core\n\nfn main(xs: [f64], n: i32, k: f64, on: bool) -> (y: f64, z: i32) {\n    y = for x in xs, carry c = k {\n        t = core.mul(x, k)\n        next c = core.add(c, t)\n    }\n    z = match on {\n        true => yield n\n        false => yield 0\n    }\n    w = for i in 0..n {\n        last i\n    }\n}\n";
    for tabs in [false, true] {
        let drawing = drawing_seen(&[("main.lcf", text)], &[], &ViewState { tabs, ..ViewState::default() });
        let valued = crate::Valued { text: "42".to_owned(), error: false, title: "42".to_owned() };
        let overlay = crate::Overlay { wires: (0..drawing.groups.len()).map(|group| (group, valued.clone())).collect(), ..crate::Overlay::default() };
        // `xs`, `k` for the carry and for the body; the selector and `n`; `n`.
        for (node, inputs) in [("y", 3), ("z", 2), ("w", 1)] {
            let placed = drawing.placed.iter().position(|placed| placed.name == node).unwrap();
            assert_eq!(crate::input_boxes(&drawing, &overlay, placed).len(), inputs, "{node}, tabs: {tabs}");
        }
    }
}

/// Whether the drawing shows what is in the arm `within`, each structure in tabs showing its arm `rank`, or its last one.
fn shown(drawing: &Drawing, within: Option<usize>, rank: usize) -> bool {
    let mut at = within;
    while let Some(arm) = at.and_then(|index| drawing.arms.get(index)) {
        let last = drawing.arms.iter().filter(|other| other.structure == arm.structure).map(|other| other.arm).max().unwrap();
        if arm.arm != rank.min(last) {
            return false;
        }
        at = arm.within;
    }
    true
}

type Extent = (i64, i64, i64, i64);

fn overlap(a: Extent, b: Extent) -> bool {
    a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3
}

/// What is drawn over a square or its terminals, the arm `rank` of each structure in tabs shown: another square, a name, a
/// node, a wire that neither starts nor ends there. With how many squares there are.
fn clashes(drawing: &Drawing, rank: usize) -> (Vec<String>, usize) {
    let mut wrong = Vec::new();
    let ports = drawing.ports.iter().filter(|port| shown(drawing, port.within, rank));
    // Each with its terminals, which reach 5 past it at least.
    let mut squares: Vec<Extent> =
        ports.filter_map(|port| port.square).map(|(x, y, width, height)| (x - 500, y, x + width + 500, y + height)).collect();
    squares.sort_unstable();
    squares.dedup();
    for (index, &square) in squares.iter().enumerate() {
        for &other in squares.iter().skip(index + 1).filter(|&&other| overlap(square, other)) {
            wrong.push(format!("the squares {square:?} and {other:?}"));
        }
        for node in drawing.placed.iter().filter(|node| node.holds.is_empty()) {
            let group = drawing.groups.iter().find(|group| group.is_node() && group.placed.is_some_and(|at| std::ptr::eq(&drawing.placed[at], node)));
            let block = (node.x, node.y, node.x + node.width, node.y + node.height);
            if shown(drawing, group.and_then(|group| group.within), rank) && overlap(square, block) {
                wrong.push(format!("the square {square:?} and the node {}", node.name));
            }
        }
        for group in drawing.groups.iter().filter(|group| shown(drawing, group.within, rank)) {
            for shape in &group.shapes {
                match shape {
                    Shape::Text { detail: Detail::Name, runs, .. } if overlap(square, extent(shape)) => {
                        wrong.push(format!("the square {square:?} and the name {runs:?}"));
                    }
                    Shape::Wire { points, .. } => {
                        let inside = |&(x, y): &(i64, i64)| square.0 <= x && x <= square.2 && square.1 <= y && y <= square.3;
                        let ends = points.first().is_some_and(inside) || points.last().is_some_and(inside);
                        let over = points.windows(2).any(|pair| {
                            let line =
                                (pair[0].0.min(pair[1].0), pair[0].1.min(pair[1].1), pair[0].0.max(pair[1].0) + 1, pair[0].1.max(pair[1].1) + 1);
                            overlap(square, line)
                        });
                        if over && !ends {
                            let value = group.wire.as_ref().map_or("of a margin", |wire| &wire.value);
                            wrong.push(format!("the square {square:?} and the wire {value}: {points:?}"));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    (wrong, squares.len())
}

/// A program of nested structures, drawn from `seed`: values read from every frame around, so that many cross each edge.
struct Program {
    seed: u64,
    names: usize,
    text: String,
}

impl Program {
    /// The next number, under `below`.
    fn pick(&mut self, below: usize) -> usize {
        self.seed = self.seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.seed >> 33) as usize % below
    }

    fn name(&mut self) -> String {
        self.names += 1;
        format!("v{}", self.names)
    }

    fn one_of(&mut self, scope: &[String]) -> String {
        let at = self.pick(scope.len());
        scope[at].clone()
    }

    /// Some lines in a body `depth` deep that reads `scope`, which gets the values that they give.
    fn body(&mut self, depth: usize, scope: &mut Vec<String>) {
        let pad = "    ".repeat(depth);
        for _ in 0..1 + self.pick(3) {
            let name = self.name();
            let (a, b) = (self.one_of(scope), self.one_of(scope));
            match self.pick(if depth < 4 { 5 } else { 2 }) {
                0 | 1 => self.text += &format!("{pad}{name} = core.add({a}, {b})\n"),
                2 => {
                    let (carry, last, element) = (self.name(), self.name(), self.name());
                    self.text += &format!("{pad}{name}, {last} = for {element} in xs, carry {carry} = {a} {{\n");
                    let mut inside = scope.clone();
                    inside.extend([carry.clone(), element]);
                    self.body(depth + 1, &mut inside);
                    let (next, kept) = (self.one_of(&inside), self.one_of(&inside));
                    self.text += &format!("{pad}    next {carry} = {next}\n{pad}    last {kept}\n{pad}}}\n");
                    scope.push(last);
                }
                _ => {
                    let other = self.name();
                    self.text += &format!("{pad}{name}, {other} = match on {{\n");
                    for arm in ["true", "false"] {
                        self.text += &format!("{pad}    {arm} => {{\n");
                        let mut inside = scope.clone();
                        self.body(depth + 2, &mut inside);
                        let (first, second) = (self.one_of(&inside), self.one_of(&inside));
                        self.text += &format!("{pad}        yield ({first}, {second})\n{pad}    }}\n");
                    }
                    self.text += &format!("{pad}}}\n");
                    scope.push(other);
                }
            }
            scope.push(name);
        }
    }

    fn of(seed: u64) -> String {
        let mut program = Program { seed, names: 0, text: String::new() };
        let mut scope: Vec<String> = ["a", "b", "c"].map(str::to_owned).to_vec();
        program.body(1, &mut scope);
        let last = scope.last().unwrap();
        format!("labcraft 1\n\nuse core\n\nfn main(a: f64, b: f64, c: f64, xs: [f64], on: bool) -> (y: f64) {{\n{}    y = {last}\n}}\n", program.text)
    }
}

/// Notation 5: "nothing is drawn over a square", unfolded and in tabs, on a program with each kind of square and on 200 programs of
/// nested structures.
#[test]
fn nothing_is_drawn_over_a_square() {
    let mut squares = 0;
    let programs = std::iter::once(FAMILY.to_owned()).chain((1..=200).map(Program::of));
    for (number, text) in programs.enumerate() {
        for tabs in [false, true] {
            let drawing = drawing_seen(&[("main.lcf", &text)], &[], &ViewState { tabs, ..ViewState::default() });
            for rank in 0..if tabs { 2 } else { 1 } {
                let (wrong, count) = clashes(&drawing, rank);
                assert!(wrong.is_empty(), "program {number}, tabs: {tabs}, arm {rank}: {}\n{text}", wrong.join("\n"));
                squares += count;
            }
        }
    }
    assert!(squares > 2_000, "{squares}");
}

/// In tabs, the arms share the terminals inside of the squares of their structure (notation 5.2): the one that a wire of the arm
/// shown reaches is there, 16 across from the terminal outside.
#[test]
fn in_tabs_the_arms_share_the_terminals_inside_of_the_squares() {
    let drawing = drawing_seen(&[("main.lcf", FAMILY)], &[], &ViewState { tabs: true, ..ViewState::default() });
    let structure = drawing.placed.iter().position(|placed| placed.name == "m").unwrap();
    let of = |frame: bool, input: bool, caption: &str| -> Vec<(i64, i64)> {
        let ports = drawing.ports.iter().filter(|port| port.placed == Some(structure) && port.frame == frame && port.input == input);
        ports.filter(|port| port.caption == caption).map(|port| (port.x, port.y)).collect()
    };
    for value in ["s", "gain", "sum"] {
        let [(x, y)] = of(false, true, value)[..] else { panic!("one entry of {value}") };
        assert_eq!(of(true, false, value), [(x + 1600, y)], "{value}");
    }
    let [(x, y)] = of(false, false, "m")[..] else { panic!("one output") };
    assert_eq!(of(true, true, "m"), [(x - 1600, y); 2], "a `yield` of each arm");
}
