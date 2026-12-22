//! A wire turns while it is drawn, and once a segment of it is dragged, as the drawing turns it after the drop (#834):
//! from one bend to the next the drawing takes the corner across then down, or down then across when only that crosses
//! no node and no label of a node (notation 2.2, #685), and a click changes nothing of what shows (2.7). Worked out by
//! hand in the loop of #685, in units of its frame: the label `#wait:` of `wait`, placed at (112, 96), runs from 112 to
//! 148.12 across and from 80.36 to 92 down (`labcraft-diagram`, `a_free_segment_goes_round_the_label_of_a_node`), and the
//! output of `w`, placed at (88, 80), is at the height 88, 4 left of 108.

use super::*;

/// The loop of #685, its `time.wait` with a label, `w`, `wait` and `done` placed; `layout` left open for more entries.
const RISE_685: &str = "labcraft 1

use core
use time

fn main(a: f64, b: f64, err: error = none) -> (y: f64, z: f64, err: error) {
    x = core.abs(b)
    y, e = loop carry v = a, carry e = err {
        w = core.neg(v)
        done = core.gt(w, 0.0)
        #wait: next e = time.wait(1 ms, err: e)
        next v = w
        until done
    }
    z = core.neg(x)
    err = e
}

layout {
    node #wait at (112, 96)
    node done at (192, 80)
    node w at (88, 80)
";

/// The drawing of `RISE_685` with `entries` in its `layout`.
fn rise(entries: &str) -> Arc<Drawing> {
    drawing(&format!("{RISE_685}{entries}}}\n"), &ViewState::default())
}

/// The points of `path`, in hundredths, in units of the frame of the body `body`, from `at` on: the part that is the
/// same whether the wire starts at the centre of its terminal (a preview) or where the drawing starts it.
fn from_point(drawing: &Drawing, body: usize, path: &[(i64, i64)], at: (i64, i64)) -> Vec<(i64, i64)> {
    let origin = drawing.bodies[body].origin;
    let units: Vec<(i64, i64)> = path.iter().map(|&(x, y)| ((x - origin.0) / 100, (y - origin.1) / 100)).collect();
    let start = units.iter().position(|&point| point == at).unwrap_or_else(|| panic!("{at:?} not in {units:?}"));
    units[start..].to_vec()
}

/// The group that draws the open wire of `w`.
fn open_of_w(drawing: &Drawing) -> usize {
    (0..drawing.groups.len()).find(|&group| crate::open::of_group(drawing, group).is_some_and(|open| open.end.value == "w")).unwrap()
}

/// A wire by clicks from the output of `w`, a bend at (108, 88), the pointer at (130, -16) on the empty canvas: across
/// then down from the bend would run at 88 over the label, down then across crosses nothing, so the preview goes up at
/// 108 to -16, then across to the pointer, as the open wire that a double-click leaves there is drawn. On to the input of
/// `done` through bends at (130, -16) and (170, 88): from (130, -16) to (170, 88), across then down crosses nothing, and
/// the preview goes as the wire `w -> done via (108, 88) (130, -16) (170, 88)` is drawn.
#[test]
fn the_preview_of_a_wire_by_clicks_turns_as_the_drawing_turns_it() {
    let drawing = rise("");
    let from = drawing.ports.iter().position(|port| port.name == "w" && !port.input).unwrap();
    let body = drawing.ports[from].body;
    let origin = drawing.bodies[body].origin;
    let point = |(x, y): (i64, i64)| wiring::unit((origin.0 + x * 100, origin.1 + y * 100));
    let mut drawn = wiring::Wiring::new(&drawing, from, point((130, -16)), wiring::State::Clicks).unwrap();
    drawn.bend(&drawing, body, (108, 88));
    let preview = |drawn: &wiring::Wiring| -> Vec<(i64, i64)> { drawn.paths(&drawing)[0].iter().map(|&at| wiring::hundredths(at)).collect() };
    let shown = from_point(&drawing, body, &preview(&drawn), (108, 88));
    assert_eq!(shown, [(108, 88), (108, -16), (130, -16)]);
    let left = rise("    wire w -> ? via (108, 88) at (130, -16)\n");
    let open = open_of_w(&left);
    let line = left.groups[open].open_line();
    assert_eq!(from_point(&left, left.groups[open].wire.as_ref().unwrap().body, line, (108, 88)), shown);
    // Two more bends, then over the input of `done`.
    drawn.bend(&drawing, body, (130, -16));
    drawn.bend(&drawing, body, (170, 88));
    let done = drawing.ports.iter().position(|port| port.input && port.name.starts_with("done.")).unwrap();
    drawn.over = Some(done);
    let shown = from_point(&drawing, body, &preview(&drawn), (108, 88));
    let wired = rise("    wire w -> done via (108, 88) (130, -16) (170, 88)\n");
    let group = wired.groups.iter().find(|group| group.wire.as_ref().is_some_and(|wire| wire.value == "w")).unwrap();
    let wire = group.wire.as_ref().unwrap();
    let path = &wire.readers.iter().find(|(form, _)| form.as_deref().is_some_and(|form| form.starts_with("done"))).unwrap().1;
    // Up to the height of `done`: the preview ends at the centre of its terminal, the drawing where its wire reaches it.
    assert_eq!(from_point(&wired, wire.body, path, (108, 88))[..4], shown[..4]);
    assert_eq!(shown[..4], [(108, 88), (108, -16), (170, -16), (170, 88)], "{shown:?}");
}

/// The same wire drawn back from the input of `done`: bends clicked at (170, 88), (130, -16) and (108, 88), then the
/// pointer over the output of `w`. In the order of the wire, from `w`, the preview turns as above, as the drawing does.
#[test]
fn a_wire_drawn_back_from_an_input_turns_as_the_drawing_turns_it() {
    let drawing = rise("");
    let output = drawing.ports.iter().position(|port| port.name == "w" && !port.input).unwrap();
    let body = drawing.ports[output].body;
    let done = drawing.ports.iter().position(|port| port.input && port.name.starts_with("done.")).unwrap();
    let mut drawn = wiring::Wiring::new(&drawing, done, wiring::centre(&drawing.ports[done]), wiring::State::Clicks).unwrap();
    for bend in [(170, 88), (130, -16), (108, 88)] {
        drawn.bend(&drawing, body, bend);
    }
    drawn.over = Some(output);
    let preview: Vec<(i64, i64)> = drawn.paths(&drawing)[0].iter().map(|&at| wiring::hundredths(at)).collect();
    let shown = from_point(&drawing, body, &preview, (108, 88));
    assert_eq!(shown[..4], [(108, 88), (108, -16), (170, -16), (170, 88)], "{shown:?}");
}

/// A segment of an open wire dragged so that the corner of its path is not the one the drawing would take: the open wire
/// `w -> ? via (108, 88) (108, -16) (160, 40) (176, 94) at (184, 94)` goes across at -16 to 160, down to 40, across to
/// 176, down to 94 and across to its end at 184 (each corner across then down crosses nothing). Its vertical at 176
/// dragged 40 to the left, to 136: from (160, 40) to (136, 94), the path goes across to 136 then down through the label,
/// where the drawing would go down at 160 then across at 94, below the label and above the block of `wait`, which
/// starts at 96 (it does not come back up the way it came down to 40). So the drop writes the corner (136, 40) too, and
/// the open wire drawn after it goes where it was dragged.
#[test]
fn a_dragged_segment_turns_as_the_wire_drawn_after_the_drop() {
    let drawing = rise("    wire w -> ? via (108, 88) (108, -16) (160, 40) (176, 94) at (184, 94)\n");
    let group = open_of_w(&drawing);
    let body = drawing.groups[group].wire.as_ref().unwrap().body;
    let origin = drawing.bodies[body].origin;
    let line = drawing.groups[group].open_line();
    assert_eq!(from_point(&drawing, body, line, (108, -16)), [(108, -16), (160, -16), (160, 40), (176, 40), (176, 94), (184, 94)]);
    let grab = wiring::unit((origin.0 + 17_600, origin.1 + 6_000));
    let mut moving = rerouting::Rerouting::grab_open(&drawing, group, grab, 1.0).unwrap();
    moving.by = -4_000;
    let routes = moving.routes(&drawing);
    let [(name, moved, via)] = routes.as_slice() else { panic!("{routes:?}") };
    assert_eq!(name, "w -> ?");
    assert_eq!(via, &[(108, -16), (160, 40), (136, 40), (136, 94)]);
    let written: Vec<String> = via.iter().map(|(x, y)| format!("({x}, {y})")).collect();
    let dropped = rise(&format!("    wire w -> ? via {} at (184, 94)\n", written.join(" ")));
    let after = open_of_w(&dropped);
    let after_body = dropped.groups[after].wire.as_ref().unwrap().body;
    let shown = from_point(&drawing, body, moved, (108, -16));
    assert_eq!(from_point(&dropped, after_body, dropped.groups[after].open_line(), (108, -16)), shown);
    assert_eq!(shown, [(108, -16), (160, -16), (160, 40), (136, 40), (136, 94), (184, 94)]);
}
