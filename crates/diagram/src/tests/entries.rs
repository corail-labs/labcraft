//! The entries of outer values on the left edge of a `match`, a `handle` or an `events` in tabs: never in front of a value
//! that an arm binds (notation 5, #830). Each expected height is worked out by hand from that rule, in places
//! (`place.slot`, 24) from the heights the drawing gives the notches and the bound values, which the rule does not move.

use super::{checked, index_of};
use crate::style::{frame_pad, slot};
use crate::{DiagramLimits, Drawing, Drawn, Shape, ViewState, draw};

/// The `events` of the essay: `setpoint`, which only `voltage` reads, entered right in front of `x2` in the tab of `quit`.
const EVENTS: &str = "labcraft 1

use notifier

fn main(setpoint: notifier<f64>, quit: notifier<f64>, e: error) -> (err: error, y: f64) {
    err, y = events {
        voltage(x) => {
            err2 = notifier.send(setpoint, x, e)
            yield (err2, 0.0)
        }
        quit(x2) => yield (e, x2)
    }
}

panel {
    control voltage: numeric(default: 0.0)
}
";

/// One arm binds three values; the other reads three outer values and binds none: each notch is at the height of a value
/// of the first arm.
const MATCH: &str = "labcraft 1

use core

fn main(p: Pair, k: f64, m: f64, n: f64) -> (y: f64) {
    y = match p {
        Pair.Three(a, b, c) => {
            s = core.add(a, b)
            t = core.add(s, c)
            yield t
        }
        Pair.Empty => {
            s = core.add(k, m)
            t = core.add(s, n)
            yield t
        }
    }
}
";

const PAIR: &str = "labcraft 1\n\ntype Pair = enum { Three(f64, f64, f64), Empty }\n";

/// One arm binds `a`; the other reads `k` and `m`, whose notches are at the height of `a` and a place below.
const ORDER: &str = "labcraft 1

use core

fn main(p: One, k: f64, m: f64) -> (y: f64) {
    y = match p {
        One.Value(a) => {
            s = core.neg(a)
            yield s
        }
        One.Empty => {
            s = core.sub(k, m)
            yield s
        }
    }
}
";

/// [`ORDER`], with `m` read before `k`: `m` comes first among the inputs, though its notch is below that of `k`.
const REVERSED: &str = "labcraft 1

use core

fn main(p: One, k: f64, m: f64) -> (y: f64) {
    y = match p {
        One.Value(a) => {
            s = core.neg(a)
            yield s
        }
        One.Empty => {
            s = core.sub(m, k)
            yield s
        }
    }
}
";

/// A `handle` in a loop, each arm of which yields an outer value: `with_unit`, a node above, and `prev`, which enters the
/// loop by its notch below; their notches in the arms are at one height (the case of the essay). `READ` gives the order
/// in which the text reads them.
const HANDLE: &str = "labcraft 1

use core
use time

fn main(x: f64, prev: f64[V], e: error) -> (y: f64[V]) {
    y = loop {
        e2 = time.wait(1 ms, err: e)
        with_unit = core.with_unit(x, [V])
        v = handle e2 {
            ok => yield FIRST
            _ => yield SECOND
        }
        last v
        until true
    }
}
";

const ONE: &str = "labcraft 1\n\ntype One = enum { Value(f64), Empty }\n";

/// The structure of `main.lcf`, drawn unfolded or in tabs.
struct Frame {
    drawing: Drawing,
    structure: usize,
}

/// The height of the name of a terminal in its arm: in tabs, a notch is at the entry of its value, and its name where the arm
/// reads it, from which its wire starts.
fn height_inside(drawing: &Drawing, port: &crate::Port) -> i64 {
    let wire = port.leads.and_then(|group| drawing.groups[group].wire.as_ref());
    wire.map_or(port.y, |wire| wire.readers[0].1[0].1)
}

impl Frame {
    fn of(text: &str, tabs: bool) -> Self {
        let (checked, names) = checked(&[("main.lcf", text), ("Pair.lct", PAIR), ("One.lct", ONE)]);
        assert!(checked.report.diagnostics().is_empty(), "{:?}", checked.report.diagnostics());
        let view = ViewState { tabs, ..ViewState::default() };
        let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, &view, &DiagramLimits::default()) else {
            panic!("not drawn")
        };
        let structure = drawing.placed.iter().position(|placed| !placed.holds.is_empty()).unwrap();
        Frame { drawing, structure }
    }

    /// The height of the entry of `value` on the left edge of the frame.
    fn entry(&self, value: &str) -> i64 {
        let of = |port: &&crate::Port| port.placed == Some(self.structure) && port.input && !port.frame && port.caption == value;
        self.drawing.ports.iter().find(of).unwrap_or_else(|| panic!("no entry {value}")).y
    }

    /// The height of the notch of `value` in its arm (`notch`), or of the value that an arm binds.
    fn inside(&self, value: &str, notch: bool) -> i64 {
        let of = |port: &&crate::Port| port.frame && !port.input && port.notch == notch && port.caption == value;
        height_inside(&self.drawing, self.drawing.ports.iter().find(of).unwrap_or_else(|| panic!("no {value} inside")))
    }

    /// The height of the input `value` of the function.
    fn input(&self, value: &str) -> i64 {
        let of = |port: &&crate::Port| port.placed.is_none() && port.frame && !port.input && port.caption == value;
        self.drawing.ports.iter().find(of).unwrap_or_else(|| panic!("no input {value}")).y
    }

    /// Asserts that no two wires of the margins of `arm` run along one another; how many wires those margins hold.
    fn wires_apart(&self, arm: &str) -> usize {
        // Each straight stretch, with its wire: whether it is level, the line it is on, where it starts and ends.
        let mut stretches = Vec::new();
        let mut wires = 0;
        let groups = self.drawing.groups.iter().filter(|group| group.arm.as_deref() == Some(arm));
        for shape in groups.flat_map(|group| &group.shapes) {
            let Shape::Wire { points, .. } = shape else { continue };
            wires += 1;
            for pair in points.windows(2) {
                let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
                let (level, line, from, to) = if y0 == y1 { (true, y0, x0, x1) } else { (false, x0, y0, y1) };
                stretches.push((wires, level, line, from.min(to), from.max(to)));
            }
        }
        for (index, &(wire, level, line, from, to)) in stretches.iter().enumerate() {
            for &(other, other_level, other_line, other_from, other_to) in &stretches[index + 1..] {
                let shared = to.min(other_to) - from.max(other_from);
                assert!(wire == other || level != other_level || line != other_line || shared <= 0, "{arm}: {stretches:?}");
            }
        }
        wires
    }

    fn bottom(&self) -> i64 {
        let frame = &self.drawing.placed[self.structure];
        frame.y + frame.height
    }
}

/// In the tab of `quit`, `setpoint` no longer enters in front of `x2`. One place below its notch is the error on the axis,
/// which stays the lowest; one above is `x`, which `voltage` binds; two above is free. Unfolded, it enters at its notch.
#[test]
fn in_tabs_an_outer_value_does_not_enter_in_front_of_a_value_another_arm_binds() {
    let unfolded = Frame::of(EVENTS, false);
    assert_eq!(unfolded.entry("setpoint"), unfolded.inside("setpoint", true));
    let tabs = Frame::of(EVENTS, true);
    let notch = tabs.inside("setpoint", true);
    assert_eq!(tabs.inside("x2", false), notch, "the case of the essay");
    assert_eq!(tabs.inside("x", false), notch - slot());
    assert_eq!(tabs.entry("e"), notch + slot(), "the error on the axis");
    assert_eq!(tabs.entry("e"), tabs.inside("e", true), "the error stays on the axis");
    // Two places above its notch: where the arms start or below, and a place from `quit` on the header, which stays.
    let top = tabs.drawing.placed[tabs.structure].y + crate::place::body_top(crate::graph::StructureKind::Events, true);
    assert!(notch - 2 * slot() >= top, "{} above where the arms start, {top}", notch - 2 * slot());
    assert_eq!(tabs.entry("quit"), unfolded.entry("quit"), "the header stays");
    assert!(notch - 2 * slot() >= tabs.entry("quit") + slot(), "clear of the terminal of `quit` on the header");
    assert_eq!(tabs.entry("setpoint"), notch - 2 * slot());
}

/// Three outer values whose notches are at the heights of three bound values, with no error axis: each goes down to the
/// next height a place from those values and from the entries placed before it, and the frame grows to hold the lowest.
#[test]
fn in_tabs_outer_values_go_down_past_the_values_the_arms_bind() {
    let unfolded = Frame::of(MATCH, false);
    for value in ["k", "m", "n"] {
        assert_eq!(unfolded.entry(value), unfolded.inside(value, true), "{value}");
    }
    let tabs = Frame::of(MATCH, true);
    let a = tabs.inside("a", false);
    assert_eq!([tabs.inside("b", false), tabs.inside("c", false)], [a + slot(), a + 2 * slot()]);
    assert_eq!(["k", "m", "n"].map(|value| tabs.inside(value, true)), [a, a + slot(), a + 2 * slot()], "the notches at a, b and c");
    assert_eq!(["k", "m", "n"].map(|value| tabs.entry(value)), [a + 3 * slot(), a + 4 * slot(), a + 5 * slot()]);
    assert!(tabs.bottom() >= tabs.entry("n") + frame_pad(), "{} holds {}", tabs.bottom(), tabs.entry("n"));
}

/// The arms bind `a`, `b` and `c` and carry `e` on the axis; the second reads `k` and `m`, whose notches are a little below
/// `a` and `b`.
const FULL: &str = "labcraft 1

use core

fn main(p: Pair, k: f64, m: f64, e: error) -> (y: f64, err: error) {
    y, err = match p {
        Pair.Three(a, b, c) => {
            s = core.add(a, b)
            t = core.add(s, c)
            yield (t, e)
        }
        Pair.Empty => {
            s = core.add(k, m)
            yield (s, e)
        }
    }
}
";

/// Above the error on the axis, every height is taken but one, where the arms start: `k` goes up to it, since below it
/// `b` and `c` are less than a place away down to a place above the axis, and one place above it `a` is. Nothing is left
/// for `m`, between `c` and where the arms start: as a last resort it goes under the axis, to the first height a whole
/// number of places from its notch that is a place from the error, and the frame grows to hold it.
#[test]
fn in_tabs_an_outer_value_goes_up_then_under_the_axis() {
    let tabs = Frame::of(FULL, true);
    let (a, b, c) = (tabs.inside("a", false), tabs.inside("b", false), tabs.inside("c", false));
    let (k, m, axis) = (tabs.inside("k", true), tabs.inside("m", true), tabs.entry("e"));
    assert_eq!([b - a, c - b, axis - c], [slot(); 3]);
    assert_eq!([k - a, m - b], [slot() / 3; 2], "each notch a third of a place below a bound value");
    let top = tabs.drawing.placed[tabs.structure].y + crate::place::body_top(crate::graph::StructureKind::Match, true);
    assert_eq!(k - 2 * slot(), top);
    assert_eq!(tabs.entry("k"), top);
    assert_eq!(tabs.entry("m"), m + 3 * slot());
    assert_eq!(tabs.entry("e"), tabs.inside("e", true), "the error stays on the axis");
    assert!(tabs.bottom() >= tabs.entry("m") + frame_pad());
}

/// The entries keep their order: `k`, in front of `a`, goes a place down, and `m`, which it would pass, a place below it,
/// so that their wires cross neither outside the frame nor in its margin.
#[test]
fn in_tabs_the_entries_keep_their_order() {
    let unfolded = Frame::of(ORDER, false);
    for value in ["k", "m"] {
        assert_eq!(unfolded.entry(value), unfolded.inside(value, true), "{value}");
    }
    let tabs = Frame::of(ORDER, true);
    let a = tabs.inside("a", false);
    assert_eq!([tabs.inside("k", true), tabs.inside("m", true)], [a, a + slot()], "the notches at a and a place below");
    assert_eq!([tabs.entry("k"), tabs.entry("m")], [a + slot(), a + 2 * slot()]);
    assert!(tabs.input("k") < tabs.input("m"), "the inputs of the function in the order of the entries");
}

/// When `m` comes before `k` among the inputs, `k`, gone down to the height of the notch of `m`, still runs to its own
/// vertical before that of `m` starts: no two wires of the margin share a horizontal stretch (notation 2.2).
#[test]
fn in_tabs_an_entry_at_the_notch_of_another_value_does_not_run_along_its_wire() {
    let tabs = Frame::of(REVERSED, true);
    let a = tabs.inside("a", false);
    let k = tabs.inside("k", true);
    assert_eq!([k - a, tabs.inside("m", true) - k], [slot() / 3, slot()], "the notch of `k` a third of a place below `a`");
    // `k` a place down, at the notch of `m`, which is free of what stays; `m` a place below it.
    assert_eq!([tabs.entry("k"), tabs.entry("m")], [k + slot(), k + 2 * slot()]);
    assert!(tabs.wires_apart("One.Empty") >= 2);
}

/// The entries of `with_unit` and `prev`, read by the two arms of a `handle` at one height, one under the other in the
/// order of what feeds them, whichever the text reads first; unfolded, each at its notch.
#[test]
fn in_tabs_two_entries_of_different_arms_do_not_share_a_height() {
    for (first, second) in [("with_unit", "prev"), ("prev", "with_unit")] {
        let text = HANDLE.replace("FIRST", first).replace("SECOND", second);
        for tabs in [false, true] {
            let frame = Frame::of(&text, tabs);
            let handle = frame.drawing.placed.iter().position(|placed| placed.name == "v").unwrap();
            let entry = |value: &str| {
                let of = |port: &&crate::Port| port.placed == Some(handle) && port.input && !port.frame && port.caption == value;
                frame.drawing.ports.iter().find(of).unwrap().y
            };
            // The notches in the arms of the `handle`, not in the loop.
            let notch = |value: &str| {
                let left = frame.drawing.placed[handle].x;
                let of = |port: &&crate::Port| port.frame && port.notch && port.x > left && port.caption == value;
                height_inside(&frame.drawing, frame.drawing.ports.iter().find(of).unwrap())
            };
            if !tabs {
                assert_eq!([entry("with_unit"), entry("prev")], [notch("with_unit"), notch("prev")], "{first} first");
                continue;
            }
            let at = notch("with_unit");
            assert_eq!(notch("prev"), at, "{first} first: the notches at one height");
            // What feeds them, followed out to the outermost frame (notation 5): the node `with_unit`, above both the notch of
            // `prev` on the loop and the input `prev` of the function.
            let node = frame.drawing.placed.iter().position(|placed| placed.name == "with_unit").unwrap();
            let output = frame.drawing.ports.iter().find(|port| port.placed == Some(node) && !port.input).unwrap().y;
            let on_loop = |port: &&crate::Port| port.frame && port.notch && port.x < frame.drawing.placed[handle].x && port.caption == "prev";
            let of_function = |port: &&crate::Port| port.placed.is_none() && port.frame && !port.input && port.caption == "prev";
            let feeders = [frame.drawing.ports.iter().find(on_loop).unwrap().y, frame.drawing.ports.iter().find(of_function).unwrap().y];
            for feeds_prev in feeders {
                assert!(output < feeds_prev, "{first} first: {output} above {feeds_prev}");
            }
            // Nothing else on the left edge of the `handle` but its selector, on its header: both heights are free.
            let inputs: Vec<&str> = frame
                .drawing
                .ports
                .iter()
                .filter(|port| port.placed == Some(handle) && port.input && !port.frame)
                .map(|port| port.caption.as_str())
                .collect();
            assert_eq!(inputs.len(), 3, "{first} first: {inputs:?}");
            assert!(entry("e2") < at - slot(), "{first} first: the selector on the header");
            assert_eq!([entry("with_unit"), entry("prev")], [at, at + slot()], "{first} first");
        }
    }
}

/// The first arm reads `k` and `m`, the second `n`, and both carry `e` on the axis; none binds a value. The notches of `k`
/// and `n` are at one height, that of `m` a place below.
const ROOM: &str = "labcraft 1

use core

fn main(p: bool, k: f64, n: f64, m: f64, e: error) -> (y: f64, err: error) {
    y, err = match p {
        true => {
            s = core.add(k, m)
            t = core.add(s, 1.0)
            yield (t, e)
        }
        false => {
            s = core.add(n, 1.0)
            t = core.add(s, 1.0)
            yield (t, e)
        }
    }
}
";

/// The entries go up when those after them would have no height left: `m` keeps its notch, the last height a place above
/// the error, `n` stands a place above it, and `k` a place above `n`, though it was free at its notch. None goes under the
/// axis, where its wire would cross the error, while there is room above it.
#[test]
fn in_tabs_the_entries_go_up_to_leave_room_above_the_axis() {
    let tabs = Frame::of(ROOM, true);
    let (notch, low, axis) = (tabs.inside("k", true), tabs.inside("m", true), tabs.entry("e"));
    assert_eq!([tabs.inside("n", true), low], [notch, notch + slot()], "two notches at one height, one a place below");
    assert!(low <= axis - slot() && low + slot() > axis - slot(), "{low} is the last place above {axis}");
    let top = tabs.drawing.placed[tabs.structure].y + crate::place::body_top(crate::graph::StructureKind::Match, true);
    assert!(low - 2 * slot() >= top, "the three hold between where the arms start, {top}, and the axis");
    assert_eq!(["k", "n", "m"].map(|value| tabs.entry(value)), [low - 2 * slot(), low - slot(), low]);
    assert_eq!(tabs.entry("e"), tabs.inside("e", true), "the error stays on the axis");
}

/// Four notches a place apart, the first two above where the arms start (`top`), as in an arm that grows upward, the last a
/// place above the lowest height: each entry can stay at its notch, so the four hold, and each can go a place down. By
/// hand: counted from `top`, only three would.
#[test]
fn an_entry_above_the_arms_takes_no_room_from_those_below() {
    let top = 10 * slot();
    let notches = [-2, -1, 0, 1].map(|places| (0, top + places * slot()));
    let lowest = crate::place::lowest_heights(&[0, 1, 2, 3], &notches, top + 2 * slot(), top, |_| true);
    assert_eq!(lowest, [-1, 0, 1, 2].map(|places| top + places * slot()));
}

/// [`ROOM`], whose first arm reads `k` and `n` and the second `n` and `m`. In the first, the wire of `k`, whose entry went
/// up, comes to its notch at the height of the entry of `n`, whose own wire goes a place down: it comes there after that
/// wire has left, so that the two do not read as one.
#[test]
fn in_tabs_the_wire_of_an_entry_gone_up_does_not_run_along_the_next() {
    let text = ROOM.replace("core.add(n, 1.0)", "core.add(n, m)").replace("core.add(k, m)", "core.add(k, n)");
    let tabs = Frame::of(&text, true);
    let notch = tabs.inside("k", true);
    assert_eq!(["k", "n", "m"].map(|value| tabs.entry(value)), [notch - slot(), notch, notch + slot()], "`n` enters at the notch of `k`");
    assert_eq!(["true", "false"].map(|arm| tabs.wires_apart(arm)), [5, 5], "two values and the error, then the two outputs");
}

/// The frame is drawn down to the bottom of its box, which holds an entry gone under the axis (#854): its edge was drawn
/// under its arms, above that entry. [`FULL`], whose second arm reads one more value: two entries go under the axis.
#[test]
fn in_tabs_the_frame_is_drawn_around_its_lowest_entry() {
    let more = FULL.replace("m: f64, e", "m: f64, n: f64, e").replace("yield (s, e)", "t = core.add(s, n)\n            yield (t, e)");
    let tabs = Frame::of(&more, true);
    let frame = &tabs.drawing.placed[tabs.structure];
    assert!(tabs.entry("m") > tabs.entry("e") && tabs.entry("n") >= tabs.entry("m") + slot(), "two entries under the axis");
    let box_of = (frame.x, frame.y, frame.width, frame.height);
    let edges = tabs
        .drawing
        .groups
        .iter()
        .flat_map(|group| &group.shapes)
        .filter(|shape| matches!(shape, Shape::Rect { x, y, width, height, .. } if (*x, *y, *width, *height) == box_of));
    assert_eq!(edges.count(), 2, "its fill and its edge");
    assert!(tabs.bottom() >= tabs.entry("n") + frame_pad());
}
