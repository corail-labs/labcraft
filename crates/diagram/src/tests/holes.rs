//! A hole on a line of its own (`b = ?`) as the end of a wire, and the left edge of a structure for a wire drawn back from inside. Each verdict is
//! worked out by hand from commands.md 6.7 (`wire.connect`, `wire.enter`) and the rules of the spec that each test names.

use super::drawing_seen;
use crate::holes::is_hole;
use crate::{Drawing, Refusal, Verdict, ViewState, field_wiring, filled_as, inlets, wiring};

const SIGNAL: &str = "labcraft 1\n\ntype Signal = struct { volts: f64, name: string }\n";

/// The drawing of `program`, whose holes and inputs not wired are its only errors.
fn seen(program: &str) -> Drawing {
    drawing_seen(&[("main.lcf", program), ("Signal.lct", SIGNAL)], &["LC2101"], &ViewState { tabs: true, fields: true, ..ViewState::default() })
}

/// The value `name` of the body of the function.
fn output(drawing: &Drawing, name: &str) -> usize {
    drawing
        .ports
        .iter()
        .position(|port| !port.input && !port.notch && port.body == 0 && port.name == name)
        .unwrap_or_else(|| panic!("no output `{name}`"))
}

fn input(drawing: &Drawing, name: &str) -> usize {
    drawing.ports.iter().position(|port| port.input && port.name == name).unwrap_or_else(|| panic!("no input `{name}`"))
}

/// What the hole `to` does with a wire from `from`: nothing to say, or the code of its refusal, and whether it is for the type alone.
fn verdict(drawing: &Drawing, from: &str, to: &str) -> Result<(), (&'static str, bool)> {
    match &wiring(drawing, output(drawing, from))[output(drawing, to)] {
        Some(Verdict::Takes { replaces: false, .. }) => Ok(()),
        Some(Verdict::Refused { refusal, wrong_type }) => Err((refusal.code, *wrong_type)),
        other => panic!("{from} -> {to}: {other:?}"),
    }
}

const PROGRAM: &str = "labcraft 1

use core

fn main(xs: [f64], x: f64, t: string, on: bool, s: Signal) -> (all: [f64], y: f64, z: f64, same: f64) {
    alone = ?
    b = ?
    c = ?
    d = ?
    all = for v in xs {
        w = core.mul(v, b)
        collect w
    }
    made = core.abs(b)
    second = c
    y = core.abs(second)
    z = match on {
        true => {
            x = core.abs(1.0)
            sum = core.add(x, d)
            yield sum
        }
        false => yield 1.0
    }
    same = c
}
";

#[test]
fn a_hole_takes_what_its_readers_take() {
    let drawing = seen(PROGRAM);
    assert!(is_hole(&drawing.ports[output(&drawing, "b")]) && !is_hole(&drawing.ports[output(&drawing, "made")]));
    assert_eq!(verdict(&drawing, "x", "b"), Ok(()));
    assert_eq!(verdict(&drawing, "t", "b"), Err(("wire.type_mismatch", true)), "a string to a loop and to `core.abs`");
    // Through a second name, and to an output of the function.
    assert_eq!(verdict(&drawing, "x", "c"), Ok(()));
    assert_eq!(verdict(&drawing, "t", "c"), Err(("wire.type_mismatch", true)));
    assert_eq!(verdict(&drawing, "x", "alone"), Err(("params.invalid", false)), "nothing reads it");
}

#[test]
fn a_hole_refuses_a_cycle_and_a_hidden_name() {
    let drawing = seen(PROGRAM);
    // `made` reads `b` (5.2).
    assert_eq!(verdict(&drawing, "made", "b"), Err(("wire.cycle", false)));
    assert_eq!(verdict(&drawing, "made", "c"), Ok(()));
    // The arm that reads `d` has its own `x` (R-3).
    assert_eq!(verdict(&drawing, "x", "d"), Err(("wire.out_of_scope", false)));
    assert_eq!(verdict(&drawing, "made", "d"), Ok(()));
}

/// An `after:` reads the hole as an input does (R-15): the arm that waits for it has its own `x`, which hides the one of the function (R-3).
#[test]
fn an_after_reads_a_hole_too() {
    let program = "labcraft 1

use core

fn main(x: f64, z: f64, on: bool) -> (y: f64) {
    b = ?
    y = match on {
        true => {
            x = core.neg(1.0)
            w = core.abs(x, after: b)
            yield w
        }
        false => yield x
    }
}
";
    let drawing = seen(program);
    assert_eq!(verdict(&drawing, "x", "b"), Err(("wire.out_of_scope", false)));
    assert_eq!(verdict(&drawing, "z", "b"), Ok(()));
    assert_eq!(verdict(&drawing, "on", "b"), Ok(()), "a value of any type is waited for");
}

/// The line of a second name reads the value where it stands: the arm that reads `k` has its own `x`, which hides nothing from that line (R-3).
/// An entry brings the hole into `each`, where nothing reads it: no value of that loop goes there (spec 6.2), nor a field (commands.md 9.11).
#[test]
fn a_second_name_and_a_notch_that_nothing_reads_are_judged_where_they_are() {
    let program = "labcraft 1

use core

fn main(xs: [f64], x: f64, on: bool, s: Signal) -> (y: f64, z: f64) {
    b = ?
    c = ?
    each = for v in xs {
        last v
    }
    k = b
    y = match on {
        true => {
            x = core.neg(1.0)
            w = core.add(x, k)
            yield w
        }
        false => yield x
    }
    z = core.abs(each)
}

layout {
    input each.c at 88
}
";
    let drawing = seen(program);
    assert_eq!(verdict(&drawing, "x", "b"), Ok(()));
    assert_eq!(verdict(&drawing, "x", "c"), Ok(()));
    assert_eq!(verdict(&drawing, "each", "c"), Err(("wire.cycle", false)));
    let source = output(&drawing, "s");
    let volts = drawing.fields[drawing.ports[source].ty.unwrap()].iter().find(|field| field.path == "volts").unwrap();
    let of = |to: &str| matches!(&field_wiring(&drawing, source, volts)[output(&drawing, to)], Some(Verdict::Takes { .. }));
    assert_eq!((of("b"), of("c")), (true, false));
}

/// Commands.md 9.11: a field goes to an input of a node or of a structure, never to an output of the function.
#[test]
fn a_field_goes_to_a_hole_that_only_inputs_read() {
    let drawing = seen(PROGRAM);
    let source = output(&drawing, "s");
    let fields = &drawing.fields[drawing.ports[source].ty.unwrap()];
    let of = |path: &str, to: &str| {
        let field = fields.iter().find(|field| field.path == path).unwrap();
        match &field_wiring(&drawing, source, field)[output(&drawing, to)] {
            Some(Verdict::Takes { .. }) => "takes",
            Some(Verdict::Refused { refusal: Refusal { code, .. }, .. }) => code,
            None => "none",
        }
    };
    assert_eq!(of("volts", "b"), "takes");
    assert_eq!(of("name", "b"), "wire.type_mismatch");
    assert_eq!(of("volts", "c"), "params.invalid");
}

/// What reads the hole by its label alone waits for its line, and reads no value (R-15).
#[test]
fn a_label_reads_no_value() {
    let drawing = seen("labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    #h: b = ?\n    y = core.abs(1.0, after: #h)\n}\n");
    assert_eq!(verdict(&drawing, "x", "b"), Err(("params.invalid", false)));
}

/// Out of a loop, each reader judges what the passages give: one value to `core.abs`, an array to `array.sum`, never the same to both.
#[test]
fn out_of_a_loop_each_reader_judges_the_value() {
    let program = "labcraft 1

use array
use core

fn main(xs: [f64]) -> (y: f64, z: f64) {
    b = ?
    each = for v in xs {
        last v
    }
    y = core.abs(b)
    z = array.sum(b)
}
";
    let drawing = seen(program);
    let hole = &filled_as(&drawing)[&output(&drawing, "b")];
    let source = &drawing.ports[output(&drawing, "each")];
    for collects in [0, 1] {
        let refusal = hole.refusal_of(&drawing, (source.ty, &source.family), collects);
        assert_eq!(refusal.map(|refusal| refusal.code), Some("wire.type_mismatch"), "{collects}");
    }
}

/// A line that gives an output of the function is no such hole: the terminal of the output takes the wire.
#[test]
fn a_hole_of_an_output_is_no_end_by_its_line() {
    let drawing = seen("labcraft 1\n\nfn main(x: f64) -> (y: f64) {\n    y = ?\n}\n");
    assert!(!drawing.ports.iter().any(is_hole));
}

/// The structures around the input, each with what it holds; `after:` and an output ask none.
#[test]
fn the_structures_around_an_input_bring_a_value_in() {
    let program = "labcraft 1

use core

fn main(rows: [[f64]], x: f64) -> (all: [[f64]], y: f64) {
    all = for row in rows {
        one = for v in row {
            w = core.mul(v, x)
            k = core.mul(v, 2.0)
            m = core.add(k)
            collect w
        }
        collect one
    }
    y = core.abs(x)
}
";
    let drawing = seen(program);
    let of = |name: &str| {
        let mut found: Vec<_> = inlets(&drawing, input(&drawing, name))
            .into_iter()
            .map(|inlet| (drawing.placed[inlet.structure].name.clone(), inlet.replaces, inlet.refusal.is_some()))
            .collect();
        found.sort();
        found
    };
    let both = |held: bool| vec![("all".to_owned(), held, false), ("one".to_owned(), held, false)];
    assert_eq!(of("w.b"), both(true));
    assert_eq!(of("k.b"), both(true));
    assert_eq!(of("m.b"), both(false));
    assert_eq!(of("y.x"), []);
    assert!(inlets(&drawing, output(&drawing, "x")).is_empty());
    // The edge is the left side of its structure, and what enters there already takes its height.
    for inlet in inlets(&drawing, input(&drawing, "m.b")) {
        let node = &drawing.placed[inlet.structure];
        assert_eq!((inlet.edge.0, inlet.edge.2), (node.x, node.y + node.height));
        let entering = drawing.ports.iter().find(|port| port.placed == Some(inlet.structure) && port.input && !port.frame && port.enters_as() == "x");
        assert!(inlet.taken.contains(&entering.unwrap().y), "{}", node.name);
    }
}
