//! The branches of a wire (notation 2.6, "Remove this branch", #758): the readers whose branch runs along a point, and
//! each branch as `wire.disconnect` names it and the menu names its reader.

use super::drawing_of;
use crate::route::on_segment;
use crate::{BranchOf, Drawing, Taken, WireOf};
use labcraft_types::WireName;

/// `raw` read by `a` and by `v`, the example of #758.
const TWO: &str = "labcraft 1

use core

fn main(raw: f64) -> (a: f64, v: f64[V]) {
    a = core.mul(raw, 2.0)
    v = core.with_unit(raw, [V])
}
";

/// `raw` read by three nodes, and twice by `m`.
const MANY: &str = "labcraft 1

use core

fn main(raw: f64) -> (a: f64, b: f64, c: f64, m: f64) {
    a = core.mul(raw, 2.0)
    b = core.add(raw, 1.0)
    c = core.sub(raw, 3.0)
    m = core.mul(raw, raw)
}
";

fn wire_of<'a>(drawing: &'a Drawing, value: &str) -> &'a WireOf {
    let wire = drawing.groups.iter().filter_map(|group| group.wire.as_ref()).find(|wire| wire.value == value && !wire.readers.is_empty());
    wire.unwrap_or_else(|| panic!("no wire of `{value}`"))
}

/// The reader whose terminal is `form` (`a.a`, `docs/cli.md`, 4.3).
fn reader(wire: &WireOf, form: &str) -> usize {
    let found = wire.readers.iter().position(|(to, _)| to.as_deref() == Some(form));
    found.unwrap_or_else(|| panic!("no reader {form} in {:?}", wire.readers))
}

/// The readers whose path has `at` on one of its segments, worked out point by point: the oracle of `readers_at`.
fn passing(wire: &WireOf, at: (i64, i64)) -> Vec<usize> {
    let on = |points: &[(i64, i64)]| {
        points.windows(2).any(|pair| match pair {
            [a, b] => on_segment(*a, *b, at),
            _ => false,
        })
    };
    wire.readers.iter().enumerate().filter(|(_, (_, points))| on(points)).map(|(index, _)| index).collect()
}

/// The middle of each segment of each path, a point of the wire.
fn middles(wire: &WireOf) -> Vec<(i64, i64)> {
    let mut found: Vec<(i64, i64)> = wire
        .readers
        .iter()
        .flat_map(|(_, points)| {
            points.windows(2).filter_map(|pair| Some(((pair.first()?.0 + pair.get(1)?.0) / 2, (pair.first()?.1 + pair.get(1)?.1) / 2)))
        })
        .collect();
    found.sort();
    found.dedup();
    found
}

/// The last segment of the branch to `v` is its own: `v` alone; the first segment, out of `raw`, is the trunk: both.
#[test]
fn a_point_of_a_branch_gives_its_reader_and_one_of_the_trunk_gives_both() {
    let drawing = drawing_of(TWO);
    let wire = wire_of(&drawing, "raw");
    assert_eq!(wire.readers.len(), 2);
    let v = reader(wire, "v.x");
    let path = &wire.readers[v].1;
    let (end, before) = (path[path.len() - 1], path[path.len() - 2]);
    let own = ((end.0 + before.0) / 2, (end.1 + before.1) / 2);
    assert_eq!(passing(wire, own), [v], "the last segment of `v` is its own");
    assert_eq!(wire.readers_at(own, 400), [v]);
    // A little off the segment, within reach, the same; out of reach, nothing.
    assert_eq!(wire.readers_at((own.0 + 150, own.1 + 150), 400), [v]);
    assert_eq!(wire.readers_at((own.0 + 5000, own.1 + 5000), 400), Vec::<usize>::new());
    let (start, next) = (path[0], path[1]);
    let trunk = ((start.0 + next.0) / 2, (start.1 + next.1) / 2);
    assert_eq!(passing(wire, trunk), [0, 1], "the first segment is the trunk");
    assert_eq!(wire.readers_at(trunk, 400), [0, 1]);
    // Off the trunk, across it, within reach: still the trunk.
    let across = if start.1 == next.1 { (trunk.0, trunk.1 + 100) } else { (trunk.0 + 100, trunk.1) };
    assert_eq!(wire.readers_at(across, 400), [0, 1]);
}

/// On the junction where a branch leaves the trunk, every reader that passes there.
#[test]
fn a_junction_gives_every_reader_that_passes_it() {
    let drawing = drawing_of(TWO);
    let wire = wire_of(&drawing, "raw");
    let paths: Vec<Vec<(i64, i64)>> = wire.readers.iter().map(|(_, points)| points.clone()).collect();
    let junctions = crate::route::junctions(&paths);
    assert!(!junctions.is_empty(), "{paths:?}");
    for at in junctions {
        assert_eq!(wire.readers_at(at, 400), passing(wire, at), "{at:?}");
        assert_eq!(wire.readers_at(at, 400), [0, 1], "{at:?}");
    }
}

/// Every point of a wire of four readers gives the readers that pass there, and one of them is a trunk that two
/// readers share and not the others.
#[test]
fn a_trunk_that_some_readers_share_gives_those_alone() {
    let drawing = drawing_of(MANY);
    let wire = wire_of(&drawing, "raw");
    assert_eq!(wire.readers.len(), 5);
    let mut counts = Vec::new();
    for at in middles(wire) {
        let expected = passing(wire, at);
        assert_eq!(wire.readers_at(at, 400), expected, "{at:?}");
        counts.push(expected.len());
    }
    assert!(counts.contains(&1), "{counts:?}");
    assert!(counts.iter().any(|&count| count > 1 && count < wire.readers.len()), "{counts:?}");
}

/// Each branch is named as `wire.disconnect` names it; its reader by the node alone when the node reads the value once,
/// by its input when it reads it twice (decision of the owner, 2026-12-18).
#[test]
fn a_branch_names_its_node_or_its_input_when_the_node_reads_the_value_twice() {
    let drawing = drawing_of(MANY);
    let wire = wire_of(&drawing, "raw");
    let mut branches: Vec<(String, String)> =
        wire.branches.iter().flatten().map(|BranchOf { wire, reader, .. }| (wire.wire.clone(), reader.clone())).collect();
    branches.sort();
    let expected = [("raw -> a.a", "a"), ("raw -> b.a", "b"), ("raw -> c.a", "c"), ("raw -> m.a", "m.a"), ("raw -> m.b", "m.b")];
    let expected: Vec<(String, String)> = expected.iter().map(|(wire, reader)| ((*wire).to_owned(), (*reader).to_owned())).collect();
    assert_eq!(branches, expected);
    assert_eq!(wire.branches.len(), wire.readers.len());
    assert!(wire.branches.iter().flatten().all(|branch| branch.wire.arm.is_none()));
    let named: Vec<&WireName> = wire.branches.iter().flatten().map(|branch| &branch.wire).collect();
    assert!(named.iter().all(|name| wire.named.contains(name)));
}

/// The `yield` of an arm, named with its arm when another arm yields the same value to the same output (commands.md
/// 9.2), by the output; an order (`after:`) by its node, and an error that the output reads by the output.
#[test]
fn a_yield_an_order_and_an_error_are_named_as_disconnect_takes_them() {
    let yields = "labcraft 1\n\nuse core\n\nfn main(x: i64, z: i64) -> (w: i64, q: i64) {\n    w, q = match x {\n        1 => {\n            n = core.neg(z)\n            yield (z, n)\n        }\n        _ => yield (z, 0)\n    }\n}\n";
    let drawing = drawing_of(yields);
    let mut branches: Vec<BranchOf> = drawing
        .groups
        .iter()
        .filter_map(|group| group.wire.as_ref())
        .filter(|wire| wire.value == "z" && wire.readers.len() == 2)
        .flat_map(|wire| wire.branches.iter().flatten().cloned())
        .collect();
    let node_of = |name: &str| drawing.placed.iter().find(|placed| placed.name == name).map(|placed| placed.key.clone());
    let yielded = BranchOf { wire: WireName::in_arm("z -> w", "1"), reader: "w".to_owned(), node: None, unread: None };
    let read = BranchOf { wire: WireName::new("z -> n.x"), reader: "n".to_owned(), node: node_of("n"), unread: None };
    branches.sort_by(|a, b| a.wire.cmp(&b.wire));
    assert_eq!(branches, [read, yielded]);
    let ordered =
        "labcraft 1\n\nuse core\n\nfn main(x: f64, e: error) -> (y: f64, err: error) {\n    y = core.add(x, 1.0, after: e)\n    err = e\n}\n";
    let drawing = drawing_of(ordered);
    let wire = wire_of(&drawing, "e");
    let branches: Vec<(&str, &str)> = wire.branches.iter().flatten().map(|branch| (branch.wire.wire.as_str(), branch.reader.as_str())).collect();
    assert_eq!(branches, [("e -> err", "err"), ("e -> y.after", "y")]);
}

/// The notifier of an arm, which `wire.disconnect` refuses (commands.md 9.2), has no branch to take away.
#[test]
fn the_notifier_of_an_arm_has_no_branch() {
    let drawing = drawing_of(super::EVENTS);
    let sources: Vec<&Option<BranchOf>> = drawing
        .groups
        .iter()
        .filter_map(|group| group.wire.as_ref())
        .flat_map(|wire| wire.readers.iter().zip(&wire.branches))
        .filter(|((form, _), _)| matches!(form.as_deref(), Some("y.a" | "y.b")))
        .map(|(_, branch)| branch)
        .collect();
    assert_eq!(sources, [&None, &None]);
}

/// What a right-click can take away: on the own segment of `v`, its branch alone; on the trunk, both; on a wire of one
/// reader, nothing, which Delete takes away (decision of the owner, 2026-12-18).
#[test]
fn the_branches_at_a_point_follow_its_readers_and_a_wire_of_one_reader_has_none() {
    let drawing = drawing_of(TWO);
    let wire = wire_of(&drawing, "raw");
    let v = reader(wire, "v.x");
    let path = &wire.readers[v].1;
    let (end, before) = (path[path.len() - 1], path[path.len() - 2]);
    let branches = wire.branches_at(((end.0 + before.0) / 2, (end.1 + before.1) / 2), 400);
    let readers: Vec<&str> = branches.iter().map(|branch| branch.reader.as_str()).collect();
    assert_eq!(readers, ["v"]);
    let branches = wire.branches_at(((path[0].0 + path[1].0) / 2, (path[0].1 + path[1].1) / 2), 400);
    let mut readers: Vec<&str> = branches.iter().map(|branch| branch.reader.as_str()).collect();
    readers.sort_unstable();
    assert_eq!(readers, ["a", "v"]);
    let one = "labcraft 1\n\nuse core\n\nfn main(raw: f64) -> (a: f64) {\n    a = core.mul(raw, 2.0)\n}\n";
    let drawing = drawing_of(one);
    let wire = wire_of(&drawing, "raw");
    let path = &wire.readers[0].1;
    let branches = wire.branches_at(((path[0].0 + path[1].0) / 2, (path[0].1 + path[1].1) / 2), 400);
    assert!(branches.is_empty());
}

/// What a selection takes of the wire of `raw` (notation 2.5): the readers of the branches it names, the whole value when
/// it names each of them, nothing when it names none.
#[test]
fn a_selection_takes_the_branches_it_names_and_the_whole_value_when_it_names_each() {
    let drawing = drawing_of(MANY);
    let wire = wire_of(&drawing, "raw");
    let taken = |names: &[&str]| wire.taken(|name| names.contains(&name.wire.as_str()));
    assert_eq!(taken(&["raw -> b.a"]), Taken::Branches([reader(wire, "b.a")].into()));
    assert_eq!(taken(&["raw -> b.a", "raw -> m.b"]), Taken::Branches([reader(wire, "b.a"), reader(wire, "m.b")].into()));
    assert_eq!(taken(&["raw -> a.a", "raw -> b.a", "raw -> c.a", "raw -> m.a", "raw -> m.b"]), Taken::Whole);
    assert_eq!(taken(&["other -> a.a"]), Taken::Nothing);
}

/// The two ends of a line of a halo.
type Line = ((i64, i64), (i64, i64));

/// The halo of one branch covers the points of its path that no other branch has, each once, and stops at the junction
/// (notation 2.5); that of the whole wire covers each point of each path once. The points are told by `passing`.
#[test]
fn the_halo_of_a_branch_stops_at_its_junction() {
    let drawing = drawing_of(MANY);
    let group =
        drawing.groups.iter().position(|group| group.wire.as_ref().is_some_and(|wire| wire.value == "raw" && wire.readers.len() == 5)).unwrap();
    let wire = wire_of(&drawing, "raw");
    let lines = |branches: Option<&std::collections::BTreeSet<usize>>| -> Vec<Line> {
        let halo = crate::selected_wire(&drawing, group, branches);
        let line = |shape: &crate::Shape| match shape {
            crate::Shape::Poly { points, .. } => (points[0], points[1]),
            _ => panic!("a line expected"),
        };
        halo.iter().map(line).collect()
    };
    let times = |lines: &[Line], at| lines.iter().filter(|(a, b)| on_segment(*a, *b, at)).count();
    // Points off the corners and the junctions, where two lines may touch.
    let inside: Vec<(i64, i64)> = middles(wire);
    let whole = lines(None);
    for only in 0..wire.readers.len() {
        let branch = lines(Some(&[only].into()));
        assert!(!branch.is_empty());
        let ends: std::collections::BTreeSet<(i64, i64)> = branch.iter().flat_map(|(a, b)| [*a, *b]).collect();
        for &at in inside.iter().filter(|at| !ends.contains(at)) {
            assert_eq!(times(&branch, at), usize::from(passing(wire, at) == [only]), "{at:?} of the branch {only}");
        }
        // It ends on the junction, the one point that it has with another branch.
        assert_eq!(ends.iter().filter(|&&at| passing(wire, at).len() > 1).count(), 1, "{ends:?}");
    }
    let ends: std::collections::BTreeSet<(i64, i64)> = whole.iter().flat_map(|(a, b)| [*a, *b]).collect();
    for &at in inside.iter().filter(|at| !ends.contains(at)) {
        assert_eq!(times(&whole, at), 1, "{at:?} of the whole wire");
    }
}

/// `x` read by two nodes and, through the edge of `y`, by an arm, which no command names (commands.md 9.2).
const ENTERING: &str = "labcraft 1

use core

fn main(x: f64, n: i64) -> (y: f64, z: f64, w: f64) {
    y = match n {
        0 => yield x
        _ => yield 0.0
    }
    w = core.neg(x)
    z = core.mul(x, 2.0)
}
";

/// A click takes a branch where it runs alone; the whole value along what another shares, one that no command names
/// included, and on such a one (notation 2.5). What runs along each point is told by `passing`.
#[test]
fn a_click_takes_a_branch_only_where_no_other_runs() {
    let mut beside_unnamed = false;
    let straight = ENTERING.replace("    w = core.neg(x)\n    z = core.mul(x, 2.0)\n", "    w = core.neg(x)\n    z = core.mul(w, x)\n");
    for text in [MANY, TWO, ENTERING, straight.as_str()] {
        let drawing = drawing_of(text);
        let wire = wire_of(&drawing, if text.contains("raw") { "raw" } else { "x" });
        for at in middles(wire) {
            let along = passing(wire, at);
            let named: Vec<Option<&WireName>> = along.iter().map(|&reader| wire.branches[reader].as_ref().map(|branch| &branch.wire)).collect();
            beside_unnamed |= named.contains(&None) && named.iter().any(Option::is_some) && named.iter().flatten().count() == 1;
            let alone = named.len() == 1 && named[0].is_some();
            assert_eq!(wire.branch_at(at, 0), alone.then(|| along.iter().copied().collect()), "{at:?} {named:?}");
        }
    }
    assert!(beside_unnamed, "no point that one named branch shares with one that no command names");
}

/// The paths of the wires of `x`, in units of the frame of the function: `x` at (120, 88), whose output is at the height 96, goes to a node
/// `q0`, `q1`… with its input at each of these heights, then to the output `o` at 56, each through its waypoints.
fn through_waypoints(nodes: &[(i64, &str)], output: Option<&str>) -> Vec<Vec<(i64, i64)>> {
    let each = |line: &dyn Fn(usize, i64, &str) -> String| -> String {
        nodes.iter().enumerate().map(|(at, &(height, via))| line(at, height, via)).collect()
    };
    let (o, given, routed) = match output {
        Some(via) => ("o: f64, ", "    o = x\n", format!("    output o at 56\n    wire x -> o via {via}\n")),
        None => ("", "", String::new()),
    };
    let outputs: Vec<String> = (0..nodes.len()).map(|at| format!("r{at}: f64")).collect();
    let text = format!(
        "labcraft 1\n\nuse core\n\nfn main(a: f64) -> ({o}{}) {{\n    x = core.neg(a)\n{}{given}{}}}\n\nlayout {{\n    frame size (640, 400)\n    \
         node x at (120, 88)\n{}{routed}{}}}\n",
        outputs.join(", "),
        each(&|at, _, _| format!("    q{at} = core.abs(x)\n")),
        each(&|at, _, _| format!("    r{at} = q{at}\n")),
        each(&|at, height, _| format!("    node q{at} at (320, {})\n", height - 8)),
        each(&|at, _, via| format!("    wire x -> q{at}.x via {via}\n")),
    );
    let drawing = drawing_of(&text);
    let origin = drawing.bodies[0].origin;
    let units = |&(x, y): &(i64, i64)| ((x - origin.0) / 100, (y - origin.1) / 100);
    let wire = wire_of(&drawing, "x");
    // In this order, whichever is drawn first.
    let forms = (0..nodes.len()).map(|at| format!("q{at}.x")).chain(output.map(|_| "fn.o".to_owned()));
    forms.map(|form| wire.readers[reader(wire, &form)].1.iter().map(units).collect()).collect()
}

/// #1199: a wire whose first waypoint lies on another of its value starts there also when that one comes after it in the function (notation
/// 2.2): on the wire of the output, on a branch of it, and on one of two wires that start on each other, the first of which runs from `x`.
#[test]
fn a_branch_starts_on_a_wire_that_comes_after_it() {
    let trunk = [(135, 96), (151, 96), (151, 72)];
    let path = |start: &[(i64, i64)], rest: &[(i64, i64)]| [start, rest].concat();
    let to_o = path(&trunk, &[(216, 72), (216, 56), (640, 56)]);
    let on_o = path(&trunk, &[(184, 72), (184, 136), (320, 136)]);
    let o = Some("(151, 72) (216, 56)");
    assert_eq!(through_waypoints(&[(136, "(184, 72) (184, 136)")], o), [on_o.clone(), to_o.clone()]);
    let on_the_branch = path(&trunk, &[(184, 72), (184, 200), (320, 200)]);
    assert_eq!(through_waypoints(&[(200, "(184, 104)"), (136, "(184, 72) (184, 136)")], o), [on_the_branch, on_o, to_o]);
    let circle = [(135, 96), (200, 96), (200, 40), (160, 40)];
    assert_eq!(
        through_waypoints(&[(136, "(160, 104)"), (240, "(200, 40) (160, 200)"), (304, "(160, 152) (200, 32)")], None),
        [
            path(&circle, &[(160, 136), (320, 136)]),
            path(&circle, &[(160, 240), (320, 240)]),
            path(&circle, &[(160, 152), (200, 152), (200, 32), (200, 304), (320, 304)]),
        ]
    );
}
