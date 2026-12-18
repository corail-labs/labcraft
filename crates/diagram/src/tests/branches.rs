//! The branches of a wire (notation 2.6, "Remove this branch", #758): the readers whose branch runs along a point, and
//! each branch as `wire.disconnect` names it and the menu names its reader.

use super::drawing_of;
use crate::route::on_segment;
use crate::{BranchOf, Drawing, WireOf};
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
        wire.branches.iter().flatten().map(|BranchOf { wire, reader }| (wire.wire.clone(), reader.clone())).collect();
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
    let yielded = BranchOf { wire: WireName::in_arm("z -> w", "1"), reader: "w".to_owned() };
    let read = BranchOf { wire: WireName::new("z -> n.x"), reader: "n".to_owned() };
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
