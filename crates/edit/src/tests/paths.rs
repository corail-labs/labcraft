//! `wire.connect` from a path that reads a field (commands.md 9.11, #276; acceptance-0.8.0.md, scenario 7). The struct is
//! the `Step` of `examples/Step.lct`; its fields, three levels down at most (notation 2.7), are written here by hand from
//! that file, as the check of the session lists them. Each expected text is written by hand from commands.md 9.11 and
//! 9.1, spec 5.1 ("A path can be an argument") and the canonical form of spec 5.2; the type errors come from the real
//! check of the two files.

use std::borrow::Cow;

use labcraft_check::{Content, LibrarySource, Origin, SourceFile, check};
use labcraft_types::{Bound, Diagnostic, Interner, Limits, Severity, WireName};

use super::{FILE, Nothing, Table, arranging, text};
use crate::{Callable, EditError, Edited, FieldList, FieldShape, Files, Input, Judge, Kind, Lookup, Named, Op, apply, selectable, still_selectable};

const STEP: &str =
    "labcraft 1\n\ntype Step = struct {\n    name: string,\n    route: string,\n    voltage: f64[V],\n    low: f64[V],\n    high: f64[V],\n}\n";

/// `make() -> (result: Step)`, a node whose value is a `Step`.
const MAKE: &str =
    "labcraft 1\n\nfn make() -> (result: Step) {\n    result = Step { name: \"a\", route: \"b\", voltage: 1 V, low: 0 V, high: 2 V }\n}\n";

/// The signatures of the table and of `make`, the errors of the real check of the types and the file, and the fields of
/// each value by its name, as `fields` gives them.
struct Stepped {
    types: Vec<(String, String)>,
    fields: fn(&str) -> Option<FieldList>,
}

/// The fields of `step`, `other` and `t`, each a `Step`, and of `s`, whose type has a field `err`: all of them.
fn step_fields(name: &str) -> Option<FieldList> {
    let fields: &[(&str, &str)] = match name {
        "step" | "other" | "t" => &[("name", "string"), ("route", "string"), ("voltage", "f64[V]"), ("low", "f64[V]"), ("high", "f64[V]")],
        "s" => &[("err", "error")],
        _ => return None,
    };
    Some(listed(fields, true))
}

/// A list of fields, each by its path and its type.
fn listed(fields: &[(&str, &str)], complete: bool) -> FieldList {
    let shape =
        |(path, ty): &(&str, &str)| FieldShape { path: path.split('.').map(str::to_owned).collect(), ty: (*ty).to_owned(), bounds: bounds_of(ty) };
    FieldList { fields: fields.iter().map(shape).collect(), complete }
}

/// The bounds that hold a type of these tests, by hand from spec 3.5: a number of any unit is a `Number`, an integer
/// without a unit an `Integer` and a `Bits` too.
fn bounds_of(ty: &str) -> Vec<Bound> {
    match ty {
        "i32" => vec![Bound::Number, Bound::Integer, Bound::Bits],
        "f64[V]" | "f64[s]" => vec![Bound::Number],
        _ => Vec::new(),
    }
}

thread_local! {
    /// The checks that the judge of this thread has made: what a refusal costs, a check of the whole text each.
    static CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn stepped() -> Stepped {
    Stepped { types: vec![("Step.lct".to_owned(), STEP.to_owned()), ("make.lcf".to_owned(), MAKE.to_owned())], fields: step_fields }
}

impl Judge for Stepped {
    fn callable(&self, file: &str, call: &str) -> Lookup {
        match call {
            "make" => {
                Lookup::Found(Callable { kind: Kind::Function, library: None, inputs: Vec::new(), outputs: vec!["result".to_owned()], generics: 0 })
            }
            "tally" => Lookup::Found(Callable {
                kind: Kind::Function,
                library: None,
                inputs: vec![Input { name: "source".to_owned(), required: false, variadic: true, named_only: false, element: false, literal: None }],
                outputs: vec!["n".to_owned()],
                generics: 0,
            }),
            _ => Table.callable(file, call),
        }
    }

    fn errors(&self, file: &str, text: &str) -> Vec<Diagnostic> {
        CHECKS.with(|checks| checks.set(checks.get() + 1));
        let source = |shown: &str, text: &str| SourceFile { shown: shown.to_owned(), content: Content::Bytes(Cow::Owned(text.as_bytes().to_vec())) };
        let files = self.types.iter().map(|(shown, text)| source(shown, text)).chain([source(file, text)]).collect();
        let root = LibrarySource { files, ..LibrarySource::new(String::new(), String::new(), Origin::Project) };
        let mut names = Interner::new();
        let mut report = check(root, &Nothing, &mut names, &Limits::default()).report;
        report.finish();
        report.diagnostics().iter().filter(|diagnostic| diagnostic.severity() == Severity::Error && diagnostic.file == file).cloned().collect()
    }

    fn fields_of(&self, _: &str, _: &str, _: u32, name: &str) -> Option<FieldList> {
        (self.fields)(name)
    }
}

fn run_with(judge: &Stepped, before: &str, op: &Op) -> Result<Edited, EditError> {
    let before = text(before);
    let mut files = Files::new();
    files.insert(FILE, &before);
    apply(&files, op, judge, &Limits::default())
}

fn run(before: &str, op: &Op) -> Result<Edited, EditError> {
    run_with(&stepped(), before, op)
}

fn connect(from: &str, to: &str, replace: bool) -> Op {
    Op::WireConnect { file: FILE.to_owned(), from: from.to_owned(), to: to.to_owned(), replace, accept_mismatch: false, arm: None, through: None }
}

#[track_caller]
fn gives_with(judge: &Stepped, before: &str, op: &Op, after: &str) {
    let edited = run_with(judge, before, op).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(edited.texts.get(FILE).map(String::as_str), Some(text(after).as_str()));
}

#[track_caller]
fn gives(before: &str, op: &Op, after: &str) {
    let edited = run(before, op).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(edited.texts.get(FILE).map(String::as_str), Some(text(after).as_str()));
}

#[track_caller]
fn refused(before: &str, op: &Op, code: &str) -> EditError {
    match run(before, op) {
        Ok(edited) => panic!("{code} expected, got {edited:?}"),
        Err(error) => {
            assert_eq!(error.code, code, "{error:?}");
            error
        }
    }
}

const COMPARE: &str = "use core\n\nfn f(step: Step, volts: f64[V]) -> (under: bool) {\n    under = core.lt(volts, ?)\n}\n";

/// Scenario 7, 2: the argument written is the path.
#[test]
fn a_path_is_wired_as_the_argument() {
    gives(
        COMPARE,
        &connect("step.high", "under.b", false),
        "use core\n\nfn f(step: Step, volts: f64[V]) -> (under: bool) {\n    under = core.lt(volts, step.high)\n}\n",
    );
}

/// The struct where a field would fit is refused, and the message names the fields that fit: the three `f64[V]` of
/// `Step`, not its two texts.
#[test]
fn the_struct_where_a_field_fits_names_the_fields() {
    let error = refused(COMPARE, &connect("step", "under.b", false), "wire.type_mismatch");
    assert!(error.message.contains("`.voltage`, `.low`, `.high`"), "{error:?}");
    assert!(!error.message.contains("`.name`") && !error.message.contains("`.route`"), "{error:?}");
    // A field of the wrong type is refused as any wire of the wrong type.
    refused(COMPARE, &connect("step.name", "under.b", false), "wire.type_mismatch");
}

/// A field that the struct does not have names its fields.
#[test]
fn a_field_that_the_struct_does_not_have_is_unknown() {
    let error = refused(COMPARE, &connect("step.limit", "under.b", false), "edit.unknown");
    assert_eq!(error.expected, ["name", "route", "voltage", "low", "high"]);
    assert_eq!(error.parameter, Some("from"));
}

/// With `replace`, a path from the same value keeps the entry of the wire, which is the same but for its field; a wire
/// of another value takes it away (commands.md 9.11, 6.7).
#[test]
fn another_field_of_the_same_value_keeps_the_route() {
    let routed = |read: &str| {
        format!(
            "use core\n\nfn f(step: Step, volts: f64[V], other: Step) -> (under: bool) {{\n    under = core.lt(volts, {read})\n}}\n\nlayout {{\n    wire step -> under.b via (40, 80)\n}}\n"
        )
    };
    gives(&routed("step.low"), &connect("step.high", "under.b", true), &routed("step.high"));
    gives(
        &routed("step.low"),
        &connect("other.high", "under.b", true),
        "use core\n\nfn f(step: Step, volts: f64[V], other: Step) -> (under: bool) {\n    under = core.lt(volts, other.high)\n}\n",
    );
}

/// A field picked on the pill of a second name (`low = step.low`; notation 2.7) is written where that name was read; the line stays,
/// for its other readers, and the route goes with the wire of `low`, whose place that of `step` takes.
#[test]
fn a_field_in_the_place_of_a_second_name_leaves_its_line() {
    let with = |read: &str| {
        format!("use core\n\nfn f(step: Step, volts: f64[V]) -> (under: bool) {{\n    low = step.low\n    under = core.lt(volts, {read})\n}}\n")
    };
    let routed = format!("{}\nlayout {{\n    wire low -> under.b via (40, 80)\n}}\n", with("low"));
    gives(&routed, &connect("step.high", "under.b", true), &with("step.high"));
}

/// A path that could be read as `node.output` (9.2) is the field when that output has a name of its own; an output
/// without one makes it ambiguous. A path that is an output and no field is the output; one that is neither is a field,
/// so that a mistyped field of a value made by a node gives its fields (commands.md 9.11).
#[test]
fn a_path_that_names_an_output_too() {
    let opened = "use core\nuse visa\n\nfn f() -> () {\n    s, _ = visa.open(\"r\")\n    n = core.abs(?)\n}\n";
    refused(opened, &connect("s.err", "n.x", false), "edit.ambiguous");
    // The output `session`: refused for its type, as a value, never as an unknown field.
    let error = run(opened, &connect("s.session", "n.x", false)).err();
    assert!(error.as_ref().is_none_or(|error| error.code != "edit.unknown"), "{error:?}");
    let error = refused(opened, &connect("s.nope", "n.x", false), "edit.unknown");
    assert_eq!(error.expected, ["err"]);
}

/// A field of a struct that the list of its fields leaves out, past three levels or past its bound, is still a field:
/// the command writes it, and `check` judges it (`LC2006` for one that does not exist). The list of `a` here is cut.
#[test]
fn a_field_past_the_list_is_written() {
    let ten = |of: &str, name: &str| (0..10).map(|at| format!("{name}{at}: {of}")).collect::<Vec<_>>().join(", ");
    let judge = Stepped {
        types: vec![
            ("A.lct".to_owned(), format!("labcraft 1\n\ntype A = struct {{ {}, last: f64[V] }}\n", ten("B", "a"))),
            ("B.lct".to_owned(), format!("labcraft 1\n\ntype B = struct {{ {} }}\n", ten("C", "b"))),
            ("C.lct".to_owned(), format!("labcraft 1\n\ntype C = struct {{ {} }}\n", ten("f64[V]", "c"))),
            ("W.lct".to_owned(), "labcraft 1\n\ntype W = struct { a: X }\n".to_owned()),
            ("X.lct".to_owned(), "labcraft 1\n\ntype X = struct { b: Y }\n".to_owned()),
            ("Y.lct".to_owned(), "labcraft 1\n\ntype Y = struct { c: Z }\n".to_owned()),
            ("Z.lct".to_owned(), "labcraft 1\n\ntype Z = struct { d: f64[V] }\n".to_owned()),
        ],
        fields: |name| match name {
            "a" => Some(listed(&[("a0", "B"), ("a0.b0", "C"), ("a0.b0.c0", "f64[V]")], false)),
            "w" => Some(listed(&[("a", "X"), ("a.b", "Y"), ("a.b.c", "Z")], false)),
            _ => None,
        },
    };
    let compare = |read: &str| format!("use core\n\nfn f(a: A, w: W, volts: f64[V]) -> (under: bool) {{\n    under = core.lt(volts, {read})\n}}\n");
    for path in ["a.last", "a.a9.b9.c9", "w.a.b.c.d"] {
        gives_with(&judge, &compare("?"), &connect(path, "under.b", false), &compare(path));
    }
    let error = run_with(&judge, &compare("?"), &connect("a.zz", "under.b", false)).expect_err("`zz` is no field of `A`");
    assert_eq!(error.code, "edit.unknown", "{error:?}");
    assert!(error.message.contains("zz"), "{error:?}");
}

/// A start named `node.output` (9.2), as the window names a value whose name another body binds too, by the label of its
/// node, then its field.
#[test]
fn a_field_after_an_output_of_a_node() {
    let two = |read: &str| {
        format!(
            "use core\n\nfn f(volts: f64[V], v: [f64]) -> (under: bool) {{\n    _ = for e in v {{\n        t = make()\n    }}\n    #mk: t = make()\n    under = core.lt(volts, {read})\n}}\n"
        )
    };
    gives(&two("?"), &connect("#mk.result.high", "under.b", false), &two("t.high"));
}

/// A name that two bodies bind names two nodes (9.2): `t.result` and `t.result.high` are `edit.ambiguous`, which a label
/// settles, not a field that `t` lacks.
#[test]
fn an_output_of_a_name_of_two_nodes_is_ambiguous() {
    let two = "use core\n\nfn f(volts: f64[V], v: [f64]) -> (a: [bool], b: [bool]) {\n    a = for e in v {\n        t = make()\n        u = core.lt(volts, ?)\n        collect u\n    }\n    b = for e in v {\n        t = make()\n        w = core.lt(volts, ?)\n        collect w\n    }\n}\n";
    for from in ["t.result", "t.result.high"] {
        let error = refused(two, &connect(from, "u.b", false), "edit.ambiguous");
        assert!(error.message.contains("label"), "{from}: {error:?}");
    }
}

/// The struct where a field would fit names it, whatever its place among the fields: here the 71st, after 70 texts, which
/// are tried after it.
#[test]
fn a_field_that_fits_is_named_after_many_that_do_not() {
    let strings = (0..70).map(|at| format!("f{at}: string")).collect::<Vec<_>>().join(", ");
    let judge = Stepped {
        types: vec![("S.lct".to_owned(), format!("labcraft 1\n\ntype S = struct {{ {strings}, v: f64[V] }}\n"))],
        fields: |name| {
            let mut fields: Vec<(String, &str)> = (0..70).map(|at| (format!("f{at}"), "string")).collect();
            fields.push(("v".to_owned(), "f64[V]"));
            let fields: Vec<(&str, &str)> = fields.iter().map(|(path, ty)| (path.as_str(), *ty)).collect();
            (name == "s").then(|| listed(&fields, true))
        },
    };
    let compare = "use core\n\nfn f(s: S, volts: f64[V]) -> (under: bool) {\n    under = core.lt(volts, ?)\n}\n";
    CHECKS.with(|checks| checks.set(0));
    let error = run_with(&judge, compare, &connect("s", "under.b", false)).expect_err("a struct is no number");
    assert_eq!(error.code, "wire.type_mismatch");
    assert!(error.message.contains("the fields of `s` that fit: `.v`"), "{error:?}");
    // The number is tried first and fits: the 70 texts are not tried, each a check of the whole text. The wire refused,
    // the type it expects and the trial of `.v` make three checks, and the rest of the command a few more, ten at most.
    let checks = CHECKS.with(std::cell::Cell::get);
    assert!(checks <= 10, "{checks} checks");
}

/// No field fits among 70 numbers of another unit: eight are tried, not all of them, since each trial is a check of the
/// whole text, and the text after them, which does not fit either, is not tried.
#[test]
fn a_struct_of_many_numbers_that_do_not_fit_tries_eight() {
    let seconds = (0..70).map(|at| format!("t{at}: f64[s]")).collect::<Vec<_>>().join(", ");
    let judge = Stepped {
        types: vec![("S.lct".to_owned(), format!("labcraft 1\n\ntype S = struct {{ {seconds}, v: string }}\n"))],
        fields: |name| {
            let mut fields: Vec<(String, &str)> = (0..70).map(|at| (format!("t{at}"), "f64[s]")).collect();
            fields.push(("v".to_owned(), "string"));
            let fields: Vec<(&str, &str)> = fields.iter().map(|(path, ty)| (path.as_str(), *ty)).collect();
            (name == "s").then(|| listed(&fields, true))
        },
    };
    let compare = "use core\n\nfn f(s: S, volts: f64[V]) -> (under: bool) {\n    under = core.lt(volts, ?)\n}\n";
    CHECKS.with(|checks| checks.set(0));
    let error = run_with(&judge, compare, &connect("s", "under.b", false)).expect_err("a struct is no number");
    assert_eq!(error.code, "wire.type_mismatch");
    assert!(!error.message.contains("that fit"), "{error:?}");
    // Eight trials, three checks each at most (the wire tried, the errors before and after it), and the few of the wire
    // refused: 30 at most, where 64 trials cost close to 200.
    let checks = CHECKS.with(std::cell::Cell::get);
    assert!(checks <= 30, "{checks} checks");
}

/// An integer without a unit fits the bound `Integer` (spec 3.5) of `core.quotient`: the `i32` is named, after ten texts,
/// more than are tried.
#[test]
fn an_integer_field_where_an_integer_is_expected_is_named() {
    let judge = Stepped {
        types: vec![(
            "R.lct".to_owned(),
            format!("labcraft 1\n\ntype R = struct {{ {}, n: i32 }}\n", (0..10).map(|at| format!("t{at}: string")).collect::<Vec<_>>().join(", ")),
        )],
        fields: |name| {
            let mut fields: Vec<(String, &str)> = (0..10).map(|at| (format!("t{at}"), "string")).collect();
            fields.push(("n".to_owned(), "i32"));
            let fields: Vec<(&str, &str)> = fields.iter().map(|(path, ty)| (path.as_str(), *ty)).collect();
            (name == "r").then(|| listed(&fields, true))
        },
    };
    let dividing = "use core\n\nfn f(r: R, k: i32) -> (q: i32) {\n    q = core.quotient(k, ?)\n}\n";
    let error = run_with(&judge, dividing, &connect("r", "q.b", false)).expect_err("a struct is no integer");
    assert_eq!(error.code, "wire.type_mismatch");
    assert!(error.message.contains("the fields of `r` that fit: `.n`"), "{error:?}");
}

/// A field leaves no frame: the `collect` of a loop takes the value itself (commands.md 9.11).
#[test]
fn a_field_to_a_collect_is_refused() {
    let collecting = "use core\n\nfn f(step: Step, v: [f64]) -> (ys: [f64[V]]) {\n    ws = for e in v {\n        collect ?\n    }\n    ys = ws\n}\n";
    refused(collecting, &connect("step.high", "ws", false), "params.invalid");
}

/// Nor does it go to the `next` of a carry, whether a value is there or not.
#[test]
fn a_field_to_a_next_is_refused() {
    let looping = |next: &str| {
        format!("use core\n\nfn f(step: Step, v: [f64]) -> (y: f64[V]) {{\n    c = for e in v, carry c = 0.0 V {{\n{next}    }}\n    y = c\n}}\n")
    };
    for next in ["", "        next c = ?\n", "        next c = c\n"] {
        refused(&looping(next), &connect("step.high", "c.next.c", true), "params.invalid");
    }
}

/// A field goes to an input or a carry: an order, an output of the function and a new output of a structure take the
/// value itself.
#[test]
fn a_field_to_an_output_of_the_function_is_refused() {
    let to_output = "use core\n\nfn f(step: Step) -> (top: f64[V]) {\n    top = ?\n}\n";
    refused(to_output, &connect("step.high", "output top", false), "params.invalid");
}

/// The judge of the ranges below: `s` and `t` are each an `Ends`, and the variadic parameter of `tally` is named `source`.
fn of_ends() -> Stepped {
    Stepped {
        types: vec![
            ("Ends.lct".to_owned(), "labcraft 1\n\ntype Ends = struct { n: i32, k: i32 }\n".to_owned()),
            ("tally.lcf".to_owned(), "labcraft 1\n\nfn tally(source: i32...) -> (n: i32) {\n    n = 0\n}\n".to_owned()),
        ],
        fields: |name| matches!(name, "s" | "t").then(|| listed(&[("n", "i32"), ("k", "i32")], true)),
    }
}

/// A `for` over the range `bounds`, after `lines`, with the entries `routes` of `layout`.
fn ranged(lines: &str, bounds: &str, routes: &str) -> String {
    let layout = if routes.is_empty() { String::new() } else { format!("\nlayout {{\n{routes}}}\n") };
    format!("fn f(s: Ends, t: Ends, x: i32) -> (y: [i32]) {{\n{lines}    y = for i in {bounds} {{\n        collect i\n    }}\n}}\n{layout}")
}

/// [`ranged`] with no line nor entry, the variable of the loop named `source`.
fn ranged_by_source(bounds: &str) -> String {
    ranged("", bounds, "").replace("for i in", "for source in").replace("collect i\n", "collect source\n")
}

/// [`ranged`] with no entry, in a file that uses `core`.
fn ranged_with_core(lines: &str, bounds: &str) -> String {
    format!("use core\n\n{}", ranged(lines, bounds, ""))
}

/// `node.add` of `core.abs` into `wire`.
fn abs_into(wire: &str) -> Op {
    Op::NodeAdd { file: FILE.to_owned(), call: "core.abs".to_owned(), at: None, name: None, into: Some(wire.to_owned()), within: Default::default() }
}

fn cut(wire: &str) -> Op {
    Op::WireDisconnect { file: FILE.to_owned(), wire: wire.to_owned(), arm: None, at: None }
}

/// `input.set_constant` of 7.
fn seven(to: &str, replace: bool) -> Op {
    Op::InputSetConstant { file: FILE.to_owned(), to: to.to_owned(), arm: None, value: "7".to_owned(), replace, accept_mismatch: false }
}

/// A `for` with a range `i`, an array walked `v` and a carry `c`.
fn clauses() -> String {
    "fn f(s: Ends, xs: [i32]) -> (z: i32, y: [i32]) {\n    z, y = for i in 0..3, v in xs, carry c = 1 {\n        next c = c\n        collect v\n    }\n}\n"
        .to_owned()
}

/// Runs each command on its text, and tells all those that do not give what the row says: the text after, or the code of the refusal.
#[track_caller]
fn check_ranges(rows: Vec<(String, Op, Result<String, &str>)>) {
    let mut wrong = Vec::new();
    for (before, op, expected) in rows {
        let found = run_with(&of_ends(), &before, &op).map(|edited| edited.texts.get(FILE).cloned().unwrap_or_default()).map_err(|error| error.code);
        let expected = expected.map(|after| text(&after));
        if found != expected {
            wrong.push(format!("{op:?} on\n{before}found {found:?}, expected {expected:?}\n"));
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// Commands.md 9.2: `y.i` and `y.i.0` name the start of a range and `y.i.1` its end, a place read as the file reads it (spec 5.2). A wire to
/// one leaves the other as it is written, and takes the place of what it holds only with `replace` (6.7).
#[test]
fn a_wire_to_a_bound_of_a_range_leaves_the_other_one() {
    let plain = |bounds: &str| ranged("", bounds, "");
    let lines = "    a = s.n\n    b = s.k\n";
    let mut rows = vec![
        (ranged(lines, "a..b", ""), connect("s.n", "y.i.1", true), Ok(ranged(lines, "a..s.n", ""))),
        (ranged(lines, "a..b", ""), connect("s.k", "y.i", true), Ok(ranged(lines, "s.k..b", ""))),
        (plain("s.n..s.k"), connect("s.n", "y.i.1", true), Ok(plain("s.n..s.n"))),
        (plain("s.n..s.k"), connect("t.n", "y.i.01", true), Ok(plain("s.n..t.n"))),
        (plain("0..s.n"), connect("s.k", "y.i.1", true), Ok(plain("0..s.k"))),
        (plain("s.n..?"), connect("s.k", "y.i.1", false), Ok(plain("s.n..s.k"))),
        (plain("?..s.n"), connect("s.k", "y.i.0", false), Ok(plain("s.k..s.n"))),
    ];
    for start in ["y.i", "y.i.0"] {
        rows.push((plain("s.n..s.k"), connect("s.k", start, true), Ok(plain("s.k..s.k"))));
        rows.push((plain("s.n..9"), connect("x", start, true), Ok(plain("x..9"))));
    }
    for bound in ["y.i", "y.i.0", "y.i.1"] {
        rows.push((plain("s.n..s.k"), connect("x", bound, false), Err("wire.occupied")));
    }
    check_ranges(rows);
}

/// Commands.md 9.11 and 6.7: another field of the same value keeps the entry of the wire, which ends at `y.i` for each bound (spec 11); a
/// wire of another value, or a path in the place of a second name, takes it away.
#[test]
fn a_bound_of_a_range_keeps_or_loses_its_route_as_any_input_does() {
    let of = |value: &str| format!("    wire {value} -> y.i via (40, 80)\n");
    let lines = "    b = s.k\n";
    check_ranges(vec![
        (ranged("", "x..s.k", &of("s")), connect("s.n", "y.i.1", true), Ok(ranged("", "x..s.n", &of("s")))),
        (ranged("", "s.k..x", &of("s")), connect("s.n", "y.i.0", true), Ok(ranged("", "s.n..x", &of("s")))),
        (ranged("", "x..s.k", &of("s")), connect("t.n", "y.i.1", true), Ok(ranged("", "x..t.n", ""))),
        (ranged(lines, "x..b", &of("b")), connect("s.n", "y.i.1", true), Ok(ranged(lines, "x..s.n", ""))),
        // The entry of the other bound stays.
        (ranged("", "x..s.k", &of("x")), connect("t.n", "y.i.1", true), Ok(ranged("", "x..t.n", &of("x")))),
    ]);
}

/// Commands.md 9.2: a range has two bounds, and nothing else of a loop has a place: a third one, or a place on an array walked, on a carry or
/// on what the loop does not have, is `edit.unknown`, as the place of a value that a node does not have; what is no number is `params.invalid`.
#[test]
fn a_place_that_is_no_bound_is_refused() {
    let rows = [
        ("z.i.2", "edit.unknown"),
        ("z.i.10", "edit.unknown"),
        ("z.v.0", "edit.unknown"),
        ("z.v.1", "edit.unknown"),
        ("z.c.0", "edit.unknown"),
        ("z.c.1", "edit.unknown"),
        ("z.w.1", "edit.unknown"),
        ("z.i.end", "params.invalid"),
        ("z.i.-1", "params.invalid"),
    ];
    check_ranges(rows.map(|(to, code)| (clauses(), connect("s.n", to, true), Err(code))).to_vec());
}

/// Commands.md 9.2: no wire is named by the place of a bound that another value gives, nor by a place on an array walked or on a carry.
#[test]
fn a_place_that_a_value_does_not_give_names_no_wire() {
    let plain = |bounds: &str| ranged("", bounds, "");
    check_ranges(vec![
        (plain("x..2"), cut("x -> y.i.1"), Err("edit.unknown")),
        (plain("2..x"), cut("x -> y.i.0"), Err("edit.unknown")),
        (plain("2..x"), cut("t -> y.i.1"), Err("edit.unknown")),
        (plain("2..x"), cut("x -> y.i.2"), Err("edit.unknown")),
        (plain("x..2"), abs_into("x -> y.i.1"), Err("edit.unknown")),
        (clauses(), cut("xs -> z.v.0"), Err("edit.unknown")),
        (clauses(), cut("xs -> z.v.1"), Err("edit.unknown")),
    ]);
}

/// Commands.md 9.2 and spec 14.1: a name starts with a letter, so a number after `source.` is a place, that of a bound of the range that the
/// variable `source` walks, or of a value of the variadic parameter `source`.
#[test]
fn a_number_after_source_is_a_place() {
    let tallied = |args: &str| format!("fn f(a: i32, b: i32) -> (n: i32) {{\n    n = tally({args})\n}}\n");
    check_ranges(vec![
        (ranged_by_source("0..s.n"), connect("s.k", "y.source.1", true), Ok(ranged_by_source("0..s.k"))),
        (ranged_by_source("s.n..9"), connect("s.k", "y.source.0", true), Ok(ranged_by_source("s.k..9"))),
        (ranged_by_source("2..x"), seven("y.source.1", true), Ok(ranged_by_source("2..7"))),
        (ranged_by_source("x..9"), seven("y.source.0", true), Ok(ranged_by_source("7..9"))),
        (tallied("a, b"), connect("b", "n.source.0", true), Ok(tallied("b, b"))),
        (tallied("a, b"), connect("a", "n.source.2", false), Ok(tallied("a, b, a"))),
        (tallied("a, b"), seven("n.source.1", true), Ok(tallied("a, 7"))),
    ]);
}

/// Commands.md 9.2: `y.source.quit` is the notifier that an arm of the `events` `y` names, which no wire changes, and `y.source` is the start of
/// the range that `source` walks.
#[test]
fn a_name_after_source_is_a_notifier() {
    let waiting = "fn f(quit: notifier<f64>, other: notifier<f64>) -> (y: f64) {\n    y = events {\n        quit(got) => yield got\n    }\n}\n";
    check_ranges(vec![
        (waiting.to_owned(), connect("other", "y.source.quit", true), Err("params.invalid")),
        (waiting.to_owned(), cut("quit -> y.source.quit"), Err("params.invalid")),
        (ranged_by_source("s.n..9"), connect("s.k", "y.source", true), Ok(ranged_by_source("s.k..9"))),
    ]);
}

/// Commands.md 6.7 and 9.2: the node goes into the wire named, so its output takes the place of the value of that wire, here the end of the range.
/// The start stays as it is written, a value or a constant.
#[test]
fn a_node_goes_into_the_wire_of_the_end_of_a_range() {
    let lines = "    a = s.n\n    b = s.k\n";
    let abs = "    abs = core.abs(x)\n";
    // A loop without a name, which its line names: the sixth of the file.
    let unnamed = |lines: &str, end: &str| format!("use core\n\nfn f(x: i32) -> () {{\n{lines}    _ = for i in 0..{end} {{}}\n}}\n");
    check_ranges(vec![
        (unnamed("", "x"), abs_into("x -> @6.i"), Ok(unnamed(abs, "abs"))),
        (ranged("", "0..x", ""), abs_into("x -> y.i"), Ok(ranged_with_core(abs, "0..abs"))),
        (ranged(lines, "a..b", ""), abs_into("b -> y.i"), Ok(ranged_with_core(&format!("{lines}    abs = core.abs(b)\n"), "a..abs"))),
        (ranged("", "0..x", ""), abs_into("x -> y.i.1"), Ok(ranged_with_core(abs, "0..abs"))),
        (ranged("", "x..x", ""), abs_into("x -> y.i.1"), Ok(ranged_with_core(abs, "x..abs"))),
        (ranged("", "x..x", ""), abs_into("x -> y.i.0"), Ok(ranged_with_core(abs, "abs..x"))),
        (
            ranged_by_source("0..x"),
            abs_into("x -> y.source"),
            Ok(ranged_by_source("0..abs").replace("fn f", "use core\n\nfn f").replace("    y = for", &format!("{abs}    y = for"))),
        ),
    ]);
}

/// The wire of the start, which `y.i` names for `wire.connect` too: the end stays as it is written.
#[test]
fn a_node_goes_into_the_wire_of_the_start_of_a_range() {
    let after = "    a = s.n\n    abs = core.abs(a)\n    b = s.k\n";
    check_ranges(vec![
        (ranged("", "x..9", ""), abs_into("x -> y.i"), Ok(ranged_with_core("    abs = core.abs(x)\n", "abs..9"))),
        (ranged("    a = s.n\n    b = s.k\n", "a..b", ""), abs_into("a -> y.i"), Ok(ranged_with_core(after, "abs..b"))),
    ]);
}

/// Commands.md 9.2: `expected` lists what an ambiguous name can mean, for a reader to choose from. One value that gives both bounds of a range is
/// two wires, each with its own name, by which `wire.disconnect` takes out that wire alone. The entry of `layout` that names the wire taken out
/// goes with it (6.7).
#[test]
fn the_wires_of_one_value_to_both_bounds_of_a_range_are_not_listed_by_one_name() {
    let mut wrong = Vec::new();
    for (value, bounds, without) in [("s", "s.n..s.k", ["?..s.k", "s.n..?"]), ("x", "x..x", ["?..x", "x..?"])] {
        let names = [format!("{value} -> y.i.0"), format!("{value} -> y.i.1")];
        for wire in [format!("{value} -> y.i"), format!("{value} -> y")] {
            let found = run_with(&of_ends(), &ranged("", bounds, ""), &cut(&wire)).map_err(|error| (error.code, error.expected));
            if found.as_ref().err() != Some(&("edit.ambiguous", names.to_vec())) {
                wrong.push(format!("`{wire}` of `{bounds}`: {found:?}"));
            }
        }
        let entry = format!("    wire {value} -> y.i via (40, 80)\n");
        for (name, left) in names.iter().zip(without) {
            for routes in ["", entry.as_str()] {
                let found = run_with(&of_ends(), &ranged("", bounds, routes), &cut(name)).map(|edited| edited.texts.get(FILE).cloned());
                if found.as_ref().ok() != Some(&Some(text(&ranged("", left, "")))) {
                    wrong.push(format!("`{name}` of `{bounds}`, entries {routes:?}: {found:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Commands.md 6.7, 9.2: the end of a range takes a constant and loses it as an input does. It is no value to add or to remove. Its wire is named
/// as its entry of `layout`, `x -> y.i`, or by the place of the end, `x -> y.i.1`.
#[test]
fn the_end_of_a_range_in_the_other_commands() {
    let plain = |bounds: &str| ranged("", bounds, "");
    let (file, end) = (FILE.to_owned(), "y.i.1".to_owned());
    let of = "    wire x -> y.i via (40, 80)\n";
    check_ranges(vec![
        (ranged("", "s.n..x", of), seven("y.i.1", true), Ok(plain("s.n..7"))),
        (plain("s.n..x"), seven("y.i.1", false), Err("wire.occupied")),
        (plain("2..9"), Op::InputClearConstant { file: file.clone(), to: end.clone(), arm: None }, Ok(plain("2..?"))),
        (plain("2..x"), Op::InputClearConstant { file: file.clone(), to: end.clone(), arm: None }, Err("params.invalid")),
        (plain("2..x"), Op::InputSetElement { file: file.clone(), to: end.clone(), element: Some("stop".to_owned()) }, Err("params.invalid")),
        (plain("2..x"), Op::InputAddValue { file: file.clone(), to: end.clone(), count: 1 }, Err("params.invalid")),
        // Nor is a range, an array walked or a carry a variadic parameter: whatever a clause of a loop gives is one value.
        (plain("2..x"), Op::InputAddValue { file: file.clone(), to: "y.i".to_owned(), count: 1 }, Err("params.invalid")),
        (clauses(), Op::InputAddValue { file: file.clone(), to: "z.v".to_owned(), count: 1 }, Err("params.invalid")),
        (clauses(), Op::InputAddValue { file: file.clone(), to: "z.c".to_owned(), count: 1 }, Err("params.invalid")),
        (clauses(), Op::InputAddValue { file: file.clone(), to: "z.w".to_owned(), count: 1 }, Err("edit.unknown")),
        (plain("2..x"), Op::InputRemoveValue { file, to: end }, Err("params.invalid")),
        (plain("2..x"), cut("x -> y.i"), Ok(plain("2..?"))),
        (plain("2..x"), cut("x -> y.i.1"), Ok(plain("2..?"))),
        (ranged("", "2..x", of), cut("x -> y.i.01"), Ok(plain("2..?"))),
        (plain("x..2"), cut("x -> y.i.0"), Ok(plain("?..2"))),
        (ranged_by_source("2..x"), cut("x -> y.source.1"), Ok(ranged_by_source("2..?"))),
    ]);
    // `view.select` names the wire as the drawing does, by the range alone.
    let source = text(&plain("2..x"));
    let mut files = Files::new();
    files.insert(FILE, &source);
    let select = |wire: &str| {
        let wires = [WireName::new(wire.to_owned())];
        selectable(&files, FILE, &Named { wires: &wires, ..Named::default() }, &of_ends(), &Limits::default()).map_err(|error| error.code)
    };
    assert_eq!(select("x -> y.i"), Ok(vec![WireName::new("x -> y.i".to_owned())]));
    assert_eq!(select("x -> y.i.1"), Err("edit.unknown"));
}

/// Commands.md 9.2: `view.select` and `layout.arrange` name the wire of a bound by the range. The refusal of the place of a bound gives that
/// name, where the value gives that bound alone.
#[test]
fn the_place_of_a_bound_is_refused_with_the_name_of_its_wire() {
    let plain = |bounds: &str| ranged("", bounds, "");
    let rows = [
        (plain("2..x"), "x -> y.i.1", Some("x -> y.i")),
        (plain("x..2"), "x -> y.i.0", Some("x -> y.i")),
        (plain("x..2"), "x -> y.i.1", None),
        (plain("2..x"), "x -> y.i.2", None),
        (plain("2..x"), "t -> y.i.1", None),
        (plain("s.n..s.k"), "s -> y.i.0", None),
        (plain("s.n..s.k"), "s -> y.i.1", None),
        (clauses(), "xs -> z.v.0", None),
    ];
    let mut wrong = Vec::new();
    for (before, wire, named) in rows {
        let source = text(&before);
        let mut files = Files::new();
        files.insert(FILE, &source);
        let wires = [WireName::new(wire.to_owned())];
        let selected = selectable(&files, FILE, &Named { wires: &wires, ..Named::default() }, &of_ends(), &Limits::default()).map(|_| ());
        let arranged = run_with(&of_ends(), &before, &arranging(None, &[wire])).map(|_| ());
        let expected = named.map(|name| format!("the wire of a bound of a range is named by the range, `{name}`"));
        for (command, found) in [("view.select", selected), ("layout.arrange", arranged)] {
            let right = found.as_ref().is_err_and(|error| {
                let told = expected.as_ref().map_or(!error.message.contains("named by the range"), |expected| error.message.contains(expected));
                error.code == "edit.unknown" && error.parameter == Some("wires") && told
            });
            if !right {
                wrong.push(format!("{command} of `{wire}` in\n{before}{found:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Commands.md 6.7: the selection that `view.back` gives back keeps what the function still has. 1,000 nodes and 1,000 wires that are
/// gone from a function of 20,000 nodes: no nearest name is looked for.
#[test]
#[expect(clippy::disallowed_methods, reason = "a native test, never built for WASM, where the clock traps")]
fn a_selection_given_back_drops_what_is_gone_in_a_short_time() {
    const N: usize = 20_000;
    let lines: String = (1..N).map(|i| format!("    n{i} = core.add(n{}, 1.0)\n", i - 1)).collect();
    let source = text(&format!("use core\n\nfn f(x: f64) -> (y: f64) {{\n    n0 = core.add(x, 1.0)\n{lines}    y = core.add(n0, 1.0)\n}}\n"));
    let mut files = Files::new();
    files.insert(FILE, &source);
    let nodes: Vec<String> = (0..1000).map(|i| format!("gone{i}")).chain(["n7".to_owned()]).collect();
    let wires: Vec<WireName> = (0..1000).map(|i| format!("n{i} -> gone{i}.a")).chain(["n0 -> y.a".to_owned()]).map(WireName::new).collect();
    let started = std::time::Instant::now();
    let kept = still_selectable(&files, FILE, &Named { nodes: &nodes, wires: &wires, ..Named::default() }, &of_ends(), &Limits::default());
    let elapsed = started.elapsed();
    let kept = kept.unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(kept.nodes, ["n7"]);
    assert_eq!(kept.wires, [WireName::new("n0 -> y.a".to_owned())]);
    // 0.1 s; 25 s with the nearest names.
    assert!(elapsed < std::time::Duration::from_secs(5), "{elapsed:?}");
}
