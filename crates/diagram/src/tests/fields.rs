//! A field of a struct (notation 2.7, "A field of a struct"; 3.3; acceptance-0.8.0.md, scenario 7). The struct is the
//! `Step` of `examples/Step.lct`. What is expected is worked out by hand: its fields in the order of its declaration, the
//! three `f64[V]` that an input of `f64[V]` takes and the two texts that it does not (spec 3.3), and past the pill of
//! `.high`, the wire of a number, its family and its colour (notation 4.1, 4.3), up to its terminal.

use super::{checked, index_of};
use crate::graph::{Base, Family};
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
    assert_eq!(input.field, "high");
    assert!(input.pill.is_some_and(|(x, _, width, _)| x + width < input.x), "{:?} at {}", input.pill, input.x);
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
        let (x, y, width, _) = input.pill.unwrap();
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
