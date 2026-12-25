//! #885: a segment dragged on the wire from a node to the output of the function of the same name, `wire o -> o`, which
//! designates the output, the one that the value goes to (spec 11). What is expected is the rule of the drop, not a value
//! read from the drawing: the wire dropped goes where it was dragged (notation, "a drag on a segment").

use super::*;

/// `main` with `o` at (120, 88), an output of the function that `q` may read too, and `entries` in its `layout`.
fn main_with(line: &str, entries: &str) -> String {
    format!(
        "labcraft 1\n\nuse core\n\nfn main(a: f64) -> (o: f64, r: f64) {{\n    o = {line}\n    q = core.abs(o)\n    r = q\n}}\n\nlayout {{\n    frame size (480, 280)\n    \
         node o at (120, 88)\n    node q at (320, 200)\n{entries}}}\n"
    )
}

fn drawn(line: &str, place: &str, entries: &str) -> Arc<Drawing> {
    let g = format!("labcraft 1\n\nfn g(x: f64) -> (n: f64) {{\n    n = x\n}}\n\nterminals {{\n{place}}}\n");
    drawing_of(&[("main.lcf", &main_with(line, entries)), ("g.lcf", &g)], &ViewState::default())
}

/// The path of the reader that the entry `name` routes.
fn path_of(drawing: &Drawing, name: &str) -> (usize, Vec<(i64, i64)>) {
    let found = drawing.groups.iter().enumerate().find_map(|(group, found)| {
        let wire = found.wire.as_ref()?;
        let reader = wire.entries.iter().position(|entry| entry.as_deref() == Some(name))?;
        Some((group, wire.readers[reader].1.clone()))
    });
    found.unwrap_or_else(|| panic!("no wire {name}"))
}

/// The vertical at `x` of `o -> o`, routed through `via`, dragged to `to`: every wire that the drop routes is drawn, once
/// the drop is written, along the path that it was dragged to, its vertical at `to`.
fn drag_goes_where_it_is_dropped(line: &str, place: &str, (x, y): (i64, i64), to: i64) {
    let says = format!("{line}, {place:?}, from {x} to {to}");
    let drawing = drawn(line, place, &format!("    wire o -> o via ({x}, {y})\n"));
    let (group, path) = path_of(&drawing, "o -> o");
    let origin = drawing.bodies[0].origin;
    let vertical = path.windows(2).find(|pair| pair[0].0 == pair[1].0 && pair[0].0 == origin.0 + x * 100);
    let vertical = vertical.unwrap_or_else(|| panic!("{says}: no vertical in {path:?}"));
    let grab = wiring::unit((vertical[0].0, (vertical[0].1 + vertical[1].1) / 2));
    let mut moving = rerouting::Rerouting::grab(&drawing, group, grab, 1.0).unwrap();
    assert!(moving.vertical, "{says}");
    moving.by = (to - x) * 100;
    let routes = moving.routes(&drawing);
    assert!(routes.iter().any(|(name, ..)| name == "o -> o"), "{says}: {routes:?}");
    let entries: String = routes
        .iter()
        .map(|(name, _, via)| format!("    wire {name} via {}\n", via.iter().map(|at| format!("{at:?}")).collect::<Vec<_>>().join(" ")))
        .collect();
    let dropped = drawn(line, place, &entries);
    for (name, moved, _) in &routes {
        assert_eq!(&path_of(&dropped, name).1, moved, "{says}: {name}\n{entries}");
    }
    let (_, after) = path_of(&dropped, "o -> o");
    assert!(after.windows(2).any(|pair| pair[0].0 == pair[1].0 && pair[0].0 == origin.0 + to * 100), "{says}: {after:?}");
}

/// Its output on the right, the left, the top and the bottom edge of its block, dragged to the right, back to the left,
/// and over the block, to the left of the source. The waypoint is at the height of the output `o`, 56, as in the issue.
#[test]
fn a_segment_to_the_output_with_the_name_of_its_node_goes_where_it_is_dropped() {
    drag_goes_where_it_is_dropped("core.neg(a)", "", (240, 56), 280);
    drag_goes_where_it_is_dropped("core.neg(a)", "", (240, 56), 200);
    drag_goes_where_it_is_dropped("core.neg(a)", "", (240, 56), 80);
    for place in ["    left 1 n\n", "    top 3\n    top 2 n\n", "    bottom 3\n    bottom 2 n\n"] {
        drag_goes_where_it_is_dropped("g(a)", place, (240, 56), 280);
        drag_goes_where_it_is_dropped("g(a)", place, (240, 56), 200);
    }
}
