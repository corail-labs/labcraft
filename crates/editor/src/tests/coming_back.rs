//! #960: a segment dragged on a wire that comes back along the same line, from a `via` point (notation 2.2, #679). What the
//! wire has on that line moves together. What is expected is the rule of the drag, not a value read from the drawing: every
//! segment of the preview goes across or up and down, and the wire dropped goes where it was dragged (editing 2.4).

use super::*;

/// A path in hundredths, or the points of a route in units.
type Points = Vec<(i64, i64)>;

/// The issue: `x` at (120, 88), its output at the height 96 of the frame, and the output `o` at 56.
fn issue(via: &str) -> Arc<Drawing> {
    drawing(
        &format!(
            "labcraft 1\n\nuse core\n\nfn main(a: f64) -> (o: f64) {{\n    x = core.neg(a)\n    o = x\n}}\n\nlayout {{\n    \
             frame size (480, 280)\n    node x at (120, 88)\n    wire x -> o via {via}\n}}\n"
        ),
        &ViewState::default(),
    )
}

/// The issue with a second reader of `x`, the node `q` at (320, `at`), and `entries` in its `layout`.
fn two_readers(at: i64, entries: &str) -> Arc<Drawing> {
    drawing(
        &format!(
            "labcraft 1\n\nuse core\n\nfn main(a: f64) -> (o: f64, r: f64) {{\n    x = core.neg(a)\n    q = core.abs(x)\n    o = x\n    \
             r = q\n}}\n\nlayout {{\n    frame size (480, 280)\n    node x at (120, 88)\n    node q at (320, {at})\n    \
             output o at 56\n    output r at 160\n{entries}}}\n"
        ),
        &ViewState::default(),
    )
}

/// The wire of `x`: its group, and the path of each reader by the name of its entry.
fn wire_of(drawing: &Drawing) -> (usize, Vec<(String, Points)>) {
    let group = drawing.groups.iter().position(|group| group.wire.as_ref().is_some_and(|wire| wire.value == "x")).unwrap();
    let wire = drawing.groups[group].wire.as_ref().unwrap();
    (group, wire.entries.iter().zip(&wire.readers).map(|(name, (_, path))| (name.clone().unwrap(), path.clone())).collect())
}

/// `path` in units of the frame of the function, as `wire.route` writes them.
fn units(drawing: &Drawing, path: &[(i64, i64)]) -> Points {
    let origin = drawing.bodies[0].origin;
    path.iter().map(|&(x, y)| (rerouting::unit(x - origin.0), rerouting::unit(y - origin.1))).collect()
}

/// The routes that the drop writes, the segment `segment` of the reader `reader` of `x` dragged by `by`.
fn dragged(drawing: &Drawing, reader: usize, segment: usize, by: i64) -> Vec<(String, Points, Points)> {
    let (group, readers) = wire_of(drawing);
    let path = &readers[reader].1;
    let vertical = path[segment].0 == path[segment + 1].0;
    let from = wiring::unit(path[segment]);
    let moving = rerouting::Rerouting { group, reader, segment, vertical, from, by, state: rerouting::State::Dragging, asked_at: None, open: None };
    moving.routes(drawing)
}

/// What is wrong when that segment is dragged: no route, a slanted segment in a preview, or a wire that `dropped`, given
/// the entries written, draws elsewhere.
fn wrong(drawing: &Drawing, (reader, segment, by): (usize, usize, i64), dropped: impl Fn(&str) -> Arc<Drawing>) -> Option<String> {
    let routes = dragged(drawing, reader, segment, by);
    if routes.is_empty() {
        return Some("no route".into());
    }
    if let Some((name, path, _)) = routes.iter().find(|(_, path, _)| path.windows(2).any(|pair| pair[0].0 != pair[1].0 && pair[0].1 != pair[1].1)) {
        return Some(format!("{name}: slanted {path:?}"));
    }
    let entries: String = routes
        .iter()
        .map(|(name, _, via)| format!("    wire {name} via {}\n", via.iter().map(|at| format!("{at:?}")).collect::<Vec<_>>().join(" ")))
        .collect();
    let after = dropped(&entries);
    let drawn = wire_of(&after).1;
    routes.iter().find_map(|(name, path, _)| {
        let Some((_, found)) = drawn.iter().find(|(entry, _)| entry == name) else { return Some(format!("{name}: not drawn by\n{entries}")) };
        let (shown, found) = (units(drawing, path), units(&after, found));
        // A bend within 24 of the right edge grows the frame (editing 2.4), and the terminal at the end goes with the edge:
        // its height counts, not its place across.
        let (Some((end, bends)), Some((end_found, bends_found))) = (shown.split_last(), found.split_last()) else { return Some(name.clone()) };
        (bends != bends_found || end.1 != end_found.1).then(|| format!("{name}: shown {shown:?}, dropped {found:?} by\n{entries}"))
    })
}

/// The wire of the issue goes up at 240 to its waypoint at 24, then back down to 56: its vertical dragged by 40, by its
/// part that goes up or by the one that comes back, moves whole, and the drop writes the waypoint alone.
#[test]
fn a_vertical_that_the_wire_comes_back_along_moves_whole() {
    let drawing = issue("(240, 24)");
    for segment in [1, 2] {
        let routes = dragged(&drawing, 0, segment, 4_000);
        let [(name, path, via)] = routes.as_slice() else { panic!("{routes:?}") };
        assert_eq!(name, "x -> o");
        assert_eq!(units(&drawing, path)[1..], [(280, 96), (280, 24), (280, 56), (472, 56)], "segment {segment}");
        assert_eq!(via, &[(280, 24)], "segment {segment}");
    }
}

/// Each segment of a wire that comes back: along a vertical, up or down; along a horizontal, in the middle, from the source
/// (at the height 96) and to the reader (at 56).
#[test]
fn each_segment_of_a_wire_that_comes_back_goes_where_it_is_dragged() {
    let mut found = Vec::new();
    for via in ["(240, 24)", "(240, 200)", "(240, 24) (320, 24) (280, 24)", "(320, 96) (240, 96)", "(240, 56) (400, 56) (320, 56)"] {
        let drawing = issue(via);
        let path = wire_of(&drawing).1.remove(0).1;
        assert!(!labcraft_diagram::turns(&path).is_empty(), "{via}: {path:?}");
        for segment in 0..path.len() - 1 {
            for by in [-1_600, 1_600] {
                let dropped = |entries: &str| issue(entries.trim().strip_prefix("wire x -> o via ").unwrap());
                found.extend(wrong(&drawing, (0, segment, by), dropped).map(|what| format!("{via}, segment {segment} by {by}: {what}")));
            }
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// A second reader leaves the vertical at 240 where the wire of `o` passes once, at 80, or twice, at 40, by its junction
/// or after it came back too: whichever of the two is dragged there, the other follows.
#[test]
fn a_reader_that_leaves_a_line_that_moves_whole_follows_it() {
    let mut found = Vec::new();
    for (at, via) in [(72, "(240, 80)"), (32, "(240, 40)"), (32, "(240, 24)")] {
        let drawing = two_readers(at, &format!("    wire x -> o via (240, 24)\n    wire x -> q via {via}\n"));
        let line = drawing.bodies[0].origin.0 + 24_000;
        for (reader, (name, path)) in wire_of(&drawing).1.iter().enumerate() {
            let segments: Vec<usize> = (0..path.len() - 1).filter(|&at| path[at].0 == line && path[at + 1].0 == line).collect();
            assert!(!segments.is_empty(), "{name}: {path:?}");
            for segment in segments {
                let routes = dragged(&drawing, reader, segment, 1_600);
                assert_eq!(routes.len(), 2, "{name}, segment {segment}: {routes:?}");
                let what = wrong(&drawing, (reader, segment, 1_600), |entries| two_readers(at, entries));
                found.extend(what.map(|what| format!("{via}, {name}, segment {segment}: {what}")));
            }
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// A terminal on the top edge of a block, reached from the height that the drawing keeps: no part of the horizontal at that
/// height moves, one that goes past the terminal and comes back included, and the vertical before it keeps that bend.
#[test]
fn a_horizontal_that_comes_back_over_a_terminal_on_the_top_edge_stays() {
    let h = "labcraft 1\n\nfn h(x: f64) -> (y: f64) {\n    y = x\n}\n\nterminals {\n    top 3\n    top 2 x\n}\n";
    let drawn = |entry: &str| {
        let main = format!(
            "labcraft 1\n\nuse core\n\nfn main(a: f64) -> (b: f64) {{\n    x = core.neg(a)\n    r = h(x)\n    b = r\n}}\n\nlayout {{\n    \
             frame size (480, 280)\n    node x at (120, 88)\n    node r at (320, 200)\n{entry}}}\n"
        );
        drawing_of(&[("main.lcf", &main), ("h.lcf", h)], &ViewState::default())
    };
    let plain = drawn("");
    let path = units(&plain, &wire_of(&plain).1.remove(0).1);
    let height = path[path.len() - 2].1;
    let drawing = drawn(&format!("    wire x -> r.x via (240, {height}) (400, {height})\n"));
    let (group, readers) = wire_of(&drawing);
    let path = units(&drawing, &readers[0].1);
    let there = path.iter().position(|&point| point == (400, height)).unwrap_or_else(|| panic!("no bend in {path:?}"));
    assert_eq!((path[there - 1], path[there + 1].1, path.len()), ((240, height), height, there + 3), "{path:?}");
    let origin = drawing.bodies[0].origin;
    let on = wiring::unit((origin.0 + 26_000, origin.1 + height * 100));
    assert!(rerouting::Rerouting::grab(&drawing, group, on, 1.0).is_none());
    let what = wrong(&drawing, (0, there - 2, 1_600), drawn);
    assert!(what.is_none(), "{}", what.unwrap_or_default());
}

/// #1199: the horizontal that leaves `x` is shared by both wires, `q` first in the function. Dragged, it takes the first waypoint of `q` to the
/// wire of `o`, on which `q` then starts (notation 2.2), so that the drop draws what the preview showed.
#[test]
fn the_first_segment_that_two_wires_share_is_dropped_as_it_is_shown() {
    let drawn = |entries: &str| two_readers(128, entries);
    let drawing = drawn("    wire x -> o via (216, 56)\n    wire x -> q via (184, 136)\n");
    let found: Vec<String> = [(0, -2_400), (1, -2_400), (0, 1_600), (1, 1_600)]
        .into_iter()
        .filter_map(|(reader, by)| wrong(&drawing, (reader, 0, by), drawn).map(|what| format!("reader {reader} by {by}: {what}")))
        .collect();
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// #1078: the last vertical of a wire dragged among the pills before its reader, the conversion of `x` here, shows as it is drawn once it is
/// dropped, where the wire enters its pill from outside (notation 3.3).
#[test]
fn a_vertical_dragged_among_the_pills_shows_as_it_will_be_drawn() {
    let program = |entries: &str| {
        drawing(
            &format!(
                "labcraft 1\n\nuse core\n\nfn main(a: f32, b: f64) -> (o: f64) {{\n    x = core.neg(a)\n    q = core.add(b, x)\n    o = q\n}}\n\n\
                 layout {{\n    frame size (480, 280)\n    node x at (80, 160)\n    node q at (320, 80)\n{entries}}}\n"
            ),
            &ViewState::default(),
        )
    };
    let before = program("");
    let path = wire_of(&before).1[0].1.clone();
    let last = path.len() - 3;
    assert_eq!(path[last].0, path[last + 1].0, "{path:?}");
    let pills = labcraft_diagram::pills_before(&before, wire_of(&before).0, 0).expect("the conversion has a pill");
    let mut among = 0;
    for by in (1..=26).map(|steps| 800 * steps) {
        assert_eq!(wrong(&before, (0, last, by), program), None, "{by}");
        among += usize::from(path[last].0 + by > pills.starts);
    }
    assert!(among > 0, "{pills:?} {path:?}");
}
