//! The catalog of quick insertion, on entries as `functions.list` gives them (commands.md 6.1) and the filter of notation
//! 2.6. The inputs and outputs of each entry are written by hand from its signature (spec A.1) as commands.md 6.1 says;
//! each expected list is worked out by hand from the rule of fit (spec 3.3, 3.4).

use labcraft_types::{FitKey, MAX_NESTING, NumberKind, Unit, parse_unit};
use serde_json::{Value, json};

use super::*;

fn listed(library: &str, name: &str, kind: &str, signature: &str, typed: Value) -> Listed {
    Listed {
        name: name.to_owned(),
        library: library.to_owned(),
        kind: kind.to_owned(),
        signature: signature.to_owned(),
        file: None,
        // A fixture that does not read fails here, never as an entry without inputs.
        typed: serde_json::from_value(typed).unwrap(),
    }
}

fn volts_fit() -> Value {
    json!({ "number": "f64", "unit": "V" })
}

fn error_input() -> Value {
    json!({ "name": "err", "type": "error", "fit": { "base": "error" } })
}

fn error_output() -> Value {
    json!({ "name": "err", "type": "error", "fit": { "base": "error" } })
}

fn numbers(variable: &str) -> Value {
    json!({ "variable": variable, "bound": "Number" })
}

fn catalog() -> Catalog {
    Catalog::new(&[
        listed(
            "core",
            "core.add",
            "function",
            "fn core.add<T: Number>(a: T, b: T) -> (result: T)",
            json!({
                "inputs": [
                    { "name": "a", "type": "T", "fit": numbers("T"), "required": true },
                    { "name": "b", "type": "T", "fit": numbers("T"), "required": true },
                ],
                "outputs": [{ "name": "result", "type": "T", "fit": numbers("T") }],
            }),
        ),
        listed(
            "core",
            "core.lt",
            "function",
            "fn core.lt<T: Number>(a: T, b: T) -> (result: bool)",
            json!({
                "inputs": [
                    { "name": "a", "type": "T", "fit": numbers("T"), "required": true },
                    { "name": "b", "type": "T", "fit": numbers("T"), "required": true },
                ],
                "outputs": [{ "name": "result", "type": "bool", "fit": { "base": "bool" } }],
            }),
        ),
        listed(
            "core",
            "core.mul",
            "function",
            "fn core.mul<A: Number, B: Number>(a: A, b: B) -> (result: A·B)",
            json!({
                "inputs": [
                    { "name": "a", "type": "A", "fit": numbers("A"), "required": true },
                    { "name": "b", "type": "B", "fit": numbers("B"), "required": true },
                ],
                "outputs": [{ "name": "result", "type": "A·B", "fit": { "numbers": ["A", "B"] } }],
            }),
        ),
        listed(
            "core",
            "core.select",
            "function",
            "fn core.select<T>(condition: bool, if_true: T, if_false: T) -> (result: T)",
            json!({
                "inputs": [
                    { "name": "condition", "type": "bool", "fit": { "base": "bool" }, "required": true },
                    { "name": "if_true", "type": "T", "fit": { "variable": "T" }, "required": true },
                    { "name": "if_false", "type": "T", "fit": { "variable": "T" }, "required": true },
                ],
                "outputs": [{ "name": "result", "type": "T", "fit": { "variable": "T" } }],
            }),
        ),
        listed(
            "core",
            "core.with_unit",
            "function",
            "fn core.with_unit(x: f64, unit: kind unit) -> (result: f64[unit])",
            json!({
                "inputs": [
                    { "name": "x", "type": "f64", "fit": { "number": "f64" }, "required": true },
                    { "name": "unit", "type": "kind unit", "required": true, "literal": true },
                ],
                "outputs": [{ "name": "result", "type": "f64[unit]", "fit": { "numbers": ["unit"] } }],
            }),
        ),
        listed(
            "string",
            "string.format",
            "function",
            "fn string.format(template: string, …) -> (text: string)",
            json!({
                "inputs": [{ "name": "template", "type": "string", "required": true, "literal": true }],
                "outputs": [{ "name": "text", "type": "string", "fit": { "base": "string" } }],
            }),
        ),
        listed(
            "time",
            "time.now",
            "function",
            "fn time.now(err: error = none) -> (timestamp: timestamp, err: error)",
            json!({
                "inputs": [error_input()],
                "outputs": [{ "name": "timestamp", "type": "timestamp", "fit": { "base": "timestamp" } }, error_output()],
            }),
        ),
        listed(
            "time",
            "time.wait",
            "function",
            "fn time.wait(duration: duration, err: error = none) -> (err: error)",
            json!({
                "inputs": [{ "name": "duration", "type": "duration", "fit": { "base": "duration" }, "required": true }, error_input()],
                "outputs": [error_output()],
            }),
        ),
        listed(
            "visa",
            "visa.open",
            "function",
            "fn visa.open(resource: string, timeout: duration = 2 s, err: error = none) -> (session: visa.Session, err: error)",
            json!({
                "inputs": [
                    { "name": "resource", "type": "string", "fit": { "base": "string" }, "required": true },
                    { "name": "timeout", "type": "duration", "fit": { "base": "duration" } },
                    error_input(),
                ],
                "outputs": [{ "name": "session", "type": "visa.Session", "fit": { "shape": "visa.Session" } }, error_output()],
            }),
        ),
        listed("visa", "visa.Session", "type", "type visa.Session = opaque", json!({})),
        listed(
            "psu",
            "psu.Session",
            "type",
            "type psu.Session = visa.Session",
            json!({ "is": { "type": "visa.Session", "fit": { "shape": "visa.Session" } } }),
        ),
        // The engine follows the alias: the fit of a `psu.Session` is that of a `visa.Session`.
        listed(
            "psu",
            "psu.set_voltage",
            "function",
            "fn psu.set_voltage(source: psu.Session, voltage: f64[V], err: error = none) -> (source: psu.Session, err: error)",
            json!({
                "inputs": [
                    { "name": "source", "type": "psu.Session", "fit": { "shape": "visa.Session" }, "required": true },
                    { "name": "voltage", "type": "f64[V]", "fit": volts_fit(), "required": true },
                    error_input(),
                ],
                "outputs": [{ "name": "source", "type": "psu.Session", "fit": { "shape": "visa.Session" } }, error_output()],
            }),
        ),
        listed(
            "",
            "Step",
            "type",
            "type Step = struct { name: string, route: string, voltage: f64[V], low: f64[V], high: f64[V] }",
            json!({
                "fields": [
                    { "name": "name", "type": "string", "fit": { "base": "string" } },
                    { "name": "route", "type": "string", "fit": { "base": "string" } },
                    { "name": "voltage", "type": "f64[V]", "fit": volts_fit() },
                    { "name": "low", "type": "f64[V]", "fit": volts_fit() },
                    { "name": "high", "type": "f64[V]", "fit": volts_fit() },
                ],
            }),
        ),
        listed(
            "",
            "Reading",
            "type",
            "type Reading = enum { Value(f64[V]), Missing }",
            json!({ "variants": [{ "name": "Value", "values": [{ "type": "f64[V]", "fit": volts_fit() }] }, { "name": "Missing" }] }),
        ),
        listed(
            "",
            "settle",
            "function",
            "fn settle(dmm: visa.Session, target: f64[V], tolerance: f64[V], period: duration, timeout: duration, err: error = none) -> (value: f64[V], err: error)",
            json!({
                "inputs": [
                    { "name": "dmm", "type": "visa.Session", "fit": { "shape": "visa.Session" }, "required": true },
                    { "name": "target", "type": "f64[V]", "fit": volts_fit(), "required": true },
                    { "name": "tolerance", "type": "f64[V]", "fit": volts_fit(), "required": true },
                    { "name": "period", "type": "duration", "fit": { "base": "duration" }, "required": true },
                    { "name": "timeout", "type": "duration", "fit": { "base": "duration" }, "required": true },
                    error_input(),
                ],
                "outputs": [{ "name": "value", "type": "f64[V]", "fit": volts_fit() }, error_output()],
            }),
        ),
    ])
}

fn volts() -> FitKey {
    FitKey::Number(NumberKind::F64, parse_unit("V", MAX_NESTING).unwrap_or(Unit::ONE))
}

fn calls(catalog: &Catalog, rows: &[Row]) -> Vec<String> {
    rows.iter()
        .map(|row| match row {
            Row::Typed(text) => format!("constant {text}"),
            Row::Entry(index) => catalog.entries.get(*index).map(|entry| entry.call.clone()).unwrap_or_default(),
            Row::Structure(kind) => kind.keyword().to_owned(),
        })
        .collect()
}

#[test]
fn the_entries_read_with_their_types() {
    let catalog = catalog();
    let open = catalog.entry("visa.open").map(|entry| entry.inputs.clone()).unwrap_or_default();
    assert_eq!(
        open.iter().map(|input| (input.name.as_str(), input.required)).collect::<Vec<_>>(),
        [("resource", true), ("timeout", false), ("err", false)]
    );
    assert_eq!(open.first().map(|input| &input.ty), Some(&SlotTy::Key(FitKey::String)));
    // The template of `string.format` and a `kind` take no wire (spec 5.4, A.1).
    let format = catalog.entry("string.format").map(|entry| entry.inputs.clone()).unwrap_or_default();
    assert_eq!(format.iter().map(|input| &input.ty).collect::<Vec<_>>(), [&SlotTy::Literal]);
    let with_unit = catalog.entry("core.with_unit").map(|entry| entry.inputs.clone()).unwrap_or_default();
    assert_eq!(with_unit.get(1).map(|input| &input.ty), Some(&SlotTy::Literal));
    // An alias is followed: a `psu.Session` is a `visa.Session`.
    let source = catalog.entry("psu.set_voltage").and_then(|entry| entry.inputs.first().cloned()).map(|input| input.ty);
    assert_eq!(source, Some(SlotTy::Named("visa.Session".to_owned())));
    // A struct is a construction, a variant with values one too, a variant without values a constant.
    assert_eq!(catalog.entry("Step").map(|entry| (entry.kind, entry.inputs.len())), Some((EntryKind::Struct, 5)));
    assert_eq!(catalog.entry("Reading.Value").map(|entry| entry.kind), Some(EntryKind::Variant));
    assert_eq!(catalog.entry("Reading.Missing").map(|entry| entry.kind), Some(EntryKind::Constant));
}

#[test]
fn a_wire_of_volts_from_an_output_lists_what_takes_it() {
    let catalog = catalog();
    let wanted = Wanted { from_output: true, key: Some(volts()), text: "f64[V]".to_owned(), family: "Number/0".to_owned() };
    let rows = catalog.rows("", Some(&wanted), &[]);
    // First the entries whose first required input takes it, then the others, each in the alphabet.
    assert_eq!(calls(&catalog, &rows), ["Reading.Value", "core.add", "core.lt", "core.mul", "Step", "core.select", "psu.set_voltage", "settle"]);
}

#[test]
fn a_wire_drawn_back_from_an_input_lists_what_gives_it() {
    let catalog = catalog();
    let wanted = Wanted { from_output: false, key: Some(FitKey::Bool), text: "bool".to_owned(), family: "Bool/0".to_owned() };
    assert_eq!(calls(&catalog, &catalog.rows("", Some(&wanted), &[])), ["core.lt", "core.select"]);
    // Text that reads as a constant comes first when the input takes it.
    assert_eq!(calls(&catalog, &catalog.rows("true", Some(&wanted), &[])).first().map(String::as_str), Some("constant true"));
    assert!(catalog.rows("240 V", Some(&wanted), &[]).iter().all(|row| !matches!(row, Row::Typed(_))));
    let volts = Wanted { from_output: false, key: Some(volts()), text: "f64[V]".to_owned(), family: "Number/0".to_owned() };
    assert_eq!(catalog.rows("240 V", Some(&volts), &[]).first(), Some(&Row::Typed("240 V".to_owned())));
}

/// Spec 3.4 (#228): a hexadecimal or binary integer is a constant like any other, with a unit or without one.
#[test]
fn a_based_integer_is_a_constant() {
    assert_eq!(constant_type("0x00FF"), Some(SlotTy::Key(FitKey::Number(NumberKind::I32, Unit::ONE))));
    assert_eq!(constant_type("-0b1010_0001"), Some(SlotTy::Key(FitKey::Number(NumberKind::I32, Unit::ONE))));
    assert_eq!(constant_type("0xFF V"), constant_type("255 V"));
    for not_one in ["0x", "0x_1", "0X10", "0b102", "0xFF parsecs of nothing"] {
        assert_ne!(constant_type(not_one), constant_type("255"), "{not_one}");
    }
}

#[test]
fn a_session_goes_to_the_session_of_another_name() {
    let catalog = catalog();
    let wanted = Wanted { from_output: true, key: Some(FitKey::Shape(7)), text: "visa.Session".to_owned(), family: "Session/0".to_owned() };
    assert_eq!(calls(&catalog, &catalog.rows("", Some(&wanted), &[])), ["psu.set_voltage", "settle", "core.select"]);
}

#[test]
fn the_search_then_what_was_inserted_last_then_the_alphabet() {
    let catalog = catalog();
    let recent = vec!["time.wait".to_owned()];
    let all = calls(&catalog, &catalog.rows("", None, &recent));
    assert_eq!(all.first().map(String::as_str), Some("time.wait"));
    assert_eq!(all.get(1).map(String::as_str), Some("Reading.Missing"));
    // A query keeps what matches, the best match first.
    assert_eq!(calls(&catalog, &catalog.rows("now", None, &recent)), ["time.now"]);
    assert_eq!(calls(&catalog, &catalog.rows("240 V", None, &[])).first().map(String::as_str), Some("constant 240 V"));
}

#[test]
fn a_node_goes_into_a_wire_when_it_takes_and_gives_its_value() {
    let catalog = catalog();
    let wanted = Wanted { from_output: true, key: Some(volts()), text: "f64[V]".to_owned(), family: "Number/0".to_owned() };
    let into = |call: &str| catalog.entry(call).is_some_and(|entry| catalog.goes_into(entry, &wanted));
    assert!(into("core.add") && into("settle") && into("core.select"));
    assert!(!into("core.lt") && !into("time.now") && !into("Reading.Missing"));
}

#[test]
fn a_variadic_function_goes_into_a_wire_of_its_values() {
    let parts = json!({ "name": "parts", "type": "string", "fit": { "base": "string" }, "variadic": true });
    let catalog = Catalog::new(&[listed(
        "string",
        "string.concat",
        "function",
        "fn string.concat(parts: string...) -> (result: string)",
        json!({
            "inputs": [parts],
            "outputs": [{ "name": "result", "type": "string", "fit": { "base": "string" } }],
        }),
    )]);
    let into = |key: FitKey, text: &str, family: &str| {
        let wanted = Wanted { from_output: true, key: Some(key), text: text.to_owned(), family: family.to_owned() };
        catalog.entry("string.concat").is_some_and(|entry| catalog.goes_into(entry, &wanted))
    };
    assert!(into(FitKey::String, "string", "String/0"));
    assert!(!into(FitKey::Bool, "bool", "Bool/0"));
}

#[test]
fn recent_insertions_are_kept_once_the_last_first() {
    let mut recent = Vec::new();
    for call in ["a", "b", "a"] {
        remember(&mut recent, call);
    }
    assert_eq!(recent, ["a", "b"]);
    for index in 0..40 {
        remember(&mut recent, &index.to_string());
    }
    assert_eq!(recent.len(), RECENT);
}

#[test]
fn a_function_input_takes_no_wire_of_a_value() {
    let catalog = Catalog::new(&[listed(
        "",
        "sweep",
        "function",
        "fn sweep(measure: fn(f64) -> (f64), limit: f64[V], unit: string = \")>\") -> (ok: bool)",
        json!({
            "inputs": [
                { "name": "measure", "type": "fn(f64) -> (f64)", "fit": { "shape": "fn(f64) -> (f64)" }, "required": true },
                { "name": "limit", "type": "f64[V]", "fit": volts_fit(), "required": true },
                { "name": "unit", "type": "string", "fit": { "base": "string" } },
            ],
            "outputs": [{ "name": "ok", "type": "bool", "fit": { "base": "bool" } }],
        }),
    )]);
    let inputs = catalog.entry("sweep").map(|entry| entry.inputs.clone()).unwrap_or_default();
    assert_eq!(inputs.iter().map(|input| input.name.as_str()).collect::<Vec<_>>(), ["measure", "limit", "unit"]);
    assert_eq!(inputs.get(1).map(|input| &input.ty), Some(&SlotTy::Key(volts())));
    // A function takes no wire of volts: `sweep` is listed for its `limit`, the second input, not for `measure`.
    let wanted = Wanted { from_output: true, key: Some(volts()), text: "f64[V]".to_owned(), family: "Number/0".to_owned() };
    assert_eq!(catalog.entry("sweep").and_then(|entry| catalog.fits(entry, &wanted)), Some(1));
}

/// An input typed by an alias of a number has the fit of that number, as the engine follows it (commands.md 6.1): a wire
/// of `f64[V]` goes to an input of `Volts = f64[mV]` by a conversion that the wire shows (spec 3.3), so the list offers it,
/// as `wire.connect` takes it; a wire of `f64[A]`, of another dimension, does not.
#[test]
fn an_input_of_an_alias_of_a_number_takes_a_wire_of_that_dimension() {
    let catalog = Catalog::new(&[
        listed("", "Volts", "type", "type Volts = f64[mV]", json!({ "is": { "type": "f64[mV]", "fit": { "number": "f64", "unit": "mV" } } })),
        listed(
            "",
            "trim",
            "function",
            "fn trim(level: Volts) -> (ok: bool)",
            json!({
                "inputs": [{ "name": "level", "type": "Volts", "fit": { "number": "f64", "unit": "mV" }, "required": true }],
                "outputs": [{ "name": "ok", "type": "bool", "fit": { "base": "bool" } }],
            }),
        ),
    ]);
    let volts = Wanted { from_output: true, key: Some(volts()), text: "f64[V]".to_owned(), family: "Number/0".to_owned() };
    assert_eq!(calls(&catalog, &catalog.rows("", Some(&volts), &[])), ["trim"]);
    let amperes = FitKey::Number(NumberKind::F64, parse_unit("A", MAX_NESTING).unwrap_or(Unit::ONE));
    let amperes = Wanted { from_output: true, key: Some(amperes), text: "f64[A]".to_owned(), family: "Number/0".to_owned() };
    assert!(catalog.rows("", Some(&amperes), &[]).is_empty());
}

/// #879: an input or an output of a generic type takes a wire of any type of that form (spec 3.5), and of no other. The
/// signatures are those of appendix A.5; `drain` is a function of the project whose input is a queue of amperes.
#[test]
fn a_wire_of_a_queue_or_of_a_notifier_lists_what_takes_it() {
    let shape = |name: &str| json!({ "name": name, "type": format!("{name}<T>"), "fit": { "shape": format!("{name}<T>"), "variables": ["T"] } });
    let value = || json!({ "name": "value", "type": "T", "fit": { "variable": "T" } });
    let required = |mut slot: Value| {
        slot["required"] = json!(true);
        slot
    };
    let function = |library: &str, name: &str, inputs: Vec<Value>, outputs: Vec<Value>| {
        listed(library, name, "function", "", json!({ "inputs": inputs, "outputs": outputs }))
    };
    let capacity = json!({ "name": "capacity", "type": "i32", "fit": { "number": "i32" }, "required": true });
    let amperes = json!({ "name": "currents", "type": "queue<f64[A]>", "fit": { "shape": "queue<f64[A]>" }, "required": true });
    let catalog = Catalog::new(&[
        function("queue", "queue.new", vec![capacity, error_input()], vec![shape("queue"), error_output()]),
        function("queue", "queue.enqueue", vec![required(shape("queue")), required(value()), error_input()], vec![error_output()]),
        function("queue", "queue.dequeue", vec![required(shape("queue")), error_input()], vec![value(), error_output()]),
        function("queue", "queue.close", vec![required(shape("queue")), error_input()], vec![error_output()]),
        function(
            "notifier",
            "notifier.new",
            vec![required(json!({ "name": "initial", "type": "T", "fit": { "variable": "T" } }))],
            vec![shape("notifier")],
        ),
        function("notifier", "notifier.send", vec![required(shape("notifier")), required(value()), error_input()], vec![error_output()]),
        function("notifier", "notifier.latest", vec![required(shape("notifier"))], vec![value()]),
        function("", "drain", vec![amperes], vec![error_output()]),
    ]);
    let wire =
        |from_output: bool, text: &str| Wanted { from_output, key: Some(FitKey::Shape(7)), text: text.to_owned(), family: "Queue/0".to_owned() };
    // What a row takes the wire at, or gives it from: the first input or output that has the type.
    let at = |call: &str, wanted: &Wanted| catalog.entry(call).and_then(|entry| catalog.fits(entry, wanted));
    let currents = wire(true, "queue<f64[A]>");
    // Those whose first required input takes it, then `notifier.send` by its `value`, which any wire goes to.
    assert_eq!(
        calls(&catalog, &catalog.rows("", Some(&currents), &[])),
        ["drain", "notifier.new", "queue.close", "queue.dequeue", "queue.enqueue", "notifier.send"]
    );
    assert_eq!((at("queue.enqueue", &currents), at("notifier.send", &currents)), (Some(0), Some(1)));
    let stop = wire(true, "notifier<bool>");
    assert_eq!(calls(&catalog, &catalog.rows("", Some(&stop), &[])), ["notifier.latest", "notifier.new", "notifier.send", "queue.enqueue"]);
    assert_eq!((at("notifier.send", &stop), at("queue.enqueue", &stop)), (Some(0), Some(1)));
    let counts = wire(true, "queue<i32>");
    assert_eq!((at("notifier.latest", &counts), at("drain", &counts), at("queue.close", &counts)), (None, None, Some(0)));
    // Drawn back from the input of `drain`: what makes a queue, and what gives a value of any type.
    let back = wire(false, "queue<f64[A]>");
    assert_eq!(calls(&catalog, &catalog.rows("", Some(&back), &[])), ["notifier.latest", "queue.dequeue", "queue.new"]);
}

/// Spec 3.5 (#229): `Bits` takes `bool` and the integers without a unit, `Integer` the integers alone, never a real number
/// nor an integer with a unit.
#[test]
fn bits_and_integers_take_what_their_bound_holds() {
    let bounded = |name: &str, bound: &str| {
        let fit = json!({ "variable": "T", "bound": bound });
        listed(
            "core",
            name,
            "function",
            "",
            json!({
                "inputs": [{ "name": "a", "type": "T", "fit": fit, "required": true }],
                "outputs": [{ "name": "result", "type": "T", "fit": fit }],
            }),
        )
    };
    let catalog = Catalog::new(&[bounded("core.not", "Bits"), bounded("core.shl", "Integer")]);
    let wire = |key: FitKey, text: &str, family: &str| Wanted { from_output: true, key: Some(key), text: text.to_owned(), family: family.to_owned() };
    let u8_wire = wire(FitKey::Number(NumberKind::U8, Unit::ONE), "u8", "Number/0");
    assert_eq!(calls(&catalog, &catalog.rows("", Some(&u8_wire), &[])), ["core.not", "core.shl"]);
    let bool_wire = wire(FitKey::Bool, "bool", "Bool/0");
    assert_eq!(calls(&catalog, &catalog.rows("", Some(&bool_wire), &[])), ["core.not"]);
    let real = wire(FitKey::Number(NumberKind::F64, Unit::ONE), "f64", "Number/0");
    assert!(calls(&catalog, &catalog.rows("", Some(&real), &[])).is_empty());
    let millivolts = wire(FitKey::Number(NumberKind::I32, parse_unit("mV", MAX_NESTING).unwrap()), "i32[mV]", "Number/0");
    assert!(calls(&catalog, &catalog.rows("", Some(&millivolts), &[])).is_empty());
    let back = Wanted { from_output: false, ..bool_wire };
    assert_eq!(calls(&catalog, &catalog.rows("", Some(&back), &[])), ["core.not"], "and gives it back");
    let to_real = Wanted { from_output: false, ..real };
    assert_eq!(calls(&catalog, &catalog.rows("", Some(&to_real), &[])), ["core.not", "core.shl"], "an integer widens to an `f64` (3.4)");
}

/// Notation 2.7, "Once something is typed": the structures are among the answers by their name, the best match first, then
/// the alphabet; none at rest, where they have their buttons.
#[test]
fn a_search_finds_the_structures_among_the_functions() {
    let catalog = Catalog::new(&[
        listed("", "format", "function", "", json!({})),
        listed("", "former", "function", "", json!({})),
        listed("", "zfor", "function", "", json!({})),
    ]);
    let rows =
        |query: &str| calls(&catalog, &catalog.rows_with(query, None, &[], &[StructureKind::Match, StructureKind::Handle, StructureKind::For]));
    assert_eq!(rows("for"), ["for", "format", "former", "zfor"].map(str::to_owned));
    assert_eq!(rows(""), ["format", "former", "zfor"]);
    assert_eq!(rows("hand"), ["handle"]);
    assert_eq!(calls(&catalog, &catalog.rows("for", None, &[])).first().map(String::as_str), Some("format"));
}

/// The table of notation 2.6, written by hand: each operator puts its function first, and each word finds it.
#[test]
fn a_function_of_core_is_found_by_its_operator_and_its_words() {
    let table: [(&str, &str, &[&str]); 10] = [
        ("core.add", "+", &["add", "plus"]),
        ("core.sub", "-", &["subtract", "minus"]),
        ("core.mul", "*", &["multiply", "times"]),
        ("core.div", "/", &["divide"]),
        ("core.lt", "<", &["less than"]),
        ("core.le", "<=", &["less or equal"]),
        ("core.gt", ">", &["greater than"]),
        ("core.ge", ">=", &["greater or equal"]),
        ("core.eq", "==", &["equal"]),
        ("core.ne", "!=", &["not equal"]),
    ];
    let named = |library: &str, name: &str| listed(library, name, "function", "", json!({}));
    let others = [named("core", "core.min"), named("core", "core.neg"), named("time", "time.wait"), named("", "add")];
    let entries: Vec<Listed> = table.iter().map(|(call, ..)| named("core", call)).chain(others).collect();
    let catalog = Catalog::new(&entries);
    let found = |query: &str| calls(&catalog, &catalog.rows(query, None, &[]));
    for (call, operator, words) in table {
        assert_eq!(found(operator).first().map(String::as_str), Some(call), "`{operator}`");
        for word in words {
            assert!(found(word).iter().any(|other| other == call), "`{word}`: {:?}", found(word));
        }
    }
    assert_eq!(found("-5"), ["constant -5"]);
    // A name goes before a word that starts as it does, and `add` of the project is not `core.add`.
    assert_eq!(found("min"), ["core.min", "core.sub"]);
    assert_eq!(found("+"), ["core.add"]);
}

/// The table of notation 2.6 (#1356), worked out by hand: each word from other languages puts what it names first, behind a
/// project function of that exact name, and a wire filter still rejects what the drop would refuse.
#[test]
fn structures_and_print_functions_are_found_by_familiar_words() {
    let named = |library: &str, name: &str, typed: Value| listed(library, name, "function", "", typed);
    let entries = vec![
        named(
            "string",
            "string.format",
            json!({ "inputs": [{ "name": "template", "ty": "string", "literal": true }], "outputs": [{ "name": "out", "ty": "string", "fit": { "base": "string" } }] }),
        ),
        named("console", "console.write_line", json!({ "inputs": [{ "name": "text", "ty": "string", "fit": { "base": "string" } }], "outputs": [] })),
        named("core", "core.select", json!({})),
        named("core", "core.add", json!({})),
    ];
    let catalog = Catalog::new(&entries);
    let rows = |query: &str| catalog.rows_for(&Source::Nothing, query, &[], &StructureKind::ALL);
    let names = |rows: &[Row]| -> Vec<String> {
        rows.iter()
            .map(|row| match row {
                Row::Entry(index) => catalog.entries[*index].call.clone(),
                Row::Structure(kind) => kind.keyword().to_owned(),
                Row::Typed(text) => format!("constant {text}"),
            })
            .collect()
    };

    for (words, expected) in [
        (&["if", "switch", "case"][..], "match"),
        (&["while", "repeat"][..], "loop"),
        (&["foreach"][..], "for"),
        (&["try", "catch"][..], "handle"),
        (&["printf", "sprintf"][..], "string.format"),
    ] {
        for word in words {
            assert_eq!(names(&rows(word)).first().map(String::as_str), Some(expected), "`{word}`: {:?}", names(&rows(word)));
        }
    }
    // `print` puts `console.write_line` first, then `string.format`.
    let print_hits = names(&rows("print"));
    assert_eq!(print_hits.first().map(String::as_str), Some("console.write_line"), "{print_hits:?}");
    assert_eq!(print_hits.get(1).map(String::as_str), Some("string.format"), "{print_hits:?}");

    // Palette uses the same search for structures and functions.
    for (word, kind) in [
        ("if", StructureKind::Match),
        ("switch", StructureKind::Match),
        ("case", StructureKind::Match),
        ("while", StructureKind::Loop),
        ("repeat", StructureKind::Loop),
        ("foreach", StructureKind::For),
        ("try", StructureKind::Handle),
        ("catch", StructureKind::Handle),
    ] {
        let best = StructureKind::ALL.into_iter().max_by_key(|&k| Catalog::search_structure(word, k));
        assert_eq!(best, Some(kind), "Palette structure search for `{word}`");
    }

    // A project function whose name is the word typed comes before the alias.
    let mut with_own = entries.clone();
    with_own.push(named("", "if", json!({})));
    with_own.push(named("", "print", json!({})));
    let own_catalog = Catalog::new(&with_own);
    let own_names = |query: &str| -> Vec<String> {
        own_catalog
            .rows_for(&Source::Nothing, query, &[], &StructureKind::ALL)
            .into_iter()
            .map(|row| match row {
                Row::Entry(index) => own_catalog.entries[index].call.clone(),
                Row::Structure(kind) => kind.keyword().to_owned(),
                Row::Typed(text) => format!("constant {text}"),
            })
            .collect()
    };
    assert_eq!(own_names("if")[..2], ["if", "match"]);
    assert_eq!(own_names("print")[..3], ["print", "console.write_line", "string.format"]);

    // A wire filter still rejects functions that do not take the wire's type.
    let number =
        Wanted { from_output: true, key: Some(FitKey::Number(NumberKind::F64, Unit::ONE)), text: "f64".to_owned(), family: "Number/0".to_owned() };
    let filtered = catalog.rows("printf", Some(&number), &[]);
    assert!(filtered.is_empty(), "string.format takes no f64 wire: {filtered:?}");
    let filtered_print = catalog.rows("print", Some(&number), &[]);
    assert!(filtered_print.is_empty(), "neither print target takes an f64 wire: {filtered_print:?}");
}

/// The types that each kind shows (spec 10), worked out by hand from its table: those of the language, those of the project by
/// what they stand for, seen from the library `bench`, and a name that the list does not hold in any kind.
#[test]
fn a_kind_shows_the_types_of_its_table() {
    let ty = |name: &str, typed: Value| listed("bench", name, "type", "", typed);
    let field = |name: &str, ty: &str| json!({ "name": name, "type": ty, "fit": { "shape": ty } });
    let catalog = Catalog::new(&[
        ty("Volts", json!({ "is": { "type": "f64[V]", "fit": { "number": "f64", "unit": "V" } } })),
        ty("Mode", json!({ "variants": [{ "name": "Fast" }, { "name": "Slow" }] })),
        ty("Reading", json!({ "variants": [{ "name": "None" }, { "name": "Value", "values": [{ "type": "bool", "fit": { "base": "bool" } }] }] })),
        ty("Curves", json!({ "fields": [field("x", "[f64]"), field("y", "[f64[V]]")] })),
        ty("Step", json!({ "fields": [field("x", "[f64]"), { "name": "on", "type": "bool", "fit": { "base": "bool" } }] })),
        ty("Session", json!({})),
    ]);
    let types = [
        "f64",
        "i32[mV]",
        "c64",
        "duration",
        "bool",
        "string",
        "error",
        "bytes",
        "timestamp",
        "[f64]",
        "[Volts]",
        "[f64[V]; 2]",
        "[f64; 3]",
        "[[f64]]",
        "[bool]",
        "waveform<f64[V]>",
        "queue<f64>",
        "Volts",
        "Mode",
        "Reading",
        "Curves",
        "Step",
        "Session",
        "Unknown",
        "visa.Unknown",
    ];
    for (kind, shown) in [
        ("numeric", vec!["f64", "i32[mV]", "c64", "duration", "Volts"]),
        ("text_box", vec!["string"]),
        ("button", vec!["bool"]),
        ("dropdown", vec!["Mode"]),
        ("led", vec!["bool", "Mode", "Reading"]),
        ("chart", vec!["f64", "i32[mV]", "c64", "duration", "[f64]", "[Volts]", "[f64[V]; 2]", "waveform<f64[V]>", "Volts"]),
        ("graph", vec!["[f64[V]; 2]", "Curves"]),
        ("error", vec!["error"]),
    ] {
        let kind = labcraft_types::panel::kind(kind).unwrap();
        let found: Vec<&str> = types.into_iter().filter(|ty| catalog.shown_by(kind, ty, "bench")).collect();
        let expected: Vec<&str> = shown.into_iter().chain(["Unknown", "visa.Unknown"]).collect();
        assert_eq!(found, expected, "{}", kind.name);
    }
}

/// What the function shown cannot name has no row, and an alias of it is still followed: its values go along a wire (spec 4.4).
#[test]
fn a_private_entry_has_no_row_and_its_alias_is_followed() {
    let volts = json!({ "name": "volts", "type": "meas.Volts", "fit": { "shape": "meas.Volts" }, "required": true });
    let all = [
        listed("meas", "meas.read", "function", "fn meas.read() -> (volts: meas.Volts)", json!({ "outputs": [volts] })),
        listed("meas", "meas.to_volts", "function", "fn meas.to_volts() -> ()", json!({})),
        listed("meas", "meas.Mode", "type", "type meas.Mode = enum { Fast }", json!({ "variants": [{ "name": "Fast", "values": [] }] })),
        listed("meas", "meas.Volts", "type", "type meas.Volts = lab.Volts", json!({ "is": { "name": "", "type": "lab.Volts" } })),
    ];
    let seen = Catalog::seen(&all, &|listed| listed.name == "meas.read");
    let calls: Vec<&str> = seen.entries.iter().map(|entry| entry.call.as_str()).collect();
    assert_eq!(calls, ["meas.read"]);
    assert_eq!(seen.entry("meas.read"), Catalog::new(&all).entry("meas.read"));
    // A value of the type goes along a wire: what it is stays known, and not how its variants are written.
    let mode = seen.enumeration("meas.Mode", "").unwrap();
    assert!(mode.variants.is_empty() && !mode.whole && seen.lists_type("meas.Volts", ""));
}
