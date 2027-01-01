//! A field of a struct (notation 2.7, "A field of a struct"; 3.3; acceptance-0.8.0.md, scenario 7). The struct is the
//! `Step` of `examples/Step.lct`. What is expected is worked out by hand: its fields in the order of its declaration, the
//! three `f64[V]` that an input of `f64[V]` takes and the two texts that it does not (spec 3.3), and past the pill of
//! `.high`, the wire of a number, its family and its colour (notation 4.1, 4.3), up to its terminal.

use super::{checked, drawing_with, graph, index_of};
use crate::graph::{Base, End, Family};
use crate::{DiagramLimits, Drawn, Shape, ViewState, draw, fields_for};

const STEP: &str =
    "labcraft 1\n\ntype Step = struct {\n    name: string,\n    route: string,\n    voltage: f64[V],\n    low: f64[V],\n    high: f64[V],\n}\n";

const MAIN: &str = "labcraft 1\n\nuse core\n\nfn main(step: Step, volts: f64[V]) -> (under: bool) {\n    under = core.lt(volts, step.high)\n}\n";

fn drawn(by_type: bool) -> crate::Drawing {
    let (checked, names) = checked(&[("main.lcf", MAIN), ("Step.lct", STEP)]);
    assert!(checked.report.diagnostics().is_empty(), "{:?}", checked.report.diagnostics());
    let view = ViewState { appearance: crate::Appearance { by_type, ..Default::default() }, fields: true, ..ViewState::default() };
    let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, &view, &DiagramLimits::default()) else { panic!() };
    drawing
}

/// The input of `core.lt` that reads `step.high`, and the terminal where `step` starts.
fn ends(drawing: &crate::Drawing) -> (&crate::Port, &crate::Port) {
    let input = drawing.ports.iter().find(|port| port.input && port.name == "under.b").unwrap();
    let source = drawing.ports.iter().find(|port| !port.input && port.name == "step").unwrap();
    (input, source)
}

/// Scenario 7, 1: the fields of `step` offered to an input of `f64[V]`: `.voltage`, `.low` and `.high` fit, no other.
#[test]
fn the_fields_that_fit_an_input_are_the_fields_of_its_type() {
    let drawing = drawn(false);
    let (input, source) = ends(&drawing);
    let offered = fields_for(&drawing, source, input);
    let paths: Vec<&str> = offered.iter().map(|field| field.path.as_str()).collect();
    assert_eq!(paths, ["name", "route", "voltage", "low", "high"]);
    let fitting: Vec<&str> = offered.iter().filter(|field| field.refusal.is_none()).map(|field| field.path.as_str()).collect();
    assert_eq!(fitting, ["voltage", "low", "high"]);
    assert_eq!(offered[0].ty, "string");
    assert_eq!(offered[2].ty, "f64[V]");
    // The input knows the field it reads, and where its pill is, which a click opens the list on.
    let [crate::FieldPill { path, area: (x, _, width, _), .. }] = &input.pills[..] else { panic!("{:?}", input.pills) };
    assert_eq!(path, "high");
    assert!(x + width < input.x, "{:?} at {}", input.pills, input.x);
    // A wire of the value itself, by a drag, is refused there: the drop offers the fields instead.
    let verdicts = crate::wiring(&drawing, drawing.ports.iter().position(|port| std::ptr::eq(port, source)).unwrap());
    let at = drawing.ports.iter().position(|port| std::ptr::eq(port, input)).unwrap();
    assert!(matches!(verdicts[at], Some(crate::Verdict::Refused { wrong_type: true, .. })), "{:?}", verdicts[at]);
}

/// The fields are the window's: an export lists none (notation 2.7). A field whose path is longer than a gesture would
/// write is left out, and the list keeps its bound.
#[test]
fn an_export_lists_no_field_and_a_long_path_is_left_out() {
    let (plain, names) = checked(&[("main.lcf", MAIN), ("Step.lct", STEP)]);
    let Drawn::Drawing(export) = draw(&plain, index_of(&plain, "main.lcf"), &names, &ViewState::default(), &DiagramLimits::default()) else {
        panic!()
    };
    assert!(export.fields.iter().all(Vec::is_empty), "{:?}", export.fields);
    let long = "n".repeat(crate::graph::LONGEST_FIELD_PATH + 1);
    let ty = format!("labcraft 1\n\ntype Step = struct {{\n    {long}: string,\n    high: f64[V],\n}}\n");
    let (long_named, names) = checked(&[("main.lcf", MAIN), ("Step.lct", &ty)]);
    let view = ViewState { fields: true, ..ViewState::default() };
    let Drawn::Drawing(drawing) = draw(&long_named, index_of(&long_named, "main.lcf"), &names, &view, &DiagramLimits::default()) else { panic!() };
    let listed: Vec<&str> = drawing.fields.iter().flatten().map(|field| field.path.as_str()).collect();
    assert_eq!(listed, ["high"]);
}

/// Scenario 7, 4: past the pill, the wire is a stub of the family of the field up to its terminal, in its colour in the
/// mode; before it, the wire of the struct, which stops at the pill. An image has the stub too.
#[test]
fn past_the_pill_the_wire_has_the_family_and_the_colour_of_the_field() {
    for by_type in [false, true] {
        let drawing = drawn(by_type);
        let (input, _) = ends(&drawing);
        let (x, y, width, _) = input.pills[0].area;
        let group = super::wire_of(&drawing, "step");
        let wires: Vec<(&Vec<(i64, i64)>, crate::WireStyle)> = group
            .shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Wire { points, style } => Some((points, *style)),
                _ => None,
            })
            .collect();
        let style = |base: Base| crate::size::by_type(by_type, || crate::size::wire_style(Family { base, dimensions: 0 }, crate::frame_fill(0)));
        let terminal = (input.x, input.y);
        let stub = wires.iter().find(|(points, _)| points.last() == Some(&terminal)).expect("a wire reaches the terminal");
        assert_eq!(stub.1, style(Base::Number), "the stub, by_type {by_type}");
        assert_eq!(stub.0.first(), Some(&(x + width, terminal.1)), "it starts at the right edge of the pill");
        let trunk = wires.iter().find(|(_, style_of)| *style_of == style(Base::Struct)).expect("the wire of the struct");
        assert!(trunk.0.last().is_some_and(|&(end_x, _)| end_x <= x + width && end_x >= x), "{:?} for a pill from {x} at {y}", trunk.0);
        if by_type {
            assert_eq!(stub.1.token, "type.number");
            assert_eq!(trunk.1.token, "type.struct");
        }
    }
}

/// The files of the programs that read a `Limits`, or that convert: `body` is that of `main`.
fn files_of(signature: &str, body: &str) -> [(&'static str, String); 6] {
    let taking = |name: &str, ty: &str| format!("labcraft 1\n\nfn {name}(v: {ty}) -> (w: {ty}) {{\n    w = v\n}}\n");
    let limits = "labcraft 1\n\ntype Limits = struct {\n    low: f64,\n    mv: f64[mV],\n    on: bool,\n    n: i32,\n    last_index: i32,\n    inner: Inner,\n}\n";
    [
        ("main.lcf", format!("labcraft 1\n\nuse core\n\nfn main{signature} {{\n{body}}}\n")),
        ("Limits.lct", limits.to_owned()),
        ("Inner.lct", "labcraft 1\n\ntype Inner = struct { low: f64, high: f64 }\n".to_owned()),
        ("plain.lcf", taking("plain", "f64")),
        ("volts.lcf", taking("volts", "f64[V]")),
        ("millivolts.lcf", taking("millivolts", "f64[mV]")),
    ]
}

/// The pills of `main`, each after the terminal that its wire reaches, with its whole conversion: `y.x .low`, `n →V (f64[mV]→f64[V])`.
fn pills(signature: &str, body: &str) -> Vec<String> {
    let files = files_of(signature, body);
    let (checked, names) = checked(&files.each_ref().map(|(shown, text)| (*shown, text.as_str())));
    assert!(checked.report.diagnostics().is_empty(), "{:?}\n{body}", checked.report.diagnostics());
    let graph = graph(&checked, &names, "main.lcf");
    let shown = |(&(body, wire), pill): (&(usize, usize), &crate::graph::Pill)| {
        let of = &graph.bodies[body];
        let end = match of.wires[wire].to {
            End::Node { node, terminal } => format!("{}.{}", graph.nodes[node].key, graph.nodes[node].inputs[terminal].name),
            End::Right(at) => of.right[at].terminal.name.clone(),
            end => format!("{end:?}"),
        };
        let conversion = pill.conversion.as_ref().map(|whole| format!(" ({whole})")).unwrap_or_default();
        format!("{end} {}{conversion}", pill.text)
    };
    let mut found: Vec<String> = graph.pills.iter().map(shown).collect();
    found.sort();
    found
}

/// Two programs that read one field: by a second name, and by its path where it is read.
const BY_NAME_OR_BY_PATH: [(&str, &str, &str, &[&str]); 7] = [
    ("(s: Limits) -> (y: f64)", "    m = s.low\n    y = core.abs(m)\n", "    y = core.abs(s.low)\n", &["y.x .low"]),
    ("(s: Limits) -> (y: f64)", "    m = s.inner\n    n = m.low\n    y = core.abs(n)\n", "    y = core.abs(s.inner.low)\n", &["y.x .inner.low"]),
    ("(s: Limits) -> (y: f64)", "    m = s\n    y = core.abs(m.low)\n", "    y = core.abs(s.low)\n", &["y.x .low"]),
    ("(s: Limits) -> (y: f64)", "    m = s.inner\n    y = core.abs(m.low)\n", "    y = core.abs(s.inner.low)\n", &["y.x .inner.low"]),
    (
        "(s: Limits) -> (y: f64, z: f64)",
        "    m = s.low\n    y = core.abs(m)\n    z = core.neg(m)\n",
        "    y = core.abs(s.low)\n    z = core.neg(s.low)\n",
        &["y.x .low", "z.x .low"],
    ),
    // In the structure where it is read, the line reads the struct at its notch.
    (
        "(s: Limits) -> (y: f64)",
        "    y = loop carry c = 0.0 {\n        m = s.low\n        t = core.add(c, m)\n        next c = t\n        until true\n    }\n",
        "    y = loop carry c = 0.0 {\n        t = core.add(c, s.low)\n        next c = t\n        until true\n    }\n",
        &["t.b .low"],
    ),
    (
        "(s: Limits) -> (y: f64)",
        "    y = loop carry c = 0.0 {\n        m = s.low\n        over = core.gt(c, 1.0)\n        next c = m\n        until over\n    }\n",
        "    y = loop carry c = 0.0 {\n        over = core.gt(c, 1.0)\n        next c = s.low\n        until over\n    }\n",
        &["next c .low"],
    ),
];

/// Notation 3.3: the pill has every field read since the terminal where the wire starts, once, whether a reader writes it or a line that
/// gives a second name (`m = s.low`), and stands where that of the path written at the reader does.
#[test]
fn the_pill_of_a_field_is_that_of_a_path_whatever_name_reads_it() {
    for (signature, by_name, by_path, expected) in BY_NAME_OR_BY_PATH {
        assert_eq!(pills(signature, by_path), expected, "{by_path}");
        assert_eq!(pills(signature, by_name), expected, "{by_name}");
    }
}

/// Notation 2.7, "A field of a struct": the wire of a struct goes up to the pill and the stub of the field past it, also when a second
/// name reads the field: the wires, the tooltips and the pill that a click opens are those of the path written at the reader.
#[test]
fn a_field_read_by_a_second_name_is_drawn_as_its_path_is() {
    for (signature, by_name, by_path, _) in BY_NAME_OR_BY_PATH {
        let [named, written] = [by_name, by_path].map(|body| {
            let files = files_of(signature, body);
            let drawing = drawing_with(&files.each_ref().map(|(shown, text)| (*shown, text.as_str())));
            let shapes = drawing.groups.iter().flat_map(|group| &group.shapes);
            let wires: Vec<Shape> = shapes.filter(|shape| matches!(shape, Shape::Wire { .. })).cloned().collect();
            let hints: Vec<String> = drawing.hints.iter().map(|hint| hint.text.clone()).collect();
            let read = drawing.ports.iter().filter(|port| port.input);
            let read: Vec<_> = read.flat_map(|port| port.pills.iter().map(|pill| (port.name.clone(), pill.path.clone(), pill.area))).collect();
            (wires, hints, read)
        });
        assert_eq!(named, written, "{by_name}");
    }
}

/// Notation 4.2: a conversion that a line which gives a second name makes (`n = x`) shows before what reads that name too, in one pill
/// with the fields and with the conversion of the reader, from the type where the wire starts to the one that the terminal takes; none
/// when the two are one type, which leaves nothing to say. The types are those of the signatures.
#[test]
fn the_pill_of_a_conversion_goes_from_the_start_of_the_wire_to_what_reads_it() {
    let volts = "(f64[mV]\u{2192}f64[V])";
    let to_volts = |end: &str| format!("{end} \u{2192}V {volts}");
    let rows: [(&str, &str, Vec<String>); 6] = [
        ("(x: f64[mV]) -> (n: f64[V], y: f64[V])", "    n = x\n    y = core.abs(n)\n", vec![to_volts("n"), to_volts("y.x")]),
        ("(s: Limits) -> (n: f64[V], y: f64[V])", "    n = s.mv\n    y = core.abs(n)\n", vec![to_volts("n .mv"), to_volts("y.x .mv")]),
        (
            "(x: i16) -> (n: i32, y: f64)",
            "    n = x\n    y = plain(n)\n",
            vec!["n \u{2192} (i16\u{2192}i32)".to_owned(), "y.v \u{2192} (i16\u{2192}f64)".to_owned()],
        ),
        ("(x: f64[mV]) -> (n: f64[V], y: f64[mV])", "    n = x\n    y = millivolts(n)\n", vec![to_volts("n")]),
        ("(s: Limits) -> (n: f64[V], y: f64[mV])", "    n = s.mv\n    y = millivolts(n)\n", vec![to_volts("n .mv"), "y.v .mv".to_owned()]),
        // The conversion that the reader makes by itself.
        ("(s: Limits) -> (y: f64[V])", "    m = s.mv\n    y = volts(m)\n", vec![to_volts("y.v .mv")]),
    ];
    for (signature, body, expected) in rows {
        assert_eq!(pills(signature, body), expected, "{body}");
    }
    // Whole in the tooltip of each terminal, that of `n` on the two halves of its square, and in `data-conversion` (cli.md 7.2).
    let files = files_of("(x: f64[mV]) -> (n: f64[V], y: f64[V], z: f64[V])", "    n = x\n    y = core.abs(n)\n    z = core.neg(n)\n");
    let drawing = drawing_with(&files.each_ref().map(|(shown, text)| (*shown, text.as_str())));
    let whole = "f64[mV]\u{2192}f64[V]";
    assert_eq!(drawing.hints.iter().filter(|hint| hint.text.ends_with(&format!("converted: {whole}"))).count(), 4);
    assert_eq!(super::wire_into(&drawing, "z.x").map(|wire| wire.conversions.clone()), Some(vec![whole.to_owned(); 3]));
}

/// Notation 3.3 and 5: a value given a second name outside a structure and read inside enters it under that name, so what stands on its wire
/// shows once, before the edge, the outermost one of several; inside, only what a line or a reader there adds, from the notch on. A
/// selector is the notch of its value.
#[test]
fn a_second_name_that_enters_a_structure_shows_its_way_before_the_edge() {
    let looped = |lines: &str, read: &str| {
        format!("{lines}    y = loop carry c = 0.0 {{\n        t = core.add(c, {read})\n        next c = t\n        until true\n    }}\n")
    };
    let limits = "(s: Limits) -> (y: f64)";
    let nested = "    m = s.low\n    y = loop {\n        w = match on {\n            true => {\n                t = core.abs(m)\n                \
                  yield t\n            }\n            false => yield 0.0\n        }\n        last w\n        until true\n    }\n";
    let selected = "    m = s.on\n    y = match m {\n        true => {\n            t = core.not(m)\n            yield t\n        }\n        \
                    false => yield false\n    }\n";
    let volts = "\u{2192}V (f64[mV]\u{2192}f64[V])";
    let rows: [(&str, String, Vec<String>); 7] = [
        (limits, looped("    m = s.low\n", "m"), vec!["y.s.low .low".to_owned()]),
        (limits, looped("    m = s.inner\n", "m.low"), vec!["t.b .low".to_owned(), "y.s.inner .inner".to_owned()]),
        (limits, looped("    m = s.inner\n    n = m.low\n", "n"), vec!["y.m.low .inner.low".to_owned()]),
        (
            "(s: Limits) -> (y: f64, z: f64)",
            looped("    m = s.low\n    z = core.abs(m)\n", "m"),
            vec!["y.s.low .low".to_owned(), "z.x .low".to_owned()],
        ),
        ("(s: Limits, on: bool) -> (y: f64)", nested.to_owned(), vec!["y.s.low .low".to_owned()]),
        ("(s: Limits) -> (y: bool)", selected.to_owned(), vec!["y.m .on".to_owned()]),
        (
            "(x: f64[mV], c0: f64[V]) -> (n: f64[V], y: f64[V])",
            looped("    n = x\n", "n").replace("c = 0.0", "c = c0"),
            vec![format!("n {volts}"), format!("y.x {volts}")],
        ),
    ];
    for (signature, body, expected) in rows {
        assert_eq!(pills(signature, &body), expected, "{body}");
    }
}

/// The edge of the loop takes `s.low`, a number, as on its notch inside: before it, the wire of the struct up to the pill, then the stub
/// of the field. The pill has room of its own beside the block that stands before the loop. The wire is of all `s`, so the notch of the
/// field has no `Port::group`.
#[test]
fn the_wire_of_a_second_name_is_that_of_the_struct_up_to_the_pill_before_the_edge() {
    let body = "    a = core.abs(1.0)\n    m = s.inner.low\n    y = loop carry c = a {\n        t = core.add(c, m)\n        next c = t\n        \
                until true\n    }\n";
    let files = files_of("(s: Limits) -> (y: f64)", body);
    let drawing = drawing_with(&files.each_ref().map(|(shown, text)| (*shown, text.as_str())));
    let edge = drawing.ports.iter().find(|port| port.input && port.name.is_empty() && port.caption == "s.inner.low").unwrap();
    assert_eq!(edge.pills[0].path, "inner.low");
    let (left, _, width, _) = edge.pills[0].area;
    let before = drawing.placed.iter().find(|placed| placed.name == "a").unwrap();
    assert!(before.x + before.width < left && left + width < edge.x, "{left}, {width} between {} and {}", before.x + before.width, edge.x);
    let wire = super::wire_into(&drawing, "y.s.inner.low").unwrap();
    assert_eq!(wire.from.as_deref(), Some("fn.s"));
    let style = |base: Base| crate::size::wire_style(Family { base, dimensions: 0 }, crate::frame_fill(0));
    let ends = |shape: &Shape, at: (i64, i64), of: Base| matches!(shape, Shape::Wire { points, style: found } if points.last() == Some(&at) && *found == style(of));
    let shapes = || drawing.groups.iter().flat_map(|group| &group.shapes);
    assert!(shapes().any(|shape| ends(shape, (left, edge.y), Base::Struct) || ends(shape, (left + width, edge.y), Base::Struct)), "up to the pill");
    assert!(shapes().any(|shape| ends(shape, (edge.x, edge.y), Base::Number)), "past the pill");
    let hints = drawing.hints.iter().filter(|hint| hint.text == "s.inner.low: f64").count();
    assert_eq!(hints, 2, "the terminal and the notch");
    let notch = drawing.ports.iter().find(|port| port.notch && port.caption == "s.inner.low").expect("the notch");
    let value = drawing.ports.iter().find(|port| !port.input && port.name == "s").expect("the input `s` of the function");
    assert!(value.group.is_some(), "`s` has the group of its wire");
    assert_eq!(notch.group, None, "the notch of a field has none");
}

/// Notation 2.2: a pill stands before the structure that its wire enters, in room of its own, clear of the block before it: at a carry and at a
/// selector, by a path and by a second name; at a range of two fields, whichever is the longer.
#[test]
fn the_pill_before_an_input_of_a_structure_covers_no_block() {
    let looped = |lines: &str, start: &str| {
        format!(
            "    a = core.abs(1.0)\n{lines}    y, z = loop carry d = a, carry c = {start} {{\n        t = core.add(c, d)\n        next d = t\n        \
             next c = d\n        until true\n    }}\n"
        )
    };
    let chosen = |lines: &str, on: &str| {
        format!("    a = core.abs(1.0)\n{lines}    y = match {on} {{\n        true => yield a\n        false => yield 0.0\n    }}\n")
    };
    let ranged =
        |bounds: &str| format!("    a = core.abs(1.0)\n    y = for i in {bounds} {{\n        t = core.add(a, 1.0)\n        collect t\n    }}\n");
    let (two, one, many) = ("(s: Limits) -> (y: f64, z: f64)", "(s: Limits) -> (y: f64)", "(s: Limits) -> (y: [f64])");
    for (signature, body) in [
        (two, looped("", "s.inner.low")),
        (two, looped("    m = s.inner.low\n", "m")),
        (one, chosen("", "s.on")),
        (one, chosen("    m = s.on\n", "m")),
        (many, ranged("s.last_index..s.n")),
        (many, ranged("s.n..s.last_index")),
    ] {
        let files = files_of(signature, &body);
        let drawing = drawing_with(&files.each_ref().map(|(shown, text)| (*shown, text.as_str())));
        // The pills that the wires draw, a box each; the box of a constant is of its node.
        let shapes = drawing.groups.iter().filter(|group| group.wire.is_some()).flat_map(|group| &group.shapes);
        let left = shapes.filter_map(|shape| match shape {
            Shape::Rect { x, paint, .. } if paint.fill_token() == Some("pill.fill") => Some(*x),
            _ => None,
        });
        let left = left.min();
        let before = drawing.placed.iter().find(|placed| placed.name == "a").unwrap();
        let right = before.x + before.width;
        assert!(left.is_some_and(|left| left > right), "a pill from {left:?}, a block up to {right}\n{body}");
    }
}

/// `main` where the terminal `end` on the right edge of a structure takes `read`, after the line `outside` before the structure and the line
/// `inside` of its body: its signature and its body. `converted`: beside a value in V, so that `read` converts to V there.
fn given_by(end: &str, converted: bool, outside: &str, inside: &str, read: &str) -> (String, String) {
    let line = |spaces: usize, text: &str| if text.is_empty() { String::new() } else { format!("{:spaces$}{text}\n", "") };
    let first = line(8, inside);
    let (scalar, other) = if converted { ("f64[V]", "v") } else { ("f64", "0.0") };
    // Alone in its loop, a `collect` or a `last` keeps the type of its value: in an array, the first element decides.
    let (element, taken) = if converted { ("[f64[V]]", format!("[v, {read}]")) } else { ("f64", read.to_owned()) };
    let (ty, body) = match end {
        "yield" => {
            let first = line(12, inside);
            let arms = format!("        true => yield {other}\n        false => {{\n{first}            yield {read}\n        }}\n");
            (scalar.to_owned(), format!("    y = match on {{\n{arms}    }}\n"))
        }
        "collect" => (format!("[{element}]"), format!("    y = for i in 0..3 {{\n{first}        collect {taken}\n    }}\n")),
        "last" => (element.to_owned(), format!("    y = loop {{\n{first}        last {taken}\n        until on\n    }}\n")),
        _ => ("f64[V]".to_owned(), format!("    y = loop {{\n{first}        last v\n        until {read}\n    }}\n")),
    };
    (format!("(s: Limits, x: f64[mV], v: f64[V], on: bool) -> (y: {ty})"), format!("{}{body}", line(4, outside)))
}

/// Notation 3.3 and 4.2: the pill of a field, of a conversion or of both stands before the terminal that receives the value, also when that
/// terminal is on the right edge of a structure, a `yield`, a `collect`, a `last` or an `until`, by the path or by a second name given in the
/// body. A second name given outside has its field before the edge that it enters, and the conversion of the reader stays inside.
#[test]
fn what_a_structure_gives_shows_its_field_and_its_conversion() {
    let volts = "\u{2192}V (f64[mV]\u{2192}f64[V])";
    let mut wrong = Vec::new();
    for (end, read, field, converted) in [
        ("yield", "s.low", ".low", false),
        ("yield", "s.inner.low", ".inner.low", false),
        ("yield", "x", "", true),
        ("yield", "s.mv", ".mv", true),
        ("collect", "s.low", ".low", false),
        ("collect", "x", "", true),
        ("collect", "s.mv", ".mv", true),
        ("last", "s.low", ".low", false),
        ("last", "x", "", true),
        ("last", "s.mv", ".mv", true),
        ("until", "s.on", ".on", false),
    ] {
        let terminal = if end == "until" { "until" } else { "y" };
        let conversion = if converted { volts } else { "" };
        let together: Vec<&str> = [field, conversion].into_iter().filter(|part| !part.is_empty()).collect();
        let before_the_terminal = vec![format!("{terminal} {}", together.join(" "))];
        let mut before_the_edge: Vec<String> = Vec::new();
        before_the_edge.extend(converted.then(|| format!("{terminal} {volts}")));
        before_the_edge.extend((!field.is_empty()).then(|| format!("y.{read} {field}")));
        let named = format!("m = {read}");
        for (outside, inside, taken, expected) in
            [("", "", read, &before_the_terminal), ("", named.as_str(), "m", &before_the_terminal), (named.as_str(), "", "m", &before_the_edge)]
        {
            let (signature, body) = given_by(end, converted, outside, inside, taken);
            let found = pills(&signature, &body);
            if found != *expected {
                wrong.push(format!("{found:?}, expected {expected:?}\n{body}"));
            }
        }
    }
    // The next value of a carry, which ends on the right edge too.
    let carry = |outside: &str, inside: &str, read: &str| {
        format!("{outside}    y = loop carry c = v {{\n{inside}        over = core.gt(c, v)\n        next c = {read}\n        until over\n    }}\n")
    };
    for (body, expected) in [
        (carry("", "", "s.mv"), vec![format!("next c .mv {volts}")]),
        (carry("", "        m = s.mv\n", "m"), vec![format!("next c .mv {volts}")]),
        (carry("    m = s.mv\n", "", "m"), vec![format!("next c {volts}"), "y.s.mv .mv".to_owned()]),
    ] {
        let found = pills("(s: Limits, v: f64[V]) -> (y: f64[V])", &body);
        if found != expected {
            wrong.push(format!("{found:?}, expected {expected:?}\n{body}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Notation 4.2: an output of the function that a node gives converted (spec 3.3), read again: the wire of each reader starts at the node,
/// whose value is not converted yet, and shows one conversion, from the type that the node gives to the one that the reader takes; none
/// when the two are one type. A structure that gives the output is such a node.
#[test]
fn an_output_that_a_node_gives_converted_shows_it_to_each_reader() {
    let to_volts = |end: &str| format!("{end} \u{2192}V (f64[mV]\u{2192}f64[V])");
    let wider = |end: &str, from: &str, to: &str| format!("{end} \u{2192} ({from}\u{2192}{to})");
    let given = "    n = core.abs(x)\n";
    let rows: [(&str, String, Vec<String>); 12] = [
        ("(x: f64[mV]) -> (n: f64[V], y: f64[V])", format!("{given}    y = core.abs(n)\n"), vec![to_volts("n"), to_volts("y.x")]),
        ("(x: f64[mV]) -> (n: f64[V], y: f64[V])", format!("{given}    k = n\n    y = core.abs(k)\n"), vec![to_volts("n"), to_volts("y.x")]),
        ("(x: f64[mV]) -> (n: f64[V], y: f64[V])", format!("{given}    y = n\n"), vec![to_volts("n"), to_volts("y")]),
        ("(x: i16) -> (n: i32, y: f64)", format!("{given}    y = plain(n)\n"), vec![wider("n", "i16", "i32"), wider("y.v", "i16", "f64")]),
        ("(x: f64[mV]) -> (n: f64[V], y: f64[mV])", format!("{given}    y = millivolts(n)\n"), vec![to_volts("n")]),
        ("(x: f64[mV], v: f64[V]) -> (n: f64[V], y: [f64[V]])", format!("{given}    y = [v, n]\n"), vec![to_volts("n"), to_volts("y.1")]),
        // Into a structure: what a `for` walks, the first value of a carry, a selector, which is the notch of its value too, and what an
        // arm reads, across the edge.
        (
            "(x: i16) -> (n: i32, y: [i32])",
            format!("{given}    y = for i in 0..n {{\n        collect i\n    }}\n"),
            vec![wider("n", "i16", "i32"), wider("y.i", "i16", "i32")],
        ),
        (
            "(x: f64[mV]) -> (n: f64[V], y: f64[V])",
            format!("{given}    y = loop carry c = n {{\n        next c = c\n        until true\n    }}\n"),
            vec![to_volts("n"), to_volts("y.c")],
        ),
        (
            "(x: i16) -> (n: i32, y: f64)",
            format!(
                "{given}    y = match n {{\n        0 => yield 0.0\n        _ => {{\n            t = plain(n)\n            yield t\n        }}\n    }}\n"
            ),
            vec![wider("n", "i16", "i32"), wider("t.v", "i32", "f64"), wider("y.n", "i16", "i32")],
        ),
        (
            "(x: f64[mV], v: f64[V], on: bool) -> (n: f64[V], y: f64[V])",
            format!("{given}    y = match on {{\n        true => yield v\n        false => yield n\n    }}\n"),
            vec![to_volts("n"), to_volts("y.n")],
        ),
        (
            "(x: f64[mV], z: f64[mV], on: bool) -> (n: f64[V], y: f64[V])",
            "    n = match on {\n        true => yield x\n        false => yield z\n    }\n    y = core.abs(n)\n".to_owned(),
            vec![to_volts("n"), to_volts("y.x")],
        ),
        ("(x: f64[V]) -> (n: f64[V], y: f64[V])", format!("{given}    y = core.abs(n)\n"), Vec::new()),
    ];
    let mut wrong = Vec::new();
    for (signature, body, expected) in rows {
        let found = pills(signature, &body);
        if found != expected {
            wrong.push(format!("{found:?}, expected {expected:?}\n{body}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Notation 2.7, "A field of a struct": before the pill, the wire to a `yield` is that of the struct, whoever reads the field; past it, that
/// of the field. No input of a node takes that field: a click on the pill opens no list.
#[test]
fn the_wire_to_the_right_edge_is_that_of_the_struct_up_to_the_pill() {
    for (inside, read) in [("", "s.low"), ("m = s.low", "m")] {
        let (signature, body) = given_by("yield", false, "", inside, read);
        let files = files_of(&signature, &body);
        let (checked, names) = checked(&files.each_ref().map(|(shown, text)| (*shown, text.as_str())));
        let graph = graph(&checked, &names, "main.lcf");
        let of = |base: Base| Some(Family { base, dimensions: 0 });
        let given = graph.bodies.iter().skip(1).flat_map(|body| &body.wires).find(|wire| matches!(wire.to, End::Right(_)));
        assert_eq!(given.map(|wire| wire.family), of(Base::Struct), "{body}");
        let fields: Vec<_> = graph.pills.values().filter_map(|pill| pill.field.clone()).collect();
        assert_eq!(fields, [crate::graph::PillField { path: "low".to_owned(), family: of(Base::Number), reader: None }], "{body}");
    }
}

/// A box of a drawing: its corner, its width and its height.
type Area = (i64, i64, i64, i64);

/// Whether two boxes have a point inside both.
fn overlap(a: Area, b: Area) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

/// The pill of a wire as a drawing has it: its box, its text, and its place in the order of the shapes, by group and by shape.
struct PillDrawn {
    area: Area,
    text: String,
    at: (usize, usize),
}

/// The pills that the wires of `drawing` draw, in the order of its shapes.
fn pills_drawn(drawing: &crate::Drawing) -> Vec<PillDrawn> {
    let mut found = Vec::new();
    for (index, group) in drawing.groups.iter().enumerate().filter(|(_, group)| group.wire.is_some()) {
        for (place, pair) in group.shapes.windows(2).enumerate() {
            let (Shape::Rect { x, y, width, height, paint, .. }, Shape::Text { runs, .. }) = (&pair[0], &pair[1]) else { continue };
            if paint.fill_token() == Some("pill.fill") {
                let text = runs.iter().map(|run| run.text.as_str()).collect();
                found.push(PillDrawn { area: (*x, *y, *width, *height), text, at: (index, place) });
            }
        }
    }
    found
}

/// The wires drawn over `pill`: those that cross it and come after it in the order of the shapes.
fn wires_over(drawing: &crate::Drawing, pill: &PillDrawn) -> Vec<String> {
    let mut found = Vec::new();
    for (index, group) in drawing.groups.iter().enumerate() {
        for (place, shape) in group.shapes.iter().enumerate().filter(|&(place, _)| (index, place) > pill.at) {
            let Shape::Wire { points, .. } = shape else { continue };
            let crosses = |pair: &[(i64, i64)]| {
                let (a, b) = (pair[0], pair[1]);
                overlap(pill.area, (a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs()))
            };
            if points.windows(2).any(crosses) {
                found.push(format!("the wire {points:?} of the shape {:?} is over the pill {:?} of {:?}", (index, place), pill.area, pill.at));
            }
        }
    }
    found
}

/// What `pill` covers or lies under: each box, shape and text of `drawing` that meets it, but its own, the wires, and a frame that holds it.
fn under_or_over(drawing: &crate::Drawing, pill: &PillDrawn) -> Vec<String> {
    let (left, top, width, height) = pill.area;
    let mut found = Vec::new();
    for (index, group) in drawing.groups.iter().enumerate() {
        for (place, shape) in group.shapes.iter().enumerate() {
            let own = index == pill.at.0 && (pill.at.1..=pill.at.1 + 1).contains(&place);
            if own || matches!(shape, Shape::Wire { .. }) {
                continue;
            }
            let (x0, y0, x1, y1) = crate::extent(shape);
            let holds = x0 < left && y0 < top && left + width < x1 && top + height < y1;
            if !holds && overlap(pill.area, (x0, y0, x1 - x0, y1 - y0)) {
                found.push(format!("{:?} at {:?} meets {shape:?}", pill.text, pill.area));
            }
        }
    }
    found
}

/// Of `pills`, those on the last stretch of the wires that end at `at`, on the side `side` of a block or of a structure, the nearest first: on
/// the left and the right side at the height of the terminal, above and below a block with their right end half a pill past it, or, for the one
/// terminal of `same`, in the middle of its block, 4 right of it (3.2).
fn before<'p>(pills: &'p [PillDrawn], (x, y): (i64, i64), side: &str) -> Vec<&'p PillDrawn> {
    let far = |pill: &PillDrawn| {
        let (left, top, width, height) = pill.area;
        let end = x + height / 2 - width;
        let centred = (x + 400 - width / 2).min(x - height / 2).max(end);
        let (level, plumb) = (top + height / 2 == y, left == end || left == centred);
        match side {
            "top" => (plumb && top < y).then_some(y - top),
            "bottom" => (plumb && top > y).then_some(top - y),
            "right" => (level && left > x).then_some(left - x),
            _ => (level && left < x).then_some(x - left),
        }
    };
    let mut found: Vec<(i64, &PillDrawn)> = pills.iter().filter_map(|pill| Some((far(pill)?, pill))).collect();
    found.sort_by_key(|&(far, _)| far);
    found.into_iter().map(|(_, pill)| pill).collect()
}

/// The drawing of `main` with this signature and this body, every node in standard view when `side` says so, else the inputs of `same`, `v`,
/// and of `pair`, `a` and `b`, on that side of their blocks.
fn drawn_on(side: &str, signature: &str, body: &str) -> crate::Drawing {
    let ints = |name: &str, inputs: &str, given: &str, lines: &str| {
        let terminals = if matches!(side, "left" | "standard") { String::new() } else { format!("\nterminals {{\n{lines}}}\n") };
        format!("labcraft 1\n\nfn {name}({inputs}) -> (w: [i32]) {{\n    w = {given}\n}}\n{terminals}")
    };
    let mut files = files_of(signature, body).to_vec();
    files.push(("same.lcf", ints("same", "v: [i32]", "v", &format!("    {side} 2 v\n"))));
    files.push(("pair.lcf", ints("pair", "a: [i32], b: [i32]", "a", &format!("    {side} 2 a\n    {side} 3 b\n"))));
    let files: Vec<(&str, &str)> = files.iter().map(|(shown, text)| (*shown, text.as_str())).collect();
    super::drawing_seen(&files, &[], &ViewState { standard_everywhere: side == "standard", ..ViewState::default() })
}

/// The signature of `main`, its body, the input that several wires reach, and the pills expected at each of its points, from its height down:
/// the start of the text of each, the nearest to the input first.
type Rows = Vec<(&'static str, String, &'static str, Vec<(i64, Vec<&'static str>)>)>;

const INTS: &str = "(s: Limits, t: Limits, j: i32, k: i16, l: i16) -> (y: [i32])";

/// The programs where a pill shares its input with a box or with other wires: the bounds of a range, which enter at two points when both are
/// wires, and the elements of an array written in a call or in a clause, which enter at one. No bound converts by itself, the two meet in one
/// type (spec 3.4): the conversion of a bound is that of a second name, `n = k`.
fn pills_that_share_an_input() -> Rows {
    let end = crate::style::compact_pitch();
    let walked = |lines: &str, bounds: &str| format!("{lines}    y = for i in {bounds} {{\n        collect i\n    }}\n");
    let array = |elements: &str| format!("    y = same([{elements}])\n");
    let named = "(s: Limits, k: i16, l: i16) -> (m: i32, n: i32, y: [i32])";
    let lines = "    m = l\n    n = k\n";
    vec![
        (INTS, walked("", "s.n..s.last_index"), "y.i", vec![(0, vec![".n"]), (end, vec![".last"])]),
        (INTS, walked("", "s.last_index..s.n"), "y.i", vec![(0, vec![".last"]), (end, vec![".n"])]),
        (INTS, walked("", "s.n..t.n"), "y.i", vec![(0, vec![".n"]), (end, vec![".n"])]),
        (INTS, walked("", "s.n..s.n"), "y.i", vec![(0, vec![".n"]), (end, vec![".n"])]),
        (named, walked(lines, "n..m"), "y.i", vec![(0, vec!["\u{2192}"]), (end, vec!["\u{2192}"])]),
        (named, walked(lines, "s.n..m"), "y.i", vec![(0, vec![".n"]), (end, vec!["\u{2192}"])]),
        (named, walked(lines, "n..s.n"), "y.i", vec![(0, vec!["\u{2192}"]), (end, vec![".n"])]),
        (INTS, array("s.n, s.last_index"), "y.v", vec![(0, vec![".n", ".last"])]),
        (INTS, array("s.n, s.n"), "y.v", vec![(0, vec![".n", ".n"])]),
        (INTS, array("s.last_index, t.n"), "y.v", vec![(0, vec![".last", ".n"])]),
        (INTS, array("t.n, s.n, t.last_index"), "y.v", vec![(0, vec![".n", ".n", ".last"])]),
        (INTS, array("j, k, l"), "y.v", vec![(0, vec!["\u{2192}", "\u{2192}"])]),
        (INTS, array("s.n, k"), "y.v", vec![(0, vec![".n", "\u{2192}"])]),
        (INTS, array("j, k, s.n"), "y.v", vec![(0, vec!["\u{2192}", ".n"])]),
        (INTS, "    y = for x in [s.n, s.last_index] {\n        collect x\n    }\n".to_owned(), "y.x", vec![(0, vec![".n", ".last"])]),
        // One pill, beside the box alone, a constant bound or a wire without a pill.
        (INTS, walked("", "0..s.n"), "y.i", vec![(0, vec![".n"])]),
        (INTS, walked("", "s.n..9"), "y.i", vec![(0, vec![".n"])]),
        (INTS, walked("", "j..s.n"), "y.i", vec![(0, vec![]), (end, vec![".n"])]),
        (INTS, walked("", "s.n..j"), "y.i", vec![(0, vec![".n"]), (end, vec![])]),
        (named, walked(lines, "0..n"), "y.i", vec![(0, vec!["\u{2192}"])]),
        (INTS, array("s.n"), "y.v", vec![(0, vec![".n"])]),
        (INTS, array("s.n, 1"), "y.v", vec![(0, vec![".n"])]),
        (INTS, array("s.n, j"), "y.v", vec![(0, vec![".n"])]),
        (INTS, array("j, s.n"), "y.v", vec![(0, vec![".n"])]),
        (INTS, array("j, k"), "y.v", vec![(0, vec!["\u{2192}"])]),
        (INTS, "    y = for x in [s.n] {\n        collect x\n    }\n".to_owned(), "y.x", vec![(0, vec![".n"])]),
    ]
}

/// Where the input `to` can be: on each side of the block of a call, or in standard view on the left, where a structure has its inputs.
fn sides_of(to: &str) -> &'static [&'static str] {
    if to == "y.v" { &["left", "standard", "top", "bottom", "right"] } else { &["left", "standard"] }
}

/// Notation 3.2 and 3.3: of the pills of several wires into one input, the first in the text stands nearest it, and each other one steps
/// outward past the one before, on every side of a block, so that each reads whole: none covers another one, a terminal, a constant (the box
/// of the array), the box of a range or a block; so does one alone beside such a box. The frame holds them all, and the drawing is the same
/// each time.
#[test]
fn two_pills_on_one_input_do_not_overlap() {
    let mut wrong = Vec::new();
    for (signature, body, to, points) in pills_that_share_an_input() {
        for &side in sides_of(to) {
            let drawing = drawn_on(side, signature, &body);
            let pills = pills_drawn(&drawing);
            let input = drawing.ports.iter().find(|port| port.input && port.name == to).unwrap_or_else(|| panic!("no {to}\n{body}"));
            for (down, expected) in &points {
                let found: Vec<&str> = before(&pills, (input.x, input.y + down), side).iter().map(|pill| pill.text.as_str()).collect();
                if found.len() != expected.len() || !found.iter().zip(expected).all(|(found, start)| found.starts_with(start)) {
                    wrong.push(format!("{side}: {found:?}, expected {expected:?}\n{body}"));
                }
            }
            let (left, top, across, tall) = drawing.bodies[0].frame;
            for pill in &pills {
                let (x, y, width, height) = pill.area;
                if !(left < x && x + width < left + across && top < y && y + height < top + tall) {
                    wrong.push(format!("{side}: {:?} at {:?} is out of the frame\n{body}", pill.text, pill.area));
                }
                wrong.extend(under_or_over(&drawing, pill).into_iter().map(|met| format!("{side}: {met}\n{body}")));
            }
            if (0..4).any(|_| drawn_on(side, signature, &body) != drawing) {
                wrong.push(format!("{side}: drawn in two ways\n{body}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// Notation 3.2: the pills of several wires into one input step outward past what stands on the input beside it, a constant or pills of its
/// own, and what stands on that input past them; a label is clear of them.
#[test]
fn two_pills_on_one_input_are_clear_of_those_of_the_next_input() {
    let both = |first: &str, second: &str| format!("    #both: y = pair({first}, {second})\n");
    let mut wrong = Vec::new();
    for (signature, body, count) in [
        (INTS, both("[s.n, s.last_index]", "[t.last_index, t.n]"), 4),
        (INTS, both("[s.n, s.last_index]", "[1, 2]"), 2),
        (INTS, both("[1, 2]", "[s.n, s.last_index]"), 2),
        (INTS, both("[s.n]", "[j, s.last_index]"), 2),
        (INTS, format!("    a = s.last_index\n{}", both("[a]", "[1, 2]")), 1),
        (INTS, "    y = for i in 0..s.n, j in t.last_index..9 {\n        collect i\n    }\n".to_owned(), 2),
        (INTS, "    y = for i in s.n..s.last_index, j in t.last_index..t.n {\n        collect i\n    }\n".to_owned(), 4),
        (
            "(s: Limits) -> (z: i32, y: [i32])",
            "    z, y = for i in s.n..s.last_index, carry c = 1 {\n        next c = c\n        collect i\n    }\n".to_owned(),
            2,
        ),
    ] {
        for &side in sides_of(if body.contains("pair") { "y.v" } else { "y.i" }) {
            let drawing = drawn_on(side, signature, &body);
            let pills = pills_drawn(&drawing);
            if pills.len() != count {
                wrong.push(format!("{side}: {} pills, expected {count}\n{body}", pills.len()));
            }
            for pill in &pills {
                wrong.extend(under_or_over(&drawing, pill).into_iter().map(|met| format!("{side}: {met}\n{body}")));
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// Notation 2.7 and 3.3: past the pill nearest the input, the wire has the family of what it shows; between two pills, it is the one that
/// enters the pill nearer the input, the wire of the struct before a field, by which one sees that this pill too reads the struct. No wire is
/// over the pill of another one, whether they carry one value or several, also when it has no pill itself.
#[test]
fn the_wire_between_two_pills_is_the_one_that_enters_the_inner_pill() {
    let mut wrong = Vec::new();
    for (signature, body, to, points) in pills_that_share_an_input() {
        for &side in sides_of(to) {
            let drawing = drawn_on(side, signature, &body);
            let pills = pills_drawn(&drawing);
            wrong.extend(pills.iter().flat_map(|pill| wires_over(&drawing, pill)).map(|over| format!("{side}: {over}\n{body}")));
            let input = drawing.ports.iter().find(|port| port.input && port.name == to).unwrap();
            for (down, _) in &points {
                let end = (input.x, input.y + down);
                // Where the last stretch leaves a pill, on the side of the input, and where it enters it.
                let edges = |pill: &PillDrawn| edges_on(side, pill.area, end);
                // What the wire of the nearest pill goes on to: the box of the array, else the input; a block in standard view has that box in its row.
                let end = input.constant.filter(|_| side != "standard" || to != "y.v").map_or(end, |array| edges_on(side, array, end).1);
                let row = before(&pills, end, side);
                for (place, pill) in row.iter().enumerate() {
                    let field = pill.text.starts_with('.');
                    let toward = place.checked_sub(1).map_or(end, |inner| edges(row[inner]).1);
                    // From this pill to the next one inward: the wire of that one; from the nearest, a number.
                    let (group, base) = match place.checked_sub(1).map(|inner| row[inner]) {
                        Some(inner) => (inner.at.0, if inner.text.starts_with('.') { Base::Struct } else { Base::Number }),
                        None => (pill.at.0, Base::Number),
                    };
                    let from = edges(pill).0;
                    let middle = ((from.0 + toward.0) / 2, (from.1 + toward.1) / 2);
                    let expected = Some((group, crate::size::wire_style(Family { base, dimensions: 0 }, crate::frame_fill(0))));
                    if wire_at(&drawing, middle) != expected {
                        wrong.push(format!(
                            "{side}: {:?}, expected {expected:?} at {middle:?}, inward of {}\n{body}",
                            wire_at(&drawing, middle),
                            pill.text
                        ));
                    }
                    // Outward of the last one, its own wire enters it.
                    let entered = edges(pill).1;
                    let outward = (entered.0 + (entered.0 - from.0).signum(), entered.1 + (entered.1 - from.1).signum());
                    let last = place + 1 == row.len();
                    let own = crate::size::wire_style(
                        Family { base: if field { Base::Struct } else { Base::Number }, dimensions: 0 },
                        crate::frame_fill(0),
                    );
                    if last && !wires_at(&drawing, outward).contains(&(pill.at.0, own)) {
                        wrong.push(format!("{side}: the wire of {} does not enter it\n{body}", pill.text));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// Of the box `area`, on the last stretch of the wires that end at `end`, on the side `side` of a block: where the stretch leaves it, on the side
/// of `end`, and where it enters it.
fn edges_on(side: &str, (left, top, width, height): Area, end: (i64, i64)) -> ((i64, i64), (i64, i64)) {
    match side {
        "top" => ((end.0, top + height), (end.0, top)),
        "bottom" => ((end.0, top), (end.0, top + height)),
        "right" => ((left, end.1), (left + width, end.1)),
        _ => ((left + width, end.1), (left, end.1)),
    }
}

/// #1012, notation 3.3: the wires of the elements of an array written at a terminal end at the outer edge of its box, or at the outermost pill
/// before it, and one piece in the style of the array goes from the box to the terminal: at an argument on each side of a block, at the inputs of a
/// structure, and before the right edge of a frame.
#[test]
fn the_wires_of_an_array_end_at_its_box() {
    const TWO: &str = "(j: i32, m: i32, s: Limits, on: bool) -> (y: [i32])";
    const ROWS: &str = "(j: i32, m: i32, s: Limits, on: bool) -> (y: [[i32]])";
    let chosen = |elements: &str| format!("    y = match on {{\n        true => yield [{elements}]\n        false => yield []\n    }}\n");
    let mut programs = Vec::new();
    for elements in ["j, m", "j, 4, m", "s.n, m", "m, s.n", "s.n, s.last_index"] {
        programs.extend(["left", "top", "bottom", "right"].map(|side| (side, TWO, format!("    y = same([{elements}])\n"))));
        programs.push(("left", TWO, format!("    y = for x in [{elements}] {{\n        collect x\n    }}\n")));
        programs.push(("left", TWO, format!("    y = loop carry c = [{elements}] {{\n        next c = c\n        until true\n    }}\n")));
        programs.push(("left", TWO, chosen(elements)));
        programs.push(("left", TWO, format!("    y = loop {{\n        last [{elements}]\n        until on\n    }}\n")));
        programs.push(("left", ROWS, format!("    y = for i in 0..3 {{\n        collect [{elements}]\n    }}\n")));
    }
    let mut wrong = Vec::new();
    for (side, signature, body) in &programs {
        let drawing = drawn_on(side, signature, body);
        let arrays: Vec<&crate::Port> =
            drawing.ports.iter().filter(|port| port.input && port.constant.is_some() && !port.in_parts.is_empty()).collect();
        let [port] = arrays[..] else {
            wrong.push(format!("{side}: {} arrays\n{body}", arrays.len()));
            continue;
        };
        let (array, end) = (port.constant.unwrap(), (port.x, port.y));
        let wires: Vec<(&Vec<(i64, i64)>, &crate::WireStyle)> = drawing
            .groups
            .iter()
            .flat_map(|group| &group.shapes)
            .filter_map(|shape| match shape {
                Shape::Wire { points, style } => Some((points, style)),
                _ => None,
            })
            .collect();
        for (points, _) in &wires {
            let crosses = |pair: &[(i64, i64)]| {
                let (a, b) = (pair[0], pair[1]);
                overlap(array, (a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs()))
            };
            if points.windows(2).any(crosses) {
                wrong.push(format!("{side}: the wire {points:?} is over the array {array:?}\n{body}"));
            }
        }
        let (leaves, enters) = edges_on(side, array, end);
        // One without a pill and one of the pill nearest the box: both elements when neither has a pill, the nearest pill alone when one has.
        let reach = wires.iter().filter(|(points, _)| points.last() == Some(&enters)).count();
        let expected = if body.contains("s.") { 1 } else { 2 };
        if reach != expected {
            wrong.push(format!("{side}: {reach} wires end at {enters:?}, expected {expected}\n{body}"));
        }
        let goes_on: Vec<&crate::WireStyle> =
            wires.iter().filter(|(points, _)| points.len() == 2 && points[0] == leaves).map(|&(_, style)| style).collect();
        if goes_on != [&port.style] {
            wrong.push(format!("{side}: from the array goes on {goes_on:?}, expected {:?}\n{body}", port.style));
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// The same for a wire whose `via` turns under the box of the array, or past it: it comes to the height of the box outside it, and keeps its
/// waypoint (2.2).
#[test]
fn a_route_that_turns_under_an_array_still_reaches_its_outer_edge() {
    const SAME: &str = "labcraft 1\n\nfn same(v: [i32]) -> (w: [i32]) {\n    w = v\n}\n";
    let mut turned = 0;
    for x in (120..=400).step_by(8) {
        for y in (8..=240).step_by(8) {
            let main = format!(
                "labcraft 1\n\nfn main(j: i32, m: i32) -> (y: [i32]) {{\n    y = same([j, m])\n}}\n\nlayout {{\n    node y at (240, 80)\n    \
                 wire j -> y via ({x}, {y})\n}}\n"
            );
            let drawing = super::drawing_seen(&[("main.lcf", &main), ("same.lcf", SAME)], &[], &ViewState::default());
            let wire = drawing.groups.iter().filter_map(|group| group.wire.as_ref()).find(|wire| wire.value == "j").unwrap();
            let origin = drawing.bodies[0].origin;
            let at = (origin.0 + 100 * x, origin.1 + 100 * y);
            let path = &wire.readers[0].1;
            assert!(path.windows(2).any(|pair| crate::on_segment(pair[0], pair[1], at)), "via {:?}: {path:?}", (x, y));
            let input = drawing.ports.iter().find(|port| port.input && port.name == "y.v").unwrap();
            let (left, ..) = input.constant.unwrap();
            let enters = |pair: &[(i64, i64)]| {
                pair[0].1 == input.y && pair[1].1 == input.y && pair[0].0.min(pair[1].0) < left && pair[0].0.max(pair[1].0) >= left
            };
            assert!(path.windows(2).any(enters), "via {:?}: {path:?} and the box at {left}", (x, y));
            turned += usize::from(at.0 > left);
        }
    }
    assert!(turned > 100, "{turned}");
}

/// Notation 2.7 and commands.md 9.2: an input keeps the pill of the field of each of its wires, in the order of the text, each with its own
/// place, its own value and wire, and what it gives: a bound of a range, an element of an array written there, or all that the input holds.
#[test]
fn an_input_keeps_the_pill_of_each_of_its_wires() {
    use crate::PillOf::{Element, End, Input};
    let walked = |bounds: &str| format!("    a = s.n\n    b = t.last_index\n    y = for i in {bounds} {{\n        collect i\n    }}\n");
    let call = |array: &str| format!("    a = s.n\n    b = t.last_index\n    y = same({array})\n");
    for (body, to, expected) in [
        (walked("a..b"), "y.i", vec![("n", "a", Input), ("last_index", "b", End)]),
        (walked("t.n..a"), "y.i", vec![("n", "t", Input), ("n", "a", End)]),
        (walked("0..b"), "y.i", vec![("last_index", "b", End)]),
        (walked("j..b"), "y.i", vec![("last_index", "b", End)]),
        (walked("b..9"), "y.i", vec![("last_index", "b", Input)]),
        (call("[b, a, t.n]"), "y.v", vec![("last_index", "b", Element), ("n", "a", Element), ("n", "t", Element)]),
        (call("[b]"), "y.v", vec![("last_index", "b", Element)]),
        ("    b = t.last_index\n    y = [s.n, b]\n".to_owned(), "y.1", vec![("last_index", "b", Input)]),
    ] {
        for _ in 0..8 {
            let drawing = drawn_on("left", INTS, &body);
            let input = drawing.ports.iter().find(|port| port.input && port.name == to).unwrap();
            let kept: Vec<_> = input.pills.iter().map(|pill| (pill.path.as_str(), pill.value.as_str(), pill.of)).collect();
            assert_eq!(kept, expected, "{body}");
            let drawn = pills_drawn(&drawing);
            for pill in &input.pills {
                let found = drawn.iter().find(|drawn| drawn.area == pill.area && Some(drawn.at.0) == pill.group);
                let start = pill.path.chars().next().unwrap();
                assert!(found.is_some_and(|found| found.text.starts_with(&format!(".{start}"))), "{pill:?}\n{body}");
            }
        }
    }
}

/// The wires that pass at `point`, by their group and their style, in the order of the shapes.
fn wires_at(drawing: &crate::Drawing, (x, y): (i64, i64)) -> Vec<(usize, crate::WireStyle)> {
    let passes = |pair: &[(i64, i64)]| {
        let (a, b) = (pair[0], pair[1]);
        (a.0.min(b.0)..=a.0.max(b.0)).contains(&x) && (a.1.min(b.1)..=a.1.max(b.1)).contains(&y)
    };
    let of_group = |(index, group): (usize, &crate::Group)| {
        let wires = group.shapes.iter().filter_map(|shape| match shape {
            Shape::Wire { points, style } if points.windows(2).any(passes) => Some((index, *style)),
            _ => None,
        });
        wires.collect::<Vec<_>>()
    };
    drawing.groups.iter().enumerate().flat_map(of_group).collect()
}

/// The wire that one sees at `point`: the last one drawn there.
fn wire_at(drawing: &crate::Drawing, point: (i64, i64)) -> Option<(usize, crate::WireStyle)> {
    wires_at(drawing, point).last().copied()
}

/// Notation 4.2: the tooltip of a terminal that several converted values reach gives the conversion of each, in the order of the text, before
/// the right edge of a structure and at an input, every time.
#[test]
fn a_tooltip_gives_each_conversion_into_its_terminal() {
    let signature = "(v: f64[V], x: f64[mV], z: f64[kV], on: bool) -> (y: [f64[V]])";
    let given = "    y = match on {\n        true => yield [v, x, z]\n        false => yield []\n    }\n";
    let hold = "labcraft 1\n\nfn hold(vs: [f64[V]]) -> (w: [f64[V]]) {\n    w = vs\n}\n";
    let expected = "converted: f64[mV]\u{2192}f64[V]\nconverted: f64[kV]\u{2192}f64[V]";
    for (body, terminal) in [(given, "y: "), ("    y = hold([v, x, z])\n", "vs: ")] {
        for _ in 0..8 {
            let mut files = files_of(signature, body).to_vec();
            files.push(("hold.lcf", hold.to_owned()));
            let drawing = drawing_with(&files.iter().map(|(shown, text)| (*shown, text.as_str())).collect::<Vec<_>>());
            let converted: Vec<&str> = drawing.hints.iter().map(|hint| hint.text.as_str()).filter(|text| text.contains("converted")).collect();
            assert!(matches!(converted[..], [one] if one.starts_with(terminal) && one.ends_with(&format!("\n{expected}"))), "{converted:?}\n{body}");
        }
    }
}

/// Notation 2.1, 2.7 and 3.3: a pill before the right edge of a structure stands in room of its own, inside the frame, clear of the blocks,
/// of the names of the terminals and of the other pills, also where its wire comes straight from the left edge and where two fields go into
/// one terminal; past the pill nearest the terminal, a stub of the family of its field goes up to it, and past another one, the wire of the
/// struct goes on to the next pill, whether the two fields are of one value or of two.
#[test]
fn a_pill_before_the_right_edge_covers_nothing() {
    let chosen = |first: &str, second: &str| format!("    y = match on {{\n        true => yield {first}\n        false => yield {second}\n    }}\n");
    let limits = "(s: Limits, on: bool) -> (y: f64)";
    let beside_a_block = "    y, z = match on {\n        true => {\n            t = core.abs(1.0)\n            yield (s.inner.low, t)\n        }\n        \
                          false => yield (0.0, 0.0)\n    }\n";
    let looped = "    y, z = loop {\n        t = core.abs(1.0)\n        last t\n        last s.inner.low\n        until s.on\n    }\n";
    let nested = "    y = loop {\n        w = match on {\n            true => yield s.inner.low\n            false => yield 0.0\n        }\n        \
                  last w\n        until s.on\n    }\n";
    let mut wrong = Vec::new();
    let two = "(s: Limits, t: Limits, on: bool) -> (y: [f64])";
    for (signature, body, count, stub) in [
        (limits, chosen("s.inner.low", "0.0"), 1, true),
        ("(s: Limits, on: bool) -> (y: f64, z: f64)", beside_a_block.to_owned(), 1, true),
        ("(s: Limits) -> (y: f64, z: f64)", looped.to_owned(), 2, true),
        (limits, nested.to_owned(), 2, true),
        ("(s: Limits, v: f64[V], on: bool) -> (y: f64[V])", chosen("v", "s.mv"), 1, true),
        ("(x: f64[mV], v: f64[V], on: bool) -> (y: f64[V])", chosen("v", "x"), 1, false),
        (two, chosen("[s.low, s.inner.high]", "[]"), 2, true),
        (two, chosen("[s.low, t.low]", "[]"), 2, true),
        ("(s: Limits, v: f64, on: bool) -> (y: [f64])", chosen("[s.low, v]", "[]"), 1, true),
        ("(s: Limits, v: f64, on: bool) -> (y: [f64])", chosen("[v, s.low]", "[]"), 1, true),
        (two, chosen("[s.low, t.low, s.inner.high]", "[]"), 3, true),
    ] {
        let files = files_of(signature, &body);
        let drawing = drawing_with(&files.each_ref().map(|(shown, text)| (*shown, text.as_str())));
        let names = drawing.groups.iter().filter(|group| group.terminals.is_some()).flat_map(|group| &group.shapes);
        let names: Vec<Area> = names
            .filter_map(|shape| match shape {
                Shape::Text { x, y, size, width, .. } => Some((*x, *y - i64::from(*size), *width, i64::from(*size))),
                _ => None,
            })
            .collect();
        let mut found: Vec<Area> = Vec::new();
        let drawn = pills_drawn(&drawing);
        let inside = |pill: &&PillDrawn| drawing.groups[pill.at.0].wire.as_ref().is_some_and(|wire| wire.body > 0);
        for pill in drawn.iter().filter(inside) {
            let group = &drawing.groups[pill.at.0];
            let (area, middle) = (pill.area, pill.area.1 + pill.area.3 / 2);
            let of = group.wire.as_ref().unwrap().body;
            let (left, top, across, down) = drawing.bodies[of].frame;
            if !(left < area.0 && area.0 + area.2 < left + across && top < area.1 && area.1 + area.3 < top + down) {
                wrong.push(format!("{area:?} is out of its frame\n{body}"));
            }
            let blocks = drawing.placed.iter().filter(|placed| placed.body == of);
            let blocks = blocks.map(|placed| (placed.x, placed.y, placed.width, placed.height));
            for other in blocks.chain(names.iter().copied()).chain(found.iter().copied()) {
                if overlap(area, other) {
                    wrong.push(format!("{area:?} covers {other:?}\n{body}"));
                }
            }
            found.push(area);
            wrong.extend(wires_over(&drawing, pill).into_iter().map(|over| format!("{over}\n{body}")));
            // Its wire goes on to the terminal inside of a square, 8 before the edge, or to the edge: that of an `until`, or of an
            // arm (notation 5).
            let ends = |port: &&crate::Port| [left + across, left + across - 800].map(|x| (x, middle)).contains(&(port.x, port.y));
            let terminal = drawing.ports.iter().find(|port| port.frame && port.input && ends(port));
            let Some(terminal) = terminal else {
                wrong.push(format!("{area:?} is before no terminal\n{body}"));
                continue;
            };
            // Where its wire goes on to: the next pill on its row toward the terminal, else the terminal, which a value of its family reaches,
            // an element of it for an array.
            let row = drawn.iter().filter(|other| other.area.1 == area.1 && drawing.groups[other.at.0].wire.as_ref().unwrap().body == of);
            let next = row.filter(|other| other.area.0 > area.0).map(|other| other.area.0 + other.area.2).min();
            let core = terminal.style.ground;
            // The box of an array stands before its terminal.
            let last = terminal.constant.map_or(terminal.x, |(left, ..)| left);
            let (base, end) = next.map_or((Base::Number, last), |next| (Base::Struct, next));
            let styles = [crate::size::wire_style(Family { base, dimensions: 0 }, core), terminal.style];
            let goes_on = |group: &crate::Group| {
                group.shapes.iter().any(|shape| {
                    matches!(shape, Shape::Wire { points, style } if points.first() == Some(&(area.0 + area.2, middle))
                        && points.last() == Some(&(end, middle)) && styles.contains(style))
                })
            };
            if stub && !drawing.groups.iter().any(goes_on) {
                wrong.push(format!("no wire goes from {area:?} on to {end}\n{body}"));
            }
        }
        if found.len() != count {
            wrong.push(format!("{} pills, expected {count}\n{body}", found.len()));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// No pill where a line says nothing of the value: a second name alone, of an error too, into a node, an output or the right edge of a
/// structure, and an order wire, which carries no value.
#[test]
fn what_shows_no_pill() {
    let in_an_arm = |lines: &str| format!("    y = match on {{\n        true => {{\n{lines}        }}\n        false => yield 0.0\n    }}\n");
    let one = "(x: f64, on: bool) -> (y: f64)";
    for (signature, body) in [
        ("(x: f64) -> (y: f64)", "    m = x\n    y = core.abs(m)\n".to_owned()),
        ("(e: error) -> (err: error)", "    e1 = e\n    err = e1\n".to_owned()),
        ("(s: Limits, x: f64) -> (y: f64)", "    m = s.low\n    y = core.abs(x, after: m)\n".to_owned()),
        (one, in_an_arm("            yield x\n")),
        (one, in_an_arm("            m = x\n            yield m\n")),
        (one, "    m = x\n".to_owned() + &in_an_arm("            yield m\n")),
        (one, "    y = loop {\n        m = x\n        last m\n        until on\n    }\n".to_owned()),
        (one, "    y = loop {\n        m = on\n        last x\n        until m\n    }\n".to_owned()),
        ("(xs: [f64]) -> (y: [f64])", "    y = for x in xs {\n        m = x\n        collect m\n    }\n".to_owned()),
    ] {
        assert_eq!(pills(signature, &body), Vec::<String>::new(), "{body}");
    }
}

/// A chain of second names, as long as the file, is followed one link at a time: its last name has the pill of its first line.
#[test]
fn a_long_chain_of_second_names_keeps_its_field() {
    let links = 5_000;
    let lines: String = (1..links).map(|at| format!("    a{at} = a{}\n", at - 1)).collect();
    let body = format!("    a0 = s.low\n{lines}    y = core.abs(a{})\n", links - 1);
    assert_eq!(pills("(s: Limits) -> (y: f64)", &body), ["y.x .low"]);
}

/// #1078, notation 3.3: a wire whose `via` turns among the pills before its end, or past them, still enters its pill from outside, and keeps its
/// waypoint (2.2). The first point is that of the issue. A wire without a pill beside another that has one enters that one so.
#[test]
fn a_route_that_turns_among_the_pills_still_reaches_its_pill() {
    const ENDS: &str = "labcraft 1\n\ntype Ends = struct { n: i32, k: i32 }\n";
    const SAME: &str = "labcraft 1\n\nfn same(v: [i32]) -> (w: [i32]) {\n    w = v\n}\n";
    let programs = [
        ("fn main(s: Ends, t: Ends) -> (y: [i32]) {\n    y = for i in s.n..t.k {\n        collect i\n    }\n}", "t", "node y at (240, 80)"),
        ("fn main(s: Ends, t: Ends) -> (y: i32) {\n    y = core.add(s.n, t.k)\n}", "t", "node y at (240, 80)"),
        ("fn main(j: i32, t: Ends) -> (y: i32) {\n    y = t.k\n}", "t", "frame size (400, 400)"),
        ("fn main(j: i32, t: Ends) -> (y: [i32]) {\n    y = same([j, t.k])\n}", "j", "node y at (240, 80)"),
    ];
    let mut turned = 0;
    for (function, value, place) in programs {
        let uses = if function.contains("core.") { "use core\n\n" } else { "" };
        let draw = |entry: &str| {
            let main = format!("labcraft 1\n\n{uses}{function}\n\nlayout {{\n    {place}\n{entry}}}\n");
            super::drawing_seen(&[("main.lcf", &main), ("Ends.lct", ENDS), ("same.lcf", SAME)], &[], &ViewState::default())
        };
        let mut points = vec![(192, 300)];
        for x in (120..=400).step_by(8) {
            points.extend((8..=240).step_by(8).map(|y| (x, y)));
        }
        for (x, y) in points {
            let drawing = draw(&format!("    wire {value} -> y via ({x}, {y})\n"));
            let wire = drawing.groups.iter().filter_map(|group| group.wire.as_ref()).find(|wire| wire.value == value).unwrap();
            assert!(wire.via, "{function} {:?}", wire.entries);
            let origin = drawing.bodies[0].origin;
            let at = (origin.0 + 100 * x, origin.1 + 100 * y);
            let path = &wire.readers[0].1;
            assert!(path.windows(2).any(|pair| crate::on_segment(pair[0], pair[1], at)), "{function} via {:?}: {path:?}", (x, y));
            let pills = pills_drawn(&drawing);
            let pill = pills.iter().find(|pill| pill.text == ".k" && drawing.groups[pill.at.0].wire.as_ref().is_some_and(|wire| wire.value == "t"));
            let (left, top, _, height) = pill.unwrap().area;
            let enters = |pair: &[(i64, i64)]| {
                let level = top + height / 2;
                pair[0].1 == level && pair[1].1 == level && pair[0].0.min(pair[1].0) < left && pair[0].0.max(pair[1].0) >= left
            };
            assert!(path.windows(2).any(enters), "{function} via {:?}: {path:?} and the pill at {left}, {top}", (x, y));
            turned += usize::from(at.0 > left);
        }
    }
    assert!(turned > 100, "{turned}");
}

/// The same for two wires of one value whose waypoints are among the pills of both, one of which can start on the other (2.4): every waypoint is on
/// the wire, and each wire enters its own pill from outside.
#[test]
fn a_branch_among_the_pills_still_reaches_its_pill() {
    const ENDS: &str = "labcraft 1\n\ntype Ends = struct { n: i32, k: i32 }\n";
    let mut branches = 0;
    for x in (184..=240).step_by(8) {
        for (first, second) in (40..=320).step_by(40).flat_map(|first| (40..=320).step_by(40).map(move |second| (first, second))) {
            let main = format!(
                "labcraft 1\n\nuse core\n\nfn main(t: Ends) -> (y: i32, z: i32) {{\n    y = core.abs(t.k)\n    z = core.abs(t.n)\n}}\n\n\
                 layout {{\n    node y at (240, 80)\n    node z at (240, 240)\n    wire t -> y via ({x}, {first})\n    wire t -> z via ({x}, {second})\n}}\n"
            );
            let drawing = super::drawing_seen(&[("main.lcf", &main), ("Ends.lct", ENDS)], &[], &ViewState::default());
            let wire = drawing.groups.iter().filter_map(|group| group.wire.as_ref()).find(|wire| wire.value == "t").unwrap();
            let paths: Vec<_> = wire.readers.iter().map(|(_, path)| path.windows(2).map(|pair| (pair[0], pair[1])).collect::<Vec<_>>()).collect();
            let origin = drawing.bodies[0].origin;
            for y in [first, second] {
                let at = (origin.0 + 100 * x, origin.1 + 100 * y);
                assert!(paths.iter().flatten().any(|&(a, b)| crate::on_segment(a, b, at)), "{at:?} for {x}, {first} and {second}: {paths:?}");
            }
            let pills = pills_drawn(&drawing);
            assert_eq!(pills.len(), 2);
            for pill in pills {
                let (left, top, _, height) = pill.area;
                let level = top + height / 2;
                let enters = |&(a, b): &((i64, i64), (i64, i64))| a.1 == level && b.1 == level && a.0 < left && left <= b.0;
                assert!(paths.iter().flatten().any(enters), "{} for {x}, {first} and {second}: {paths:?}", pill.text);
            }
            branches += usize::from(wire.via && paths.len() == 2);
        }
    }
    assert!(branches > 0);
}
