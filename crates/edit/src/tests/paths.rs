//! `wire.connect` from a path that reads a field (commands.md 9.11, #276; acceptance-0.8.0.md, scenario 7). The struct is
//! the `Step` of `examples/Step.lct`; its fields, three levels down at most (notation 2.7), are written here by hand from
//! that file, as the check of the session lists them. Each expected text is written by hand from commands.md 9.11 and
//! 9.1, spec 5.1 ("A path can be an argument") and the canonical form of spec 5.2; the type errors come from the real
//! check of the two files.

use std::borrow::Cow;

use labcraft_check::{Content, LibrarySource, Origin, SourceFile, check};
use labcraft_types::{Bound, Diagnostic, Interner, Limits, Severity};

use super::{FILE, Nothing, Table, text};
use crate::{Callable, EditError, Edited, FieldList, FieldShape, Files, Judge, Kind, Lookup, Op, apply};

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

/// A field goes to an input or a carry: an order, an output of the function and a new output of a structure take the
/// value itself.
#[test]
fn a_field_to_an_output_of_the_function_is_refused() {
    let to_output = "use core\n\nfn f(step: Step) -> (top: f64[V]) {\n    top = ?\n}\n";
    refused(to_output, &connect("step.high", "output top", false), "params.invalid");
}
