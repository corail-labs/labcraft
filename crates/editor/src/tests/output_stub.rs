//! #852: a segment dragged on a wire whose output is on the left or the top edge of its block (spec 11.2). The wire leaves
//! such an output round its block (out of its side, up to its lane over the block, across to its right edge), which the drawing does by itself: the drop writes no waypoint there. Worked by hand,
//! in units of the frame of `main`: `g` is placed at (40, 40) and `r` at (200, 80); `h` has one place on its left side
//! (`left 1`), so its input `x` is at (200, 88). The file routes `n -> r.x` through (160, 88): from the right edge of `g`,
//! along the lane of `n` to 160, down to 88 and across to `x`. Its vertical at 160 dragged 16 to the right, to 176,
//! or 96 to the left, to 64, over the block of `g` (40 to at least 56 across): the drop writes the end of that vertical
//! alone, (176, 88) or (64, 88), and the wire drawn after it goes where it was dragged. The open wire `n -> ? via (136,
//! 120) at (160, 120)` goes along the same lane to 136, then to 120 and across to its end: its vertical dragged 16 to the
//! right writes (152, 120) alone.

use super::*;

const MAIN: &str = "labcraft 1

fn main(a: f64) -> (b: f64) {
    n = g(a)
    r = h(n)
    b = r
}

layout {
    node n at (40, 40)
    node r at (200, 80)
";

const H: &str = "labcraft 1\n\nfn h(x: f64) -> (y: f64) {\n    y = x\n}\n\nterminals {\n    left 1\n}\n";

/// Where the `terminals` section of `g` puts its output `n`: the left and the top edge.
const PLACES: [&str; 2] = ["    left 1 n\n", "    top 3\n    top 2 n\n"];

/// `main` with `g`, whose output `n` its `terminals` section puts where `place` says, and `entries` in its `layout`.
fn with_g(place: &str, entries: &str) -> Arc<Drawing> {
    let g = format!("labcraft 1\n\nfn g(x: f64) -> (n: f64) {{\n    n = x\n}}\n\nterminals {{\n{place}}}\n");
    let main = format!("{MAIN}{entries}}}\n");
    drawing_of(&[("main.lcf", &main), ("g.lcf", &g), ("h.lcf", H)], &ViewState::default())
}

/// The vertical at 160 of `n -> r.x` dragged by `by` units to `to`: the drop writes (`to`, 88) alone, and the wire drawn
/// after it is the path dragged.
fn drag_writes_no_stub(place: &str, by: i64, to: i64) {
    let drawing = with_g(place, "    wire n -> r.x via (160, 88)\n");
    let group = drawing.groups.iter().position(|group| group.wire.as_ref().is_some_and(|wire| wire.value == "n")).unwrap();
    let wire = drawing.groups[group].wire.as_ref().unwrap();
    let origin = drawing.bodies[wire.body].origin;
    let grab = wiring::unit((origin.0 + 16_000, origin.1 + 7_200));
    let mut moving = rerouting::Rerouting::grab(&drawing, group, grab, 1.0).unwrap();
    assert!(moving.vertical, "{place}");
    moving.by = by * 100;
    let routes = moving.routes(&drawing);
    let [(name, moved, via)] = routes.as_slice() else { panic!("{routes:?}") };
    assert_eq!(name, "n -> r.x");
    assert_eq!(via, &[(to, 88)], "{place}");
    let dropped = with_g(place, &format!("    wire n -> r.x via ({to}, 88)\n"));
    let after = dropped.groups.iter().find_map(|group| group.wire.as_ref().filter(|wire| wire.value == "n")).unwrap();
    assert_eq!(&after.readers[0].1, moved, "{place}");
}

#[test]
fn a_dragged_segment_writes_no_stub_out_of_an_output_off_its_side() {
    for place in PLACES {
        drag_writes_no_stub(place, 16, 176);
    }
}

#[test]
fn a_segment_dragged_back_over_the_block_writes_no_stub() {
    for place in PLACES {
        drag_writes_no_stub(place, -96, 64);
    }
}

#[test]
fn a_dragged_segment_of_an_open_wire_writes_no_stub() {
    for place in PLACES {
        let drawing = with_g(place, "    wire n -> ? via (136, 120) at (160, 120)\n");
        let open = |drawing: &Drawing| {
            (0..drawing.groups.len()).find(|&group| crate::open::of_group(drawing, group).is_some_and(|open| open.end.value == "n")).unwrap()
        };
        let group = open(&drawing);
        let origin = drawing.bodies[drawing.groups[group].wire.as_ref().unwrap().body].origin;
        let grab = wiring::unit((origin.0 + 13_600, origin.1 + 10_400));
        let mut moving = rerouting::Rerouting::grab_open(&drawing, group, grab, 1.0).unwrap();
        moving.by = 1_600;
        let routes = moving.routes(&drawing);
        let [(name, moved, via)] = routes.as_slice() else { panic!("{routes:?}") };
        assert_eq!(name, "n -> ?");
        assert_eq!(via, &[(152, 120)], "{place}");
        let dropped = with_g(place, "    wire n -> ? via (152, 120) at (160, 120)\n");
        assert_eq!(dropped.groups[open(&dropped)].open_line(), moved.as_slice(), "{place}");
    }
}
