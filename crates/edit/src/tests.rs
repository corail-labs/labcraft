//! The operations, command by command (architecture 12.10): each expected text is written by hand, from commands.md 9.1
//! and 6.7, the spec (5.1, 5.2, 11) and visual notation 2.4, never from the output of this crate.

use std::borrow::Cow;

use labcraft_check::{Content, Found, Libraries, LibrarySource, Origin, SourceFile, check};
use labcraft_types::{Diagnostic, Interner, Limits, Severity, WireName};

use crate::{Callable, EditError, Edited, Files, Input, Judge, Kind, Literal, Lookup, Named, Op, Point, apply, selectable};

struct Nothing;

impl Libraries for Nothing {
    fn find(&self, _: &str, _: Origin) -> Found {
        Found::NotFound
    }
}

fn input(name: &str, required: bool) -> Input {
    Input { name: name.to_owned(), required, variadic: false, named_only: false, element: false, literal: None }
}

fn element(name: &str) -> Input {
    Input { name: name.to_owned(), required: true, variadic: false, named_only: false, element: true, literal: None }
}

fn literal(name: &str, kind: Literal) -> Input {
    Input { literal: Some(kind), ..input(name, true) }
}

/// Signatures from a table, as the documents give them (spec A.1, 5.4), and the errors of the real check, which knows
/// `core` without a library.
pub(super) struct Table;

impl Judge for Table {
    fn callable(&self, _: &str, call: &str) -> Lookup {
        // The type variables of the primitives that the tests of type arguments use (spec A.1, A.5); the others are given
        // none here, though `core.add` and its kin are generic in `engine`: a test of a function with none uses `g`.
        let generics = match call {
            "queue.new" | "array.repeat" => 1,
            _ => 0,
        };
        let function = |library: Option<&str>, inputs: Vec<Input>, outputs: &[&str]| {
            Lookup::Found(Callable {
                kind: Kind::Function,
                library: library.map(str::to_owned),
                inputs,
                outputs: outputs.iter().map(|output| (*output).to_owned()).collect(),
                generics,
            })
        };
        match call {
            "core.add" | "core.mul" | "core.div" | "core.quotient" | "core.lt" => {
                function(Some("core"), vec![input("a", true), input("b", true)], &["result"])
            }
            "core.abs" => function(Some("core"), vec![input("x", true)], &["result"]),
            // As `engine` describes them: `unit` is of kind unit and `category` of kind category (appendix A), text written in
            // the call, with no terminal.
            "core.with_unit" | "core.unitless" => function(Some("core"), vec![input("x", true), literal("unit", Literal::Unit)], &["result"]),
            "errors.make" => {
                function(Some("errors"), vec![literal("category", Literal::Category), input("code", false), input("message", false)], &["err"])
            }
            "visa.open" => function(Some("visa"), vec![input("resource", true), input("err", false)], &["session", "err"]),
            "sound.beep" => function(Some("sound"), vec![input("err", false)], &[]),
            "array.repeat" => function(Some("array"), vec![input("item", true), input("count", true), input("err", false)], &["array", "err"]),
            "time.now" => function(Some("time"), vec![input("err", false)], &["timestamp", "err"]),
            "queue.new" => function(Some("queue"), vec![input("capacity", true), input("err", false)], &["queue", "err"]),
            "string.format" => function(Some("string"), vec![input("template", true), input("values", false)], &["text"]),
            "string.concat" => function(Some("string"), vec![input("first", true), Input { variadic: true, ..input("parts", false) }], &["text"]),
            // As `engine` describes them (#549): `element` is of kind element (appendix A).
            "ui.get" => function(Some("ui"), vec![element("element")], &["value"]),
            "ui.set" => function(Some("ui"), vec![element("element"), input("value", true)], &["value"]),
            "g" => function(None, vec![input("a", true), input("b", false)], &["r"]),
            "wait_for" => function(None, vec![element("stop"), input("n", false)], &["reads"]),
            "Point" => Lookup::Found(Callable {
                kind: Kind::Struct,
                library: None,
                inputs: vec![input("x", true), input("y", true)],
                outputs: vec!["Point".to_owned()],
                generics: 0,
            }),
            "Reading.Value" => Lookup::Found(Callable {
                kind: Kind::Variant,
                library: None,
                inputs: vec![input("", true)],
                outputs: vec!["Reading".to_owned()],
                generics: 0,
            }),
            _ => Lookup::Unknown(vec!["core.add".to_owned()]),
        }
    }

    fn errors(&self, file: &str, text: &str) -> Vec<Diagnostic> {
        let files = vec![SourceFile { shown: file.to_owned(), content: Content::Bytes(Cow::Owned(text.as_bytes().to_vec())) }];
        let root = LibrarySource { files, ..LibrarySource::new(String::new(), String::new(), Origin::Project) };
        let mut names = Interner::new();
        let mut report = check(root, &Nothing, &mut names, &Limits::default()).report;
        report.finish();
        report.diagnostics().iter().filter(|diagnostic| diagnostic.severity() == Severity::Error).cloned().collect()
    }

    fn template(&self, literal: &str) -> Result<Vec<String>, String> {
        labcraft_check::template_read(&labcraft_check::read_escapes(literal))
    }

    /// The libraries this table knows, `a.b` a sub-library of `a`: the longest prefix of the path that one names. What
    /// they hold, for a path whose first name is also a value: `serial.StopBits` and its variants, `visa.read`, the type
    /// `T` of `a.b` and its variant `V`; `file` holds nothing named here.
    fn library_of_path(&self, _: &str, path: &str, of_a_value: bool) -> Option<String> {
        const KNOWN: &[&str] = &["a", "a.b", "file", "serial", "visa"];
        const FOUND: &[&str] = &["serial.StopBits.One", "serial.StopBits.Two", "visa.read", "visa.Session", "a.b.T.V"];
        let names: Vec<&str> = path.split('.').collect();
        let library = (1..names.len())
            .rev()
            .map(|end| names.iter().take(end).copied().collect::<Vec<_>>().join("."))
            .find(|prefix| KNOWN.contains(&prefix.as_str()))?;
        (!of_a_value || FOUND.contains(&path)).then_some(library)
    }
}

pub(super) const FILE: &str = "f.lcf";

/// `labcraft 1`, then the rest.
pub(super) fn text(rest: &str) -> String {
    format!("labcraft 1\n\n{rest}")
}

pub(super) fn run(before: &str, op: Op) -> Result<Edited, EditError> {
    let mut files = Files::new();
    files.insert(FILE, before);
    apply(&files, &op, &Table, &Limits::default())
}

#[track_caller]
pub(super) fn gives(before: &str, op: Op, after: &str) -> Edited {
    let edited = run(&text(before), op).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(edited.texts.get(FILE).map(String::as_str), Some(text(after).as_str()));
    edited
}

#[track_caller]
pub(super) fn refused(before: &str, op: Op, code: &str) -> EditError {
    match run(&text(before), op) {
        Ok(edited) => panic!("{code} expected, got {edited:?}"),
        Err(error) => {
            assert_eq!(error.code, code, "{error:?}");
            error
        }
    }
}

fn add(call: &str) -> Op {
    Op::NodeAdd { file: FILE.to_owned(), call: call.to_owned(), at: None, name: None, into: None, within: Default::default() }
}

pub(super) fn connect(from: &str, to: &str) -> Op {
    Op::WireConnect {
        file: FILE.to_owned(),
        from: from.to_owned(),
        to: to.to_owned(),
        replace: false,
        accept_mismatch: false,
        arm: None,
        through: None,
    }
}

fn disconnect(wire: &str) -> Op {
    Op::WireDisconnect { file: FILE.to_owned(), wire: wire.to_owned(), arm: None, at: None }
}

pub(super) fn delete(nodes: &[&str]) -> Op {
    Op::NodeDelete { file: FILE.to_owned(), nodes: nodes.iter().map(|node| (*node).to_owned()).collect() }
}

const EMPTY: &str = "fn f(x: f64) -> (y: f64) {\n    y = x\n}\n";

// node.add

#[test]
fn a_node_is_named_from_its_function_when_its_output_says_nothing() {
    let edited = gives(EMPTY, add("core.add"), "use core\n\nfn f(x: f64) -> (y: f64) {\n    sum = core.add()\n    y = x\n}\n");
    assert_eq!(edited.names.get("node").map(String::as_str), Some("sum"));
    gives(EMPTY, add("core.abs"), "use core\n\nfn f(x: f64) -> (y: f64) {\n    abs = core.abs()\n    y = x\n}\n");
    // `core.div` gives a ratio, so that `quotient` is left to the integer division `core.quotient`.
    gives(EMPTY, add("core.div"), "use core\n\nfn f(x: f64) -> (y: f64) {\n    ratio = core.div()\n    y = x\n}\n");
    gives(EMPTY, add("core.quotient"), "use core\n\nfn f(x: f64) -> (y: f64) {\n    quotient = core.quotient()\n    y = x\n}\n");
}

#[test]
fn a_node_is_named_from_its_output_and_numbered_when_taken() {
    let before = "use time\n\nfn f(x: f64) -> (y: f64) {\n    timestamp, _ = time.now()\n    y = x\n}\n";
    gives(
        before,
        add("time.now"),
        "use time\n\nfn f(x: f64) -> (y: f64) {\n    timestamp, _ = time.now()\n    timestamp2, _ = time.now()\n    y = x\n}\n",
    );
    // An input and an output of the function are taken too, and so is a library that the file uses.
    gives(
        "fn f(sum: f64) -> (y: f64) {\n    y = sum\n}\n",
        add("core.add"),
        "use core\n\nfn f(sum: f64) -> (y: f64) {\n    sum2 = core.add()\n    y = sum\n}\n",
    );
}

#[test]
fn a_node_is_not_named_after_the_library_whose_use_the_command_adds() {
    // `array.repeat` names its output `array` (spec A.2), and the same command writes `use array`: a value cannot bear
    // the name of a library that its file imports (R-1, `LC2014`), so the node is numbered (N-14), as when the file
    // already imports it.
    let after = "use array\n\nfn f(x: f64) -> (y: f64) {\n    array2, _ = array.repeat()\n    y = x\n}\n";
    let edited = gives(EMPTY, add("array.repeat"), after);
    assert_eq!(edited.names.get("node").map(String::as_str), Some("array2"));
    gives("use array\n\nfn f(x: f64) -> (y: f64) {\n    y = x\n}\n", add("array.repeat"), after);
}

fn renamed_pairs(edited: &Edited) -> Vec<(&str, &str)> {
    edited.renamed.iter().map(|renamed| (renamed.from.as_str(), renamed.to.as_str())).collect()
}

#[test]
fn a_value_named_after_the_library_whose_use_the_command_adds_is_renamed() {
    // #317: `use array` makes the name `array` a library's (R-1, `LC2014`). The new node is numbered first (`array2`,
    // N-14), then the value takes the next free name, with its reader and its entries of `layout` (spec 11), and
    // `renamed` says so (commands.md 9.2, 9.3). Lines in the order of spec 5.2: `array2`, `array3`, then `y`.
    let before = "use core\n\nfn f(x: f64) -> (y: f64) {\n    array = core.abs(x)\n    y = array\n}\n\nlayout {\n    node array at (40, 80)\n    wire array -> y via (120, 80)\n}\n";
    let edited = gives(
        before,
        add("array.repeat"),
        "use array\nuse core\n\nfn f(x: f64) -> (y: f64) {\n    array2, _ = array.repeat()\n    array3 = core.abs(x)\n    y = array3\n}\n\nlayout {\n    node array3 at (40, 80)\n    wire array3 -> y via (120, 80)\n}\n",
    );
    assert_eq!(edited.names.get("node").map(String::as_str), Some("array2"));
    assert_eq!(renamed_pairs(&edited), [("array", "array3")]);
    // A file that imported the library already is not the command's doing: nothing more is renamed.
    let edited = gives(
        "use array\n\nfn f(x: f64) -> (y: f64) {\n    y = x\n}\n",
        add("array.repeat"),
        "use array\n\nfn f(x: f64) -> (y: f64) {\n    array2, _ = array.repeat()\n    y = x\n}\n",
    );
    assert!(edited.renamed.is_empty());
}

/// An error category is no value (R-1): `visa.timeout` stays when the value `visa` gives its name up to the library.
#[test]
fn a_value_renamed_for_a_library_leaves_the_category_of_its_name() {
    gives(
        "use core
use errors

fn f(x: f64) -> (made: error, y: f64) {
    visa = core.abs(x)
    made = errors.make(visa.timeout)
    y = core.abs(visa)
}
",
        add("visa.open"),
        "use core
use errors
use visa

fn f(x: f64) -> (made: error, y: f64) {
    made = errors.make(visa.timeout)
    session, _ = visa.open()
    visa2 = core.abs(x)
    y = core.abs(visa2)
}
",
    );
}

#[test]
fn a_carry_and_the_outer_value_that_it_hides_take_the_same_new_name() {
    // The outer `visa` and the carry `visa` that hides it in the loop (R-3) both become `visa2`: the initial value still
    // reads the outer one, the `next` line and the reader in the body the carry. `visa2` is ready before `total`, which
    // reads it (spec 5.2).
    let before = "use core\n\nfn f(x: f64, xs: [f64]) -> (y: f64) {\n    visa = core.abs(x)\n    total = for item in xs, carry visa = visa {\n        next visa = core.add(visa, item)\n    }\n    y = total\n}\n";
    let edited = gives(
        before,
        add("visa.open"),
        "use core\nuse visa\n\nfn f(x: f64, xs: [f64]) -> (y: f64) {\n    session, _ = visa.open()\n    visa2 = core.abs(x)\n    total = for item in xs, carry visa2 = visa2 {\n        next visa2 = core.add(visa2, item)\n    }\n    y = total\n}\n",
    );
    assert_eq!(renamed_pairs(&edited), [("visa", "visa2")]);
}

#[test]
fn an_in_clause_and_a_pattern_named_after_the_library_are_renamed() {
    gives(
        "use core\n\nfn f(xs: [f64]) -> (y: [f64]) {\n    y = for visa in xs {\n        a = core.abs(visa)\n        collect a\n    }\n}\n",
        add("visa.open"),
        "use core\nuse visa\n\nfn f(xs: [f64]) -> (y: [f64]) {\n    session, _ = visa.open()\n    y = for visa2 in xs {\n        a = core.abs(visa2)\n        collect a\n    }\n}\n",
    );
    gives(
        "fn f(r: Reading) -> (y: f64) {\n    y = match r {\n        Reading.Value(visa) => yield visa\n        Reading.Missing => yield 0.0\n    }\n}\n",
        add("visa.open"),
        "use visa\n\nfn f(r: Reading) -> (y: f64) {\n    session, _ = visa.open()\n    y = match r {\n        Reading.Value(visa2) => yield visa2\n        Reading.Missing => yield 0.0\n    }\n}\n",
    );
}

#[test]
fn an_input_or_an_output_named_after_the_library_refuses_the_command() {
    // Renaming a terminal would change the callers: the command writes nothing, and `signature.rename` comes first
    // (decision of the owner, 2026-11-23).
    let error = refused("fn f(visa: f64) -> (y: f64) {\n    y = visa\n}\n", add("visa.open"), "name.taken");
    assert!(error.message.contains("an input") && error.message.contains("signature.rename"), "{}", error.message);
    let error = refused("fn f(x: f64) -> (visa: f64) {\n    visa = x\n}\n", add("visa.open"), "name.taken");
    assert!(error.message.contains("an output"), "{}", error.message);
}

#[test]
fn a_node_into_a_wire_renames_the_value_named_after_its_library_last() {
    // The wire is judged as the caller names it, `core -> b.a`; then the value `core` takes the next free name, once the
    // node is in. Lines in the order of their wires (spec 5.2).
    let before = "fn f(x: f64) -> (y: f64) {\n    core = g(x)\n    b = g(core)\n    y = b\n}\n";
    let edited = gives(
        before,
        into("core.abs", "core -> b.a"),
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    core2 = g(x)\n    abs = core.abs(core2)\n    b = g(abs)\n    y = b\n}\n",
    );
    assert_eq!(edited.names.get("node").map(String::as_str), Some("abs"));
    assert_eq!(renamed_pairs(&edited), [("core", "core2")]);
}

#[test]
fn a_node_names_its_first_output_and_leaves_the_others() {
    gives(EMPTY, add("visa.open"), "use visa\n\nfn f(x: f64) -> (y: f64) {\n    session, _ = visa.open()\n    y = x\n}\n");
}

#[test]
fn a_node_without_outputs_gets_a_label() {
    let edited = gives(EMPTY, add("sound.beep"), "use sound\n\nfn f(x: f64) -> (y: f64) {\n    #beep: sound.beep()\n    y = x\n}\n");
    assert_eq!(edited.names.get("node").map(String::as_str), Some("#beep"));
}

#[test]
fn a_construction_gets_a_hole_for_each_value() {
    gives(EMPTY, add("Point"), "fn f(x: f64) -> (y: f64) {\n    point = Point { x: ?, y: ? }\n    y = x\n}\n");
    gives(EMPTY, add("Reading.Value"), "fn f(x: f64) -> (y: f64) {\n    reading = Reading.Value(?)\n    y = x\n}\n");
}

#[test]
fn string_format_is_written_with_the_empty_template() {
    gives(EMPTY, add("string.format"), "use string\n\nfn f(x: f64) -> (y: f64) {\n    text = string.format(\"\")\n    y = x\n}\n");
}

#[test]
fn a_node_given_a_place_is_fixed_there() {
    let op = Op::NodeAdd {
        file: FILE.to_owned(),
        call: "core.add".to_owned(),
        at: Some(Point { x: 40, y: -80 }),
        name: Some("total".to_owned()),
        into: None,
        within: Default::default(),
    };
    gives(EMPTY, op, "use core\n\nfn f(x: f64) -> (y: f64) {\n    total = core.add()\n    y = x\n}\n\nlayout {\n    node total at (40, -80)\n}\n");
}

#[test]
fn node_add_refuses_what_it_cannot_name() {
    let named = |name: &str| Op::NodeAdd {
        file: FILE.to_owned(),
        call: "core.add".to_owned(),
        at: None,
        name: Some(name.to_owned()),
        into: None,
        within: Default::default(),
    };
    refused(EMPTY, named("x"), "name.taken");
    refused(EMPTY, named("match"), "name.invalid");
    refused(EMPTY, named("2x"), "name.invalid");
    let error = refused(EMPTY, add("core.ad"), "edit.unknown");
    assert_eq!(error.expected, ["core.add"]);
    refused(EMPTY, add("core..add"), "params.invalid");
    let far = Op::NodeAdd {
        file: FILE.to_owned(),
        call: "core.add".to_owned(),
        at: Some(Point { x: 1_000_001, y: 0 }),
        name: None,
        into: None,
        within: Default::default(),
    };
    refused(EMPTY, far, "params.invalid");
}

#[test]
fn a_file_that_does_not_parse_is_not_edited() {
    let error = run(&text("fn f( {\n"), add("core.add")).err();
    assert_eq!(error.map(|error| error.code), Some("file.unparsed"));
    assert_eq!(run("labcraft 1\n\ntype T = f64\n", add("core.add")).err().map(|error| error.code), Some("params.invalid"));
}

#[test]
fn a_text_that_was_not_canonical_comes_out_canonical() {
    gives(
        "fn f(x: f64) -> (y: f64) {\n  y   =   x\n}\n",
        add("core.add"),
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    sum = core.add()\n    y = x\n}\n",
    );
}

// constant.add

fn constant(value: &str) -> Op {
    Op::ConstantAdd { file: FILE.to_owned(), value: value.to_owned(), at: None, name: None, within: Default::default() }
}

#[test]
fn a_constant_is_a_named_line() {
    gives(EMPTY, constant("240 V"), "fn f(x: f64) -> (y: f64) {\n    constant = 240 V\n    y = x\n}\n");
    gives(EMPTY, constant("Verdict.Pass"), "fn f(x: f64) -> (y: f64) {\n    constant = Verdict.Pass\n    y = x\n}\n");
    gives(EMPTY, constant("[1, 2]"), "fn f(x: f64) -> (y: f64) {\n    constant = [1, 2]\n    y = x\n}\n");
    let named = Op::ConstantAdd {
        file: FILE.to_owned(),
        value: "\"MEAS?\"".to_owned(),
        at: None,
        name: Some("query".to_owned()),
        within: Default::default(),
    };
    gives(EMPTY, named, "fn f(x: f64) -> (y: f64) {\n    query = \"MEAS?\"\n    y = x\n}\n");
}

#[test]
fn a_constant_is_one_constant_of_the_language() {
    refused(EMPTY, constant("x"), "params.invalid");
    refused(EMPTY, constant("1 +"), "params.invalid");
    refused(EMPTY, constant("1\n    z = 2"), "params.invalid");
    refused(EMPTY, constant("Point { x: 1, y: 2 }"), "params.invalid");
}

/// Commands.md 9.11: `constant.add` takes a function reference too (`measure = one`, spec 4). A function of the library of
/// the file is named bare (`g` of the table), one of another library by its qualified name, which brings its `use`
/// (commands.md 9.2: `visa` in `visa.read`). Written by hand from those, spec 5.1 and 5.2 (the `use` lines first), and
/// N-14 for the name `constant`.
#[test]
fn a_constant_can_be_a_function_reference() {
    gives(EMPTY, constant("g"), "fn f(x: f64) -> (y: f64) {\n    constant = g\n    y = x\n}\n");
    gives(EMPTY, constant(" g "), "fn f(x: f64) -> (y: f64) {\n    constant = g\n    y = x\n}\n");
    gives(EMPTY, constant("visa.read"), "use visa\n\nfn f(x: f64) -> (y: f64) {\n    constant = visa.read\n    y = x\n}\n");
    let named =
        Op::ConstantAdd { file: FILE.to_owned(), value: "g".to_owned(), at: None, name: Some("measure".to_owned()), within: Default::default() };
    gives(EMPTY, named, "fn f(x: f64) -> (y: f64) {\n    measure = g\n    y = x\n}\n");
}

/// A bare name that is no function keeps its refusal: a value of the function (an input, a line), which comes first as
/// the check reads a name (a value can bear the name of a function), a name of nothing, and a struct type.
#[test]
fn a_bare_name_that_is_no_function_is_no_constant() {
    refused(EMPTY, constant("x"), "params.invalid");
    refused(EMPTY, constant("nowhere"), "params.invalid");
    refused(EMPTY, constant("Point"), "params.invalid");
    refused("fn f(g: f64) -> (y: f64) {\n    y = g\n}\n", constant("g"), "params.invalid");
    refused("fn f(x: f64) -> (y: f64) {\n    g = x\n    y = g\n}\n", constant("g"), "params.invalid");
}

// node.add with `into` (commands.md 6.7; decision of the owner, 2026-11-17): the value enters the first input that takes
// it, and the first output that the reader takes goes where the wire went; the lines in the order of spec 5.2.

fn into(call: &str, wire: &str) -> Op {
    Op::NodeAdd { file: FILE.to_owned(), call: call.to_owned(), at: None, name: None, into: Some(wire.to_owned()), within: Default::default() }
}

#[test]
fn a_node_goes_into_a_wire_between_two_nodes() {
    let edited = gives(
        TWO,
        into("core.abs", "a -> b.a"),
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(x, 1)\n    abs = core.abs(a)\n    b = core.mul(abs, 2)\n    y = b\n}\n",
    );
    assert_eq!(edited.names.get("node").map(String::as_str), Some("abs"));
    // A wire named without its input, when one wire joins the two; the name of the node numbered when taken.
    gives(
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    abs = core.abs(x)\n    y = abs\n}\n",
        into("core.abs", "x -> abs"),
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    abs2 = core.abs(x)\n    abs = core.abs(abs2)\n    y = abs\n}\n",
    );
}

#[test]
fn a_node_into_the_wire_of_an_output_takes_the_name_of_the_output() {
    // Wiring another node to an output bound by name folds the new one (notation 2.4).
    gives(
        TWO,
        into("core.abs", "b -> y"),
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(x, 1)\n    b = core.mul(a, 2)\n    y = core.abs(b)\n}\n",
    );
}

#[test]
fn a_ui_set_into_a_wire_takes_the_value_and_leaves_its_element_out() {
    // The element names an element: no wire gives it (#549), so the value enters `value`. The element is left out, and
    // `value` named (commands.md 9.1: an input left out is left out, a hole only before a positional argument).
    gives(
        "fn f(x: bool) -> (y: bool) {\n    y = x\n}\n",
        into("ui.set", "x -> y"),
        "use ui\n\nfn f(x: bool) -> (y: bool) {\n    y = ui.set(value: x)\n}\n",
    );
}

#[test]
fn an_errors_make_into_a_wire_takes_the_code_and_leaves_its_category_out() {
    // The category is text of the call (R-1): no wire gives it, so the value enters `code`, named as the `value` of `ui.set`
    // above, and the new line is before the one that reads it (spec 5.2).
    gives(
        "fn f(x: i32) -> (y: f64) {\n    b = g(x)\n    y = b\n}\n",
        into("errors.make", "x -> b.a"),
        "use errors\n\nfn f(x: i32) -> (y: f64) {\n    err = errors.make(code: x)\n    b = g(err)\n    y = b\n}\n",
    );
}

#[test]
fn a_node_that_nothing_fits_goes_into_no_wire() {
    // No input takes the value, no output goes where it went: nothing is written.
    refused(TWO, into("time.now", "a -> b.a"), "params.invalid");
    refused(TWO, into("sound.beep", "a -> b.a"), "params.invalid");
    refused(TWO, into("core.abs", "a -> nothing"), "edit.unknown");
    refused(TWO, into("visa.nothing", "a -> b.a"), "edit.unknown");
}

// node.delete

pub(super) const TWO: &str = "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(x, 1)\n    b = core.mul(a, 2)\n    y = b\n}\n";

#[test]
fn a_positional_input_before_another_gets_a_hole() {
    gives(TWO, delete(&["a"]), "use core\n\nfn f(x: f64) -> (y: f64) {\n    b = core.mul(?, 2)\n    y = b\n}\n");
}

#[test]
fn the_last_positional_input_and_a_named_one_are_left_out() {
    let before = "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(x, 1)\n    b = core.mul(2, a)\n    c = g(1, b: a)\n    y = b\n}\n";
    gives(before, delete(&["a"]), "use core\n\nfn f(x: f64) -> (y: f64) {\n    b = core.mul(2)\n    c = g(1)\n    y = b\n}\n");
}

#[test]
fn an_output_that_a_deleted_node_gave_loses_its_value() {
    gives(TWO, delete(&["b"]), "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(x, 1)\n    y = ?\n}\n");
    let bound = "use core\n\nfn f(x: f64) -> (y: f64) {\n    y = core.add(x, 1)\n}\n";
    gives(bound, delete(&["y"]), "use core\n\nfn f(x: f64) -> (y: f64) {}\n");
}

#[test]
fn a_deleted_node_leaves_the_after_of_the_others() {
    let before = "use sound\nuse time\n\nfn f(x: f64) -> (t: timestamp) {\n    #beep: sound.beep()\n    a, _ = time.now()\n    t, _ = time.now(after: (a, #beep))\n}\n";
    gives(
        before,
        delete(&["a"]),
        "use sound\nuse time\n\nfn f(x: f64) -> (t: timestamp) {\n    #beep: sound.beep()\n    t, _ = time.now(after: #beep)\n}\n",
    );
    gives(before, delete(&["a", "#beep"]), "use sound\nuse time\n\nfn f(x: f64) -> (t: timestamp) {\n    t, _ = time.now()\n}\n");
}

/// In every call, not only the first, the `after:` that names the deleted value goes, and so does the argument that reads the
/// value.
#[test]
fn a_deleted_node_leaves_the_after_of_every_call() {
    gives(
        "use core\n\nfn f(x: f64) -> (y: f64, z: f64) {\n    v = core.abs(x)\n    s = core.add(after: v, b: v, a: x)\n    t = core.mul(after: v, b: v, a: x)\n    y = s\n    z = t\n}\n",
        delete(&["v"]),
        "use core\n\nfn f(x: f64) -> (y: f64, z: f64) {\n    s = core.add(a: x)\n    t = core.mul(a: x)\n    y = s\n    z = t\n}\n",
    );
}

/// The notifier that an arm waits on (spec 6.5): its source has no hole, and the arm is not deleted with it, so the delete
/// is refused (decision of the owner, 2026-12-09, #665); deleted with its `events`, it goes.
#[test]
fn a_notifier_that_an_arm_waits_on_is_deleted_with_its_events_only() {
    let before = "use notifier

fn f() -> (y: bool) {
    quit = notifier.new(initial: false)
    y = events {
        quit(q) => yield q
        stop => yield true
    }
}

panel {
    control stop: button
}
";
    let error = refused(before, delete(&["quit"]), "params.invalid");
    assert_eq!(error.parameter, Some("nodes"));
    assert!(error.message.contains("`quit(q)`") && error.message.contains("structure.remove_part"), "{}", error.message);
    gives(
        before,
        delete(&["quit", "y"]),
        "use notifier

fn f() -> (y: bool) {}

panel {
    control stop: button
}
",
    );
}

#[test]
fn a_deleted_node_takes_its_entries_of_layout() {
    let before = "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(x, 1)\n    b = core.mul(a, 2)\n    y = b\n}\n\nlayout {\n    node a at (40, 80)\n    node b at (200, 80)\n    wire a -> b via (120, 80)\n}\n";
    gives(
        before,
        delete(&["a"]),
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    b = core.mul(?, 2)\n    y = b\n}\n\nlayout {\n    node b at (200, 80)\n}\n",
    );
    gives(before, delete(&["a", "b"]), "use core\n\nfn f(x: f64) -> (y: f64) {\n    y = ?\n}\n");
}

#[test]
fn a_structure_goes_with_all_it_holds() {
    let before = "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {\n    m = match c {\n        true => {\n            d = core.add(x, 1)\n            yield d\n        }\n        false => yield x\n    }\n    y = core.abs(m)\n}\n";
    gives(before, delete(&["m"]), "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {\n    y = core.abs()\n}\n");
    // A node inside an arm: its readers in the arm get a hole, a yield cannot leave one out.
    gives(
        before,
        delete(&["d"]),
        "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {\n    m = match c {\n        true => yield ?\n        false => yield x\n    }\n    y = core.abs(m)\n}\n",
    );
}

#[test]
fn node_delete_names_what_it_does_not_find() {
    let error = refused(TWO, delete(&["aa"]), "edit.unknown");
    assert_eq!(error.expected.first().map(String::as_str), Some("a"));
    refused(TWO, delete(&[]), "params.invalid");
    let twice = "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {\n    m = match c {\n        true => {\n            d = core.add(x, 1)\n            yield d\n        }\n        false => {\n            d = core.add(x, 2)\n            yield d\n        }\n    }\n    y = m\n}\n";
    refused(twice, delete(&["d"]), "edit.ambiguous");
}

/// A value `power` beside the error category `power.overload` (R-1), and a value `V` beside the unit `[V]` (R-5).
pub(super) const NAMESAKES: &str = "use core
use errors

fn f(raw: f64) -> (made: error, v: f64[V], y: f64) {
    V = core.abs(raw)
    power = core.abs(raw)
    made = errors.make(power.overload)
    v = core.with_unit(raw, [V])
    y = core.add(V, power)
}
";

/// The same names in the arms of a `match`, by name and by position, beside reads of the two values.
pub(super) const NAMESAKES_IN_ARMS: &str = "use core
use errors

fn f(raw: f64, c: bool) -> (made: error, v: f64[V]) {
    V = core.abs(raw)
    power = core.abs(raw)
    made, v = match c {
        true => {
            e = errors.make(category: power.overload)
            w = core.with_unit(x: power, unit: [V])
            yield (e, w)
        }
        false => {
            e = errors.make(power.trip)
            w = core.with_unit(V, [V])
            yield (e, w)
        }
    }
}
";

/// `[V]`, an array of one value (R-5), and `power.low`, a field, given to parameters that take values and to a function
/// that nothing declares (`lost`), beside the unit `[V]`.
pub(super) const READS_BESIDE_A_UNIT: &str = "use core

fn f(raw: f64) -> (y: f64) {
    V = core.abs(raw)
    power = core.abs(raw)
    r = g([V], power.low)
    s = lost([V], power.low)
    v = core.with_unit(raw, [V])
    y = raw
}
";

/// Commands.md 6.7: only an input that the deleted node fed is unwired, and no node feeds a category or a unit (R-1, R-5).
/// The lines are in the order of spec 5.2, where a name that no line binds makes no line wait.
#[test]
fn a_deleted_node_leaves_the_category_and_the_unit_of_its_name() {
    gives(
        NAMESAKES,
        delete(&["power"]),
        "use core
use errors

fn f(raw: f64) -> (made: error, v: f64[V], y: f64) {
    V = core.abs(raw)
    made = errors.make(power.overload)
    v = core.with_unit(raw, [V])
    y = core.add(V)
}
",
    );
    gives(
        NAMESAKES,
        delete(&["V"]),
        "use core
use errors

fn f(raw: f64) -> (made: error, v: f64[V], y: f64) {
    power = core.abs(raw)
    made = errors.make(power.overload)
    v = core.with_unit(raw, [V])
    y = core.add(?, power)
}
",
    );
}

#[test]
fn a_deleted_node_leaves_the_category_and_the_unit_of_its_name_in_an_arm() {
    gives(
        NAMESAKES_IN_ARMS,
        delete(&["power"]),
        "use core
use errors

fn f(raw: f64, c: bool) -> (made: error, v: f64[V]) {
    V = core.abs(raw)
    made, v = match c {
        true => {
            e = errors.make(category: power.overload)
            w = core.with_unit(unit: [V])
            yield (e, w)
        }
        false => {
            e = errors.make(power.trip)
            w = core.with_unit(V, [V])
            yield (e, w)
        }
    }
}
",
    );
    gives(
        NAMESAKES_IN_ARMS,
        delete(&["V"]),
        "use core
use errors

fn f(raw: f64, c: bool) -> (made: error, v: f64[V]) {
    power = core.abs(raw)
    made, v = match c {
        true => {
            e = errors.make(category: power.overload)
            w = core.with_unit(x: power, unit: [V])
            yield (e, w)
        }
        false => {
            e = errors.make(power.trip)
            w = core.with_unit(?, [V])
            yield (e, w)
        }
    }
}
",
    );
}

#[test]
fn a_deleted_node_is_taken_out_of_an_array_and_of_a_field_beside_a_unit() {
    gives(
        READS_BESIDE_A_UNIT,
        delete(&["V"]),
        "use core

fn f(raw: f64) -> (y: f64) {
    power = core.abs(raw)
    r = g(?, power.low)
    s = lost(?, power.low)
    v = core.with_unit(raw, [V])
    y = raw
}
",
    );
    gives(
        READS_BESIDE_A_UNIT,
        delete(&["power"]),
        "use core

fn f(raw: f64) -> (y: f64) {
    V = core.abs(raw)
    r = g([V])
    s = lost([V], ?)
    v = core.with_unit(raw, [V])
    y = raw
}
",
    );
}

/// R-1: `ui.get(y)` names the element `y`, even though the output `y` has the same name, so the node that gave the output
/// feeds nothing there. The node fed `z`, which loses it (9.1).
#[test]
fn a_deleted_node_leaves_the_element_of_its_name() {
    gives(
        "use core
use ui

fn f(x: f64) -> (y: f64, seen: f64, z: f64) {
    y = core.abs(x)
    seen = ui.get(y)
    z = core.add(x, y)
}

panel {
    indicator y: numeric
}
",
        delete(&["y"]),
        "use core
use ui

fn f(x: f64) -> (y: f64, seen: f64, z: f64) {
    seen = ui.get(y)
    z = core.add(x)
}

panel {
    indicator y: numeric
}
",
    );
}

// wire.connect

pub(super) const OPEN: &str = "use core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    s = core.add()\n    y = x\n}\n";

#[test]
fn a_wire_goes_by_position_when_it_can_and_by_name_otherwise() {
    gives(OPEN, connect("x", "s.a"), "use core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    s = core.add(x)\n    y = x\n}\n");
    gives(OPEN, connect("z", "s.b"), "use core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    s = core.add(b: z)\n    y = x\n}\n");
    let half = "use core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    s = core.add(x)\n    y = x\n}\n";
    gives(half, connect("z", "s.b"), "use core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    s = core.add(x, z)\n    y = x\n}\n");
}

#[test]
fn a_wire_fills_a_hole() {
    let holed = "use core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    s = core.add(?, z)\n    y = x\n}\n";
    gives(holed, connect("x", "s.a"), "use core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    s = core.add(x, z)\n    y = x\n}\n");
    let point = "fn f(x: f64, z: f64) -> (y: f64) {\n    p = Point { x: ?, y: ? }\n    y = x\n}\n";
    gives(point, connect("z", "p.y"), "fn f(x: f64, z: f64) -> (y: f64) {\n    p = Point { x: ?, y: z }\n    y = x\n}\n");
    let variant = "fn f(x: f64, z: f64) -> (y: f64) {\n    r = Reading.Value(?)\n    y = x\n}\n";
    gives(variant, connect("z", "r.0"), "fn f(x: f64, z: f64) -> (y: f64) {\n    r = Reading.Value(z)\n    y = x\n}\n");
}

#[test]
fn an_occupied_input_is_replaced_only_when_asked() {
    let full =
        "use core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    s = core.add(x, 1)\n    y = x\n}\n\nlayout {\n    wire x -> s.a via (10, 10)\n}\n";
    let error = refused(full, connect("z", "s.a"), "wire.occupied");
    assert!(error.message.contains("`x`"), "{}", error.message);
    refused(full, connect("z", "s.b"), "wire.occupied");
    let op = Op::WireConnect {
        file: FILE.to_owned(),
        from: "z".to_owned(),
        to: "s.a".to_owned(),
        replace: true,
        accept_mismatch: false,
        arm: None,
        through: None,
    };
    gives(full, op, "use core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    s = core.add(z, 1)\n    y = x\n}\n");
}

#[test]
fn a_wire_of_the_wrong_type_is_refused_unless_accepted() {
    let before = "use core\n\nfn f(x: f64, t: string) -> (y: f64) {\n    s = core.abs()\n    y = x\n}\n";
    let error = refused(before, connect("t", "s"), "wire.type_mismatch");
    assert!(error.message.contains("accept_mismatch"), "{}", error.message);
    let op = Op::WireConnect {
        file: FILE.to_owned(),
        from: "t".to_owned(),
        to: "s".to_owned(),
        replace: false,
        accept_mismatch: true,
        arm: None,
        through: None,
    };
    gives(before, op, "use core\n\nfn f(x: f64, t: string) -> (y: f64) {\n    s = core.abs(t)\n    y = x\n}\n");
}

#[test]
fn a_wire_that_closes_a_cycle_is_refused() {
    let before = "use core\n\nfn f(x: f64) -> (y: f64) {\n    s = core.add(x)\n    t = core.mul(s, 2)\n    y = t\n}\n";
    refused(before, connect("t", "s.b"), "wire.cycle");
    refused(before, connect("s", "s.b"), "wire.cycle");
}

#[test]
fn a_shadowed_name_in_a_sub_body_does_not_falsely_report_a_cycle() {
    // R-3: `a` bound inside the `true` arm hides the outer line `a`, so wiring `y` into `c.x` closes no cycle (#897).
    let before = "\
use core

fn f(raw: f64, ok: bool) -> (y: f64, z: f64) {
    c = core.abs(raw)
    a = core.abs(c)
    y = match ok {
        true => {
            a = core.abs(raw)
            b = core.abs(a)
            yield b
        }
        false => yield raw
    }
    z = core.abs(a)
}
";
    let expected = "\
use core

fn f(raw: f64, ok: bool) -> (y: f64, z: f64) {
    y = match ok {
        true => {
            a = core.abs(raw)
            b = core.abs(a)
            yield b
        }
        false => yield raw
    }
    c = core.abs(y)
    a = core.abs(c)
    z = core.abs(a)
}
";
    let op =
        Op::WireConnect { file: FILE.into(), from: "y".into(), to: "c.x".into(), arm: None, replace: true, accept_mismatch: false, through: None };
    gives(before, op.clone(), expected);

    // Without the inner binding, `b = core.abs(a)` reads the outer `a` and truly closes a cycle.
    let real_cycle = "\
use core

fn f(raw: f64, ok: bool) -> (y: f64, z: f64) {
    c = core.abs(raw)
    a = core.abs(c)
    y = match ok {
        true => {
            b = core.abs(a)
            yield b
        }
        false => yield raw
    }
    z = core.abs(a)
}
";
    refused(real_cycle, op, "wire.cycle");

    let file_of = |body: &str| format!("labcraft 1\n\n{body}");

    // `node.reframe` into an arm that binds `a` does not falsely see a cycle through outer `a`.
    let reframe_before = file_of(
        "\
use core

fn f(raw: f64, ok: bool) -> (y: f64, z: f64) {
    m = core.abs(raw)
    y = match ok {
        true => {
            a = core.abs(raw)
            b = core.abs(a)
            yield b
        }
        false => yield raw
    }
    a = core.abs(y)
    z = core.abs(a)
}
",
    );
    let reframe_op = Op::NodeReframe {
        file: FILE.into(),
        nodes: vec!["m".into()],
        within: crate::Within { inside: Some("y".into()), arm: Some("true".into()) },
        at: None,
        through: std::collections::BTreeMap::new(),
    };
    run(&reframe_before, reframe_op).unwrap_or_else(|error| panic!("reframe: {error:?}"));

    // `structure.surround` around a structure whose arm shadows `a` succeeds when outer `a` reads it.
    let surround_before = file_of(
        "\
use core

fn f(raw: f64, ok: bool) -> (y: f64, z: f64) {
    y = match ok {
        true => {
            a = core.abs(raw)
            b = core.abs(a)
            yield b
        }
        false => yield raw
    }
    a = core.abs(y)
    z = core.abs(a)
}
",
    );
    let surround_op = Op::StructureSurround {
        file: FILE.into(),
        kind: crate::StructureKind::Match,
        nodes: vec!["y".into()],
        selector: Some("ok".into()),
        over: None,
        arm: None,
        within: crate::Within::default(),
        at: None,
        size: None,
    };
    run(&surround_before, surround_op).unwrap_or_else(|error| panic!("surround: {error:?}"));

    // `structure.add_collect` of a value `m` whose arm shadows an outer line `a` depending on the loop.
    let collect_before = file_of(
        "\
use core

fn f(xs: array<f64>, ok: bool) -> (ys: array<f64>, z: f64) {
    ys = for x in xs {
        m = match ok {
            true => {
                a = core.abs(x)
                b = core.abs(a)
                yield b
            }
            false => yield x
        }
        collect x
    }
    a = core.abs(ys)
    z = core.abs(a)
}
",
    );
    let collect_op = Op::StructureAddCollect { file: FILE.into(), structure: "ys".into(), value: "m".into(), name: None, y: None };
    run(&collect_before, collect_op).unwrap_or_else(|error| panic!("add_collect: {error:?}"));

    // `function.extract` of nodes reading a value whose arm shadows an outer `a`.
    let extract_before = file_of(
        "\
use core

fn f(raw: f64, ok: bool) -> (z: f64) {
    y = match ok {
        true => {
            a = core.abs(raw)
            b = core.abs(a)
            yield b
        }
        false => yield raw
    }
    a = core.abs(y)
    w = core.abs(y)
    z = core.add(a, w)
}
",
    );
    let mut files = Files::new();
    files.insert(FILE, &extract_before);
    let judge = structures::typed(&[
        ("raw", crate::TypeKind::Other),
        ("ok", crate::TypeKind::Bool),
        ("y", crate::TypeKind::Other),
        ("w", crate::TypeKind::Other),
        ("a", crate::TypeKind::Other),
    ]);
    let extracted = crate::extract(&files, FILE, &["y".into(), "w".into()], "helper", "helper.lcf", &judge, &Limits::default());
    assert!(extracted.is_ok(), "extract: {extracted:?}");

    // A head-bound name (`for a in ...`) also hides an outer line `a`.
    let head_before = file_of(
        "\
use core

fn f(raw: f64, xs: array<f64>) -> (y: f64, z: f64) {
    c = core.abs(raw)
    a = core.abs(c)
    y = for a in xs {
        b = core.abs(a)
        last b
    }
    z = core.abs(a)
}
",
    );
    let head_op =
        Op::WireConnect { file: FILE.into(), from: "y".into(), to: "c.x".into(), arm: None, replace: true, accept_mismatch: false, through: None };
    run(&head_before, head_op).unwrap_or_else(|error| panic!("head-bound: {error:?}"));

    // An arm that yields a name bound by a line of the arm reads the arm's binding, not the outer line of the same name.
    let yield_local_before = file_of(
        "\
use core

fn f(raw: f64, ok: bool) -> (y: f64, z: f64) {
    c = core.abs(raw)
    a = core.abs(c)
    y = match ok {
        true => {
            a = core.abs(raw)
            yield a
        }
        false => yield raw
    }
    z = core.abs(a)
}
",
    );
    let yield_local_op =
        Op::WireConnect { file: FILE.into(), from: "y".into(), to: "c.x".into(), arm: None, replace: true, accept_mismatch: false, through: None };
    run(&yield_local_before, yield_local_op).unwrap_or_else(|error| panic!("yield-local: {error:?}"));

    // An arm that yields a name bound by its pattern (`err(e) => yield e`) also hides an outer value `e`.
    let yield_pattern_before = file_of(
        "\
use queue

fn f(err_in: error, r: result<f64, error>) -> (y: error, z: error) {
    _, c = queue.new(1, err_in)
    e = c
    y = handle r {
        ok(v) => yield none
        err(e) => yield e
    }
    z = e
}
",
    );
    let yield_pattern_op =
        Op::WireConnect { file: FILE.into(), from: "y".into(), to: "c.err".into(), arm: None, replace: true, accept_mismatch: false, through: None };
    run(&yield_pattern_before, yield_pattern_op).unwrap_or_else(|error| panic!("yield-pattern: {error:?}"));

    // A label `#a` inside an arm hides only a label, never the outer value `a`: wiring `y` back into `c.x` is a real cycle.
    let label_cycle_before = "\
use core

fn f(raw: f64, ok: bool) -> (y: f64, z: f64) {
    c = core.abs(raw)
    a = core.abs(c)
    y = match ok {
        true => {
            #a: b = core.abs(a)
            yield b
        }
        false => yield raw
    }
    z = core.abs(a)
}
";
    let label_cycle_op =
        Op::WireConnect { file: FILE.into(), from: "y".into(), to: "c.x".into(), arm: None, replace: true, accept_mismatch: false, through: None };
    refused(label_cycle_before, label_cycle_op, "wire.cycle");
}

#[test]
fn a_wire_reaches_only_what_its_input_sees() {
    let before = "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {\n    m = match c {\n        true => {\n            d = core.add(x, 1)\n            yield d\n        }\n        false => yield x\n    }\n    n = for v in [1.0, 2.0] {\n        w = core.abs(v)\n        collect w\n    }\n    s = core.add()\n    y = m\n}\n";
    refused(before, connect("w", "s.a"), "wire.out_of_scope");
    refused(before, connect("nothing", "s.a"), "edit.unknown");
    // Out of an arm, a wire adds an output to the structure: that arm yields it, the other a hole (commands.md 6.7).
    let edited = gives(
        before,
        connect("d", "s.a"),
        "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {\n    m, d2 = match c {\n        true => {\n            d = core.add(x, 1)\n            yield (d, d)\n        }\n        false => yield (x, ?)\n    }\n    n = for v in [1.0, 2.0] {\n        w = core.abs(v)\n        collect w\n    }\n    s = core.add(d2)\n    y = m\n}\n",
    );
    assert_eq!(edited.names.get("output").map(String::as_str), Some("d2"));
}

#[test]
fn an_unnamed_output_gets_a_name_when_wired() {
    let before = "use visa\n\nfn f(r: string) -> (y: f64, err: error) {\n    session, _ = visa.open(r)\n    y = 1.0\n}\n";
    let edited = gives(
        before,
        connect("session.err", "err"),
        "use visa\n\nfn f(r: string) -> (y: f64, err: error) {\n    session, err = visa.open(r)\n    y = 1.0\n}\n",
    );
    assert_eq!(edited.names.get("output").map(String::as_str), Some("err2"));
    assert_eq!(edited.renamed.first().map(|renamed| (renamed.from.as_str(), renamed.to.as_str())), Some(("err2", "err")));
}

#[test]
fn a_value_wired_to_an_output_takes_its_name() {
    let before = "use core\n\nfn f(x: f64) -> (y: f64) {\n    s = core.add(x, x)\n    t = core.abs(s)\n}\n\nlayout {\n    node s at (40, 40)\n}\n";
    // `t` reads `y` now, so `y` comes first (spec 5.2).
    let edited = gives(
        before,
        connect("s", "y"),
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    y = core.add(x, x)\n    t = core.abs(y)\n}\n\nlayout {\n    node y at (40, 40)\n}\n",
    );
    assert_eq!(edited.renamed.first().map(|renamed| (renamed.from.as_str(), renamed.to.as_str())), Some(("s", "y")));
    // An input is written `y = x`.
    gives("fn f(x: f64) -> (y: f64) {}\n", connect("x", "output y"), "fn f(x: f64) -> (y: f64) {\n    y = x\n}\n");
}

/// The value takes the name of the output with its readers, and an error category is none (R-1).
#[test]
fn a_value_wired_to_an_output_leaves_the_category_of_its_name() {
    gives(
        "use core
use errors

fn f(x: f64) -> (made: error, y: f64, z: f64) {
    power = core.abs(x)
    made = errors.make(power.overload)
    z = core.abs(power)
}
",
        connect("power", "y"),
        "use core
use errors

fn f(x: f64) -> (made: error, y: f64, z: f64) {
    made = errors.make(power.overload)
    y = core.abs(x)
    z = core.abs(y)
}
",
    );
}

/// Spec 5.2 orders the lines from the syntax alone: `[V]` reads `V`, though it is a unit (R-5). With `v` wired into `V`, the
/// two lines would wait for one another, and the body would have no canonical order.
#[test]
fn a_wire_that_closes_a_cycle_through_the_unit_of_its_name_is_refused() {
    let error = refused(
        "use core

fn f(raw: f64) -> (y: f64) {
    V = core.abs()
    v = core.with_unit(raw, [V])
    y = raw
}
",
        connect("v", "V.x"),
        "wire.cycle",
    );
    assert_eq!(error.parameter, Some("to"));
}

/// A wire to an output gives the value its name, and by the names alone `[V]` reads `V` (spec 5.2): `V` would wait for `b`,
/// which would wait for it. The refusal is of the text written, so it names no parameter.
#[test]
fn a_wire_to_an_output_that_closes_a_cycle_by_its_name_is_refused() {
    let before = "use core\n\nfn f(raw: f64) -> (V: f64[V], y: f64) {\n    b = core.with_unit(raw, [V])\n    a = core.abs(b)\n    y = core.unitless(a, [V])\n}\n";
    assert_eq!(refused(before, connect("a", "V"), "wire.cycle").parameter, None);
}

/// Reading `y` reads the output, which `y = x` gives (R-2). A value that reads it, itself, by an `after:` or in the body of its structure,
/// would take its name and read itself, which only a carry allows (spec 5.2, `LC4001`).
#[test]
fn a_wire_to_an_output_from_what_reads_it_is_a_cycle() {
    let replace = |from: &str| Op::WireConnect {
        file: FILE.to_owned(),
        from: from.to_owned(),
        to: "output y".to_owned(),
        replace: true,
        accept_mismatch: false,
        arm: None,
        through: None,
    };
    let of = |lines: &str| format!("use core\n\nfn f(x: f64, on: bool) -> (y: f64) {{\n{lines}}}\n");
    for lines in [
        "    y = x\n    s = core.add(y, x)\n",
        "    y = x\n    s = core.abs(x, after: y)\n",
        "    y = x\n    s = match on {\n        true => yield y\n        false => yield x\n    }\n",
        "    y = x\n    s = for i in 0..3 {\n        d = core.add(x, y)\n        last d\n    }\n",
        // Nothing gives `y` yet.
        "    s = core.add(y, x)\n",
    ] {
        assert_eq!(refused(&of(lines), replace("s"), "wire.cycle").parameter, Some("to"), "{lines}");
    }
    // The node that gives `y` takes back a name of its own, and `s` reads that one.
    gives(&of("    y = core.add(x, x)\n    s = core.abs(y)\n"), replace("s"), &of("    sum = core.add(x, x)\n    y = core.abs(sum)\n"));
    // The line that gave `y` stood before that of `s`.
    gives(&of("    y = x\n    s = core.abs(x)\n"), replace("s"), &of("    y = core.abs(x)\n"));
    // `[V]` reads no value (R-5), and the name of an input reads the input (R-2).
    gives(
        "use core\n\nfn f(raw: f64) -> (V: f64[V]) {\n    b = core.with_unit(raw, [V])\n}\n",
        connect("b", "V"),
        "use core\n\nfn f(raw: f64) -> (V: f64[V]) {\n    V = core.with_unit(raw, [V])\n}\n",
    );
    gives(
        "use core\n\nfn f(x: f64, y: f64) -> (y: f64) {\n    y = x\n    s = core.abs(y)\n}\n",
        replace("s"),
        "use core\n\nfn f(x: f64, y: f64) -> (y: f64) {\n    s = core.abs(y)\n    y = s\n}\n",
    );
}

#[test]
fn an_output_given_already_is_replaced_only_when_asked() {
    let before = "use core\n\nfn f(x: f64) -> (y: f64) {\n    s = core.abs(x)\n    y = core.add(x, x)\n}\n";
    // `y` is a node and an output: the bare name goes where the value goes, here the node, whose inputs are two.
    refused(before, connect("s", "y"), "edit.ambiguous");
    refused(before, connect("s", "output y"), "wire.occupied");
    let op = Op::WireConnect {
        file: FILE.to_owned(),
        from: "s".to_owned(),
        to: "output y".to_owned(),
        replace: true,
        accept_mismatch: false,
        arm: None,
        through: None,
    };
    gives(before, op, "use core\n\nfn f(x: f64) -> (y: f64) {\n    sum = core.add(x, x)\n    y = core.abs(x)\n}\n");
}

#[test]
fn a_variadic_value_is_positional() {
    let before = "use string\n\nfn f(a: string, b: string) -> (y: string) {\n    t = string.concat(first: a)\n    y = t\n}\n";
    gives(
        before,
        connect("b", "t.parts.0"),
        "use string\n\nfn f(a: string, b: string) -> (y: string) {\n    t = string.concat(a, b)\n    y = t\n}\n",
    );
    let empty = "use string\n\nfn f(a: string, b: string) -> (y: string) {\n    t = string.concat()\n    y = t\n}\n";
    gives(empty, connect("b", "t.parts.0"), "use string\n\nfn f(a: string, b: string) -> (y: string) {\n    t = string.concat(?, b)\n    y = t\n}\n");
}

#[test]
fn an_order_wire_goes_to_after() {
    let before = "use sound\nuse time\n\nfn f() -> (t: timestamp) {\n    #beep: sound.beep()\n    t, _ = time.now()\n}\n";
    gives(
        before,
        connect("#beep", "t.after"),
        "use sound\nuse time\n\nfn f() -> (t: timestamp) {\n    #beep: sound.beep()\n    t, _ = time.now(after: #beep)\n}\n",
    );
    refused(before, connect("#beep", "output t"), "params.invalid");
}

#[test]
fn the_template_of_a_format_takes_no_wire() {
    // Visual notation 2.6 and spec 5.4: the template is text written in the call, never a wire, whether the call gives it by
    // position, by name, or not yet.
    let by_position = "use string\n\nfn f(x: f64) -> (y: string) {\n    text = string.format(\"{v}\", v: x)\n    y = text\n}\n";
    let by_name = "use string\n\nfn f(x: f64) -> (y: string) {\n    text = string.format(v: x, template: \"{v}\")\n    y = text\n}\n";
    let missing = "use string\n\nfn f(x: f64) -> (y: string) {\n    text = string.format()\n    y = text\n}\n";
    for before in [by_position, by_name, missing] {
        for replace in [false, true] {
            let op = Op::WireConnect {
                file: FILE.to_owned(),
                from: "x".to_owned(),
                to: "text.template".to_owned(),
                replace,
                accept_mismatch: false,
                arm: None,
                through: None,
            };
            let error = refused(before, op, "params.invalid");
            assert_eq!(error.parameter, Some("to"), "{error:?}");
            assert!(error.message.contains("template") && error.message.contains("node.set_template"), "{error:?}");
        }
    }
}

// wire.disconnect

#[test]
fn an_input_unwired_is_left_out_or_gets_a_hole() {
    let before = "use core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    s = core.add(x, z)\n    y = s\n}\n";
    gives(before, disconnect("z -> s"), "use core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    s = core.add(x)\n    y = s\n}\n");
    gives(before, disconnect("x -> s.a"), "use core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    s = core.add(?, z)\n    y = s\n}\n");
    refused(before, disconnect("x -> s.b"), "edit.unknown");
    refused(before, disconnect("x s"), "params.invalid");
}

#[test]
fn a_value_that_reaches_a_node_twice_is_named_by_its_input() {
    let before = "use core\n\nfn f(x: f64) -> (y: f64) {\n    s = core.add(x, x)\n    y = s\n}\n";
    let error = refused(before, disconnect("x -> s"), "edit.ambiguous");
    assert_eq!(error.expected, ["x -> s.a", "x -> s.b"]);
}

#[test]
fn a_value_unwired_from_an_output_takes_back_the_name_of_its_node() {
    let before = "use core\n\nfn f(x: f64) -> (y: f64) {\n    y = core.add(x, x)\n}\n";
    let edited = gives(before, disconnect("y -> y"), "use core\n\nfn f(x: f64) -> (y: f64) {\n    sum = core.add(x, x)\n}\n");
    assert_eq!(edited.renamed.first().map(|renamed| (renamed.from.as_str(), renamed.to.as_str())), Some(("y", "sum")));
    gives("fn f(x: f64) -> (y: f64) {\n    y = x\n}\n", disconnect("x -> output y"), "fn f(x: f64) -> (y: f64) {}\n");
}

/// #1544 (diagram-editing.md 2.4): unwiring a value from the output whose name it carries promotes another output it
/// still gives (first in signature order), drops that alias line, updates readers and `layout`, and keeps the exception
/// for an output that is also an input when the value has other readers.
#[test]
fn a_value_unwired_from_one_of_its_outputs_takes_the_name_of_the_other() {
    let two = "use core\n\nfn check(raw: f64) -> (ok: f64, volts: f64, volts2: f64) {\n    volts2 = core.abs(raw)\n    ok = core.add(volts2, 1.0)\n    volts = volts2\n}\n";
    let edited = gives(
        two,
        disconnect("volts2 -> volts2"),
        "use core\n\nfn check(raw: f64) -> (ok: f64, volts: f64, volts2: f64) {\n    volts = core.abs(raw)\n    ok = core.add(volts, 1.0)\n}\n",
    );
    assert_eq!(edited.renamed.first().map(|renamed| (renamed.from.as_str(), renamed.to.as_str())), Some(("volts2", "volts")));
    // Unwiring the second name instead keeps the first name, as before.
    gives(
        two,
        disconnect("volts2 -> volts"),
        "use core\n\nfn check(raw: f64) -> (ok: f64, volts: f64, volts2: f64) {\n    volts2 = core.abs(raw)\n    ok = core.add(volts2, 1.0)\n}\n",
    );
    // With three outputs left, the first in signature order (`first`) becomes the node's name and `third` stays an alias.
    let three = "use core\n\nfn f(raw: f64) -> (first: f64, second: f64, third: f64) {\n    second = core.abs(raw)\n    third = second\n    first = second\n}\n";
    gives(
        three,
        disconnect("second -> second"),
        "use core\n\nfn f(raw: f64) -> (first: f64, second: f64, third: f64) {\n    first = core.abs(raw)\n    third = first\n}\n",
    );
    // Exception (2.4): an output that is also an input is not folded when the value has other readers.
    let shared_with_reader = "use core\n\nfn f(x: f64) -> (x: f64, y: f64, z: f64) {\n    y = core.abs(x)\n    z = core.add(y, 1.0)\n    x = y\n}\n";
    gives(
        shared_with_reader,
        disconnect("y -> y"),
        "use core\n\nfn f(x: f64) -> (x: f64, y: f64, z: f64) {\n    abs = core.abs(x)\n    z = core.add(abs, 1.0)\n    x = abs\n}\n",
    );
    // Without other readers, an output that is also an input can take the name cleanly.
    let shared_alone = "use core\n\nfn f(x: f64) -> (x: f64, y: f64) {\n    y = core.abs(x)\n    x = y\n}\n";
    gives(shared_alone, disconnect("y -> y"), "use core\n\nfn f(x: f64) -> (x: f64, y: f64) {\n    x = core.abs(x)\n}\n");
    // Layout entries on the node and its kept wires follow the promoted output name; the unwired output's route goes.
    let with_layout = "use core

fn check(raw: f64) -> (ok: f64, volts: f64, volts2: f64) {
    volts2 = core.abs(raw)
    ok = core.add(volts2, 1.0)
    volts = volts2
}

layout {
    node volts2 at (160, 80)
    wire volts2 -> ok.a via (240, 80)
    wire volts2 -> volts via (240, 120)
    wire volts2 -> volts2 via (240, 60)
}
";
    gives(
        with_layout,
        disconnect("volts2 -> volts2"),
        "use core

fn check(raw: f64) -> (ok: f64, volts: f64, volts2: f64) {
    volts = core.abs(raw)
    ok = core.add(volts, 1.0)
}

layout {
    node volts at (160, 80)
    wire volts -> ok.a via (240, 80)
    wire volts -> volts via (240, 120)
}
",
    );
}

/// The node takes back its name with the readers of the value; a unit (R-5) and an element of the panel (R-1) are none.
#[test]
fn a_value_unwired_from_an_output_leaves_the_unit_of_its_name() {
    gives(
        "use core

fn f(raw: f64) -> (V: f64, v: f64[V], z: f64) {
    V = core.abs(raw)
    v = core.with_unit(raw, [V])
    z = core.abs(V)
}
",
        disconnect("V -> V"),
        "use core

fn f(raw: f64) -> (V: f64, v: f64[V], z: f64) {
    abs = core.abs(raw)
    v = core.with_unit(raw, [V])
    z = core.abs(abs)
}
",
    );
}

#[test]
fn a_value_unwired_from_an_output_leaves_the_element_of_its_name() {
    gives(
        "use core
use ui

fn f(raw: f64) -> (y: f64, seen: f64, z: f64) {
    y = core.abs(raw)
    seen = ui.get(y)
    z = core.abs(y)
}

panel {
    indicator y: numeric
}
",
        disconnect("y -> y"),
        "use core
use ui

fn f(raw: f64) -> (y: f64, seen: f64, z: f64) {
    abs = core.abs(raw)
    seen = ui.get(y)
    z = core.abs(abs)
}

panel {
    indicator y: numeric
}
",
    );
}

/// A unit takes no wire (R-5): `V -> v` is the wire to `x`, and no wire reaches `unit`.
#[test]
fn a_wire_beside_the_unit_of_its_name_is_the_one_that_is_unwired() {
    let before = "use core\n\nfn f(V: f64) -> (v: f64[V]) {\n    v = core.with_unit(V, [V])\n}\n";
    gives(before, disconnect("V -> v"), "use core\n\nfn f(V: f64) -> (v: f64[V]) {\n    v = core.with_unit(?, [V])\n}\n");
    refused(before, disconnect("V -> v.unit"), "edit.unknown");
}

/// An entry that names no input goes with the last wire of its value to the node (spec 11): a category is no wire (R-1).
#[test]
fn a_wire_unwired_beside_the_category_of_its_name_takes_its_entry() {
    gives(
        "use errors

fn f(power: i32) -> (made: error) {
    made = errors.make(power.overload, power)
}

layout {
    wire power -> made via (10, 10)
}
",
        disconnect("power -> made.code"),
        "use errors

fn f(power: i32) -> (made: error) {
    made = errors.make(power.overload)
}
",
    );
}

#[test]
fn wiring_back_folds_the_text_again() {
    let start = "use core\n\nfn f(x: f64) -> (y: f64) {\n    sum = core.add(x, x)\n}\n";
    let folded = "use core\n\nfn f(x: f64) -> (y: f64) {\n    y = core.add(x, x)\n}\n";
    gives(start, connect("sum", "y"), folded);
    gives(folded, disconnect("y -> y"), start);
}

// What the independent review found (2026-11-15), each with its text written by hand.

#[test]
fn deleting_two_readers_of_one_call_takes_both_out() {
    let before = "use core\n\nfn f(p: i32) -> (y: i32) {\n    x = core.abs(p)\n    z = core.abs(p)\n    r = g(x, b: z)\n    y = r\n}\n";
    gives(before, delete(&["x", "z"]), "use core\n\nfn f(p: i32) -> (y: i32) {\n    r = g()\n    y = r\n}\n");
}

#[test]
fn a_value_is_not_folded_into_an_output_that_a_body_inside_binds() {
    let before = "use core\n\nfn f(w: f64, p: [f64]) -> (y: f64) {\n    a = core.abs(w)\n    s = for y in p {\n        q = core.add(y, a)\n        collect q\n    }\n}\n";
    gives(
        before,
        connect("a", "output y"),
        "use core\n\nfn f(w: f64, p: [f64]) -> (y: f64) {\n    a = core.abs(w)\n    s = for y in p {\n        q = core.add(y, a)\n        collect q\n    }\n    y = a\n}\n",
    );
}

#[test]
fn coordinates_and_places_past_their_bounds_are_refused() {
    let far = Op::NodeAdd {
        file: FILE.to_owned(),
        call: "core.add".to_owned(),
        at: Some(Point { x: i64::MIN, y: 0 }),
        name: None,
        into: None,
        within: Default::default(),
    };
    refused(EMPTY, far, "params.invalid");
    let before = "use string\n\nfn f(a: string, b: string) -> (y: string) {\n    t = string.concat(a, b)\n    y = t\n}\n";
    let op = Op::WireConnect {
        file: FILE.to_owned(),
        from: "b".to_owned(),
        to: format!("t.parts.{}", usize::MAX),
        replace: true,
        accept_mismatch: false,
        arm: None,
        through: None,
    };
    refused(before, op, "edit.unknown");
}

#[test]
fn an_order_wire_from_a_label_cannot_close_a_cycle_and_is_written_once() {
    let before = "use sound\n\nfn f() -> () {\n    #a: sound.beep()\n    #b: sound.beep(after: #a)\n}\n";
    refused(before, connect("#b", "#a.after"), "wire.cycle");
    refused(before, connect("#a", "#a.after"), "wire.cycle");
    let edited = run(&text(before), connect("#a", "#b.after")).unwrap_or_else(|error| panic!("{error:?}"));
    assert!(edited.texts.is_empty(), "the node waits for `#a` already: {edited:?}");
}

#[test]
fn an_element_of_an_array_is_unwired_by_its_place() {
    let before = "fn f(x: f64, z: f64) -> (y: [f64]) {\n    k = [x, z]\n    y = k\n}\n";
    gives(before, disconnect("x -> k.0"), "fn f(x: f64, z: f64) -> (y: [f64]) {\n    k = [?, z]\n    y = k\n}\n");
}

#[test]
fn a_deleted_node_bound_to_an_output_takes_its_node_entry() {
    let before = "use core\n\nfn f(x: f64) -> (y: f64) {\n    y = core.abs(x)\n}\n\nlayout {\n    node y at (40, 40)\n}\n";
    gives(before, delete(&["y"]), "use core\n\nfn f(x: f64) -> (y: f64) {}\n");
}

#[test]
fn an_edit_stays_within_the_size_of_a_file() {
    let mut limits = Limits::default();
    limits.max_file_size = 80;
    let mut files = Files::new();
    let before = text(EMPTY);
    files.insert(FILE, &before);
    let error = apply(&files, &add("core.add"), &Table, &limits).err().map(|error| error.code);
    assert_eq!(error, Some("file.too_large"));
}

// view.select: what the selection names (commands.md 9.2)

const SELECTED: &str = "use core\nuse sound\n\nfn f(x: f64, z: f64) -> (y: f64, w: f64) {\n    #beep: sound.beep()\n    s = core.add(x, z, after: #beep)\n    total = core.abs(s)\n    y = total\n    w = core.abs(x)\n}\n";

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|name| (*name).to_owned()).collect()
}

fn select(before: &str, nodes: &[&str], wires: &[&str], terminals: &[&str]) -> Result<(), EditError> {
    let wires: Vec<WireName> = wires.iter().map(|wire| WireName::new(*wire)).collect();
    select_wires(before, nodes, &wires, terminals).map(|_| ())
}

fn select_wires(before: &str, nodes: &[&str], wires: &[WireName], terminals: &[&str]) -> Result<Vec<WireName>, EditError> {
    let before = text(before);
    let mut files = Files::new();
    files.insert(FILE, &before);
    selectable(&files, FILE, &Named { nodes: &names(nodes), wires, terminals: &names(terminals), elements: &[] }, &Table, &Limits::default())
}

#[track_caller]
fn not_selectable(before: &str, nodes: &[&str], wires: &[&str], terminals: &[&str], code: &str, parameter: &str) -> EditError {
    match select(before, nodes, wires, terminals) {
        Ok(()) => panic!("{code} expected"),
        Err(error) => {
            assert_eq!((error.code, error.parameter), (code, Some(parameter)), "{error:?}");
            error
        }
    }
}

#[test]
fn a_node_is_selected_by_the_name_of_its_line_or_its_label() {
    assert_eq!(select(SELECTED, &["s", "#beep", "total", "w"], &[], &[]), Ok(()));
    let error = not_selectable(SELECTED, &["s", "totl"], &[], &[], "edit.unknown", "nodes");
    assert_eq!(error.expected, names(&["total", "s", "w"]));
    not_selectable(SELECTED, &["#s"], &[], &[], "edit.unknown", "nodes");
    not_selectable(SELECTED, &["#"], &[], &[], "params.invalid", "nodes");
    let twice = "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {\n    m = match c {\n        true => {\n            d = core.add(x, 1)\n            yield d\n        }\n        false => {\n            d = core.add(x, 2)\n            yield d\n        }\n    }\n    y = m\n}\n";
    not_selectable(twice, &["d"], &[], &[], "edit.ambiguous", "nodes");
}

#[test]
fn a_terminal_is_an_input_or_an_output_of_the_function() {
    assert_eq!(select(SELECTED, &[], &[], &["input x", "input z", "output y", "output w"]), Ok(()));
    let error = not_selectable(SELECTED, &[], &[], &["input q"], "edit.unknown", "terminals");
    assert_eq!(error.expected, names(&["input x", "input z", "output w"]));
    not_selectable(SELECTED, &[], &[], &["output x"], "edit.unknown", "terminals");
    not_selectable(SELECTED, &[], &[], &["x"], "params.invalid", "terminals");
    not_selectable(SELECTED, &[], &[], &["input "], "params.invalid", "terminals");
    not_selectable(SELECTED, &[], &[], &["in x"], "params.invalid", "terminals");
}

#[test]
fn a_wire_is_selected_only_when_it_exists() {
    let wires = ["x -> s", "z -> s.b", "total -> output y", "total -> y", "w -> output w", "#beep -> s.after", "s -> total", "x -> w"];
    assert_eq!(select(SELECTED, &[], &wires, &[]), Ok(()));
    // Both ends exist, but no wire joins them.
    not_selectable(SELECTED, &[], &["z -> total"], &[], "edit.unknown", "wires");
    not_selectable(SELECTED, &[], &["x -> s.b"], &[], "edit.unknown", "wires");
    not_selectable(SELECTED, &[], &["x -> output y"], &[], "edit.unknown", "wires");
    not_selectable(SELECTED, &[], &["#beep -> total.after"], &[], "edit.unknown", "wires");
    not_selectable(SELECTED, &[], &["x s"], &[], "params.invalid", "wires");
    not_selectable(SELECTED, &[], &["x -> "], &[], "params.invalid", "wires");
    // The first name that fails is the one given.
    not_selectable(SELECTED, &["s"], &["x -> s", "q -> s"], &["input x"], "edit.unknown", "wires");
}

/// Two notifiers that an `events` waits on, and two arms that yield a value of the same name to its output.
const WAITING: &str = "fn f(setpoint: notifier<f64>, level: notifier<f64>) -> (y: f64) {
    kept = events {
        setpoint(got) => yield got
        level(got) => yield got
    }
    y = kept
}
";

/// The wire of the notifier of an arm is `h.source.quit`, and a `yield` that two arms give is named with its arm
/// (commands.md 9.2; decision of the owner, 2026-12-09, #666).
#[test]
fn the_source_of_an_arm_and_a_yield_by_its_arm_are_selected() {
    let wires = [
        WireName::new("setpoint -> kept.source.setpoint"),
        WireName::new("level -> kept.source.level"),
        WireName::in_arm("got -> kept", "setpoint(got)"),
        WireName::in_arm("got -> kept", "level"),
        WireName::new("kept -> y"),
    ];
    // Given back as the drawing names them: the arm as the text writes its patterns.
    let mut written = wires.to_vec();
    written[3] = WireName::in_arm("got -> kept", "level(got)");
    assert_eq!(select_wires(WAITING, &[], &wires, &[]), Ok(written));
    let ambiguous = not_selectable(WAITING, &[], &["got -> kept"], &[], "edit.ambiguous", "wires");
    assert_eq!(ambiguous.expected, names(&["setpoint(got)", "level(got)"]));
    not_selectable(WAITING, &[], &["setpoint -> kept.source.level"], &[], "edit.unknown", "wires");
    not_selectable(WAITING, &[], &["level -> kept.source.timeout"], &[], "edit.unknown", "wires");
    not_selectable(WAITING, &[], &["setpoint -> y.source.setpoint"], &[], "edit.unknown", "wires");
    let error = select_wires(WAITING, &[], &[WireName::in_arm("got -> kept", "stop")], &[]).err().map(|error| error.code);
    assert_eq!(error, Some("edit.unknown"));
    // An arm on a wire that no arm gives names no wire.
    let error = select_wires(WAITING, &[], &[WireName::in_arm("kept -> y", "level")], &[]).err().map(|error| error.code);
    assert_eq!(error, Some("edit.unknown"));
}

/// A `yield` of the value that the selector reads too is named with its arm, the selector alone; a `yield` that one arm
/// alone gives is named alone, even when given with its arm (commands.md 9.2).
#[test]
fn a_yield_is_named_with_its_arm_only_when_its_name_alone_names_another_wire() {
    let before = "fn f(x: i64, z: i64) -> (m: i64, k: i64) {
    m = match x {
        1 => yield x
        _ => yield 0
    }
    k = match x {
        1 => yield z
        _ => yield 0
    }
}
";
    let given = [WireName::new("x -> m"), WireName::in_arm("x -> m", "1"), WireName::in_arm("z -> k", "1"), WireName::new("z -> k")];
    let written = [WireName::new("x -> m"), WireName::in_arm("x -> m", "1"), WireName::new("z -> k"), WireName::new("z -> k")];
    assert_eq!(select_wires(before, &[], &given, &[]), Ok(written.to_vec()));
    let error = select_wires(before, &[], &[WireName::in_arm("z -> k", "_")], &[]).err().map(|error| error.code);
    assert_eq!(error, Some("edit.unknown"));
}

/// A `yield` to the second output of a structure is named with its arm too: the structure is found by any of its
/// outputs (commands.md 9.2).
#[test]
fn a_yield_to_a_second_output_is_named_with_its_arm() {
    let before = "fn f(s: i64, e: i64) -> (y: f64, z: i64) {
    a, b = match s {
        1 => yield (1.0, e)
        _ => yield (0.0, e)
    }
    y = a
    z = b
}
";
    let wire = WireName::in_arm("e -> b", "1");
    assert_eq!(select_wires(before, &[], std::slice::from_ref(&wire), &[]), Ok(vec![wire]));
}

/// Without its arm, a `yield` of two arms is ambiguous, even when the duration of a `timeout` reads the same value: only
/// the selector of a `match` or a `handle` bears the name alone (commands.md 9.2).
#[test]
fn a_yield_of_two_arms_is_not_the_duration_of_a_timeout() {
    let before = "fn f(a: notifier<f64>, t: duration) -> (y: duration) {
    y = events {
        a(v) => yield t
        timeout t => yield t
    }
}
";
    refused(before, disconnect("t -> y"), "edit.ambiguous");
}

/// The source of an arm is written in the arm: neither unwired nor a place for a node (commands.md 9.2).
#[test]
fn the_source_of_an_arm_is_neither_unwired_nor_split() {
    let error = refused(WAITING, disconnect("setpoint -> kept.source.setpoint"), "params.invalid");
    assert!(error.message.contains("structure.set_patterns"), "{}", error.message);
    let into = Op::NodeAdd {
        file: FILE.to_owned(),
        call: "core.abs".to_owned(),
        at: None,
        name: None,
        into: Some("setpoint -> kept.source.setpoint".to_owned()),
        within: Default::default(),
    };
    assert_eq!(refused(WAITING, into, "params.invalid").parameter, Some("into"));
}

#[test]
fn selecting_changes_nothing_and_needs_the_file() {
    let mut files = Files::new();
    let before = text(SELECTED);
    files.insert(FILE, &before);
    let error = selectable(&files, "g.lcf", &Named::default(), &Table, &Limits::default()).err().map(|error| error.code);
    assert_eq!(error, Some("path.not_found"));
    assert_eq!(
        selectable(&files, FILE, &Named { wires: &[WireName::new("x -> s")], ..Named::default() }, &Table, &Limits::default()),
        Ok(vec![WireName::new("x -> s")])
    );
    assert_eq!(files.get(FILE), Some(before.as_str()));
    // The same wire is still there to unwire.
    assert!(apply(&files, &disconnect("x -> s"), &Table, &Limits::default()).is_ok());
}

// node.move, node.place, node.set_view, layout.arrange: the texts written by hand from spec 11 (one entry per node, the
// order of 5.2), commands.md 6.7 and 9.2, notation 2.4, and the decisions of the owner of 2026-11-17 (a node that the
// section cannot name gets a label from the name of its line or of what it calls).

/// The places of a drawing, as `engine` would give them, the rest from [`Table`].
struct Placing(Vec<crate::Place>);

impl Judge for Placing {
    fn callable(&self, file: &str, call: &str) -> Lookup {
        Table.callable(file, call)
    }
    fn errors(&self, file: &str, text: &str) -> Vec<Diagnostic> {
        Table.errors(file, text)
    }
    fn places(&self, _: &str, _: &str) -> Vec<crate::Place> {
        self.0.clone()
    }
}

fn place_of(line: u32, name: &str, x: i64, y: i64) -> crate::Place {
    crate::Place { line, name: name.to_owned(), at: Point { x, y }, absolute: Point { x, y } }
}

fn run_with(before: &str, op: Op, places: Vec<crate::Place>) -> Result<Edited, EditError> {
    let before = text(before);
    let mut files = Files::new();
    files.insert(FILE, &before);
    apply(&files, &op, &Placing(places), &Limits::default())
}

#[track_caller]
fn moves(before: &str, op: Op, places: Vec<crate::Place>, after: &str) -> Edited {
    let edited = run_with(before, op, places).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(edited.texts.get(FILE).map(String::as_str), Some(text(after).as_str()));
    edited
}

fn moving(nodes: &[&str], x: i64, y: i64) -> Op {
    Op::NodeMove { file: FILE.to_owned(), nodes: nodes.iter().map(|node| (*node).to_owned()).collect(), by: Point { x, y } }
}

fn placing(node: &str, x: i64, y: i64) -> Op {
    Op::NodePlace { file: FILE.to_owned(), node: node.to_owned(), at: Point { x, y } }
}

fn viewing(nodes: &[&str], view: Option<labcraft_graph::View>) -> Op {
    Op::NodeSetView { file: FILE.to_owned(), nodes: nodes.iter().map(|node| (*node).to_owned()).collect(), view }
}

fn arranging(nodes: Option<&[&str]>, wires: &[&str]) -> Op {
    Op::LayoutArrange {
        file: FILE.to_owned(),
        nodes: nodes.map(|nodes| nodes.iter().map(|node| (*node).to_owned()).collect()),
        wires: wires.iter().map(|wire| WireName::new(*wire)).collect(),
        terminals: Vec::new(),
        within: Default::default(),
    }
}

/// [`TWO`] with a `layout` section.
fn placed(entries: &str) -> String {
    format!("use core\n\nfn f(x: f64) -> (y: f64) {{\n    a = core.add(x, 1)\n    b = core.mul(a, 2)\n    y = b\n}}\n\nlayout {{\n{entries}}}\n")
}

const PLACED: &str = "    node a at (40, 80) view compact\n    node b at (200, 80)\n    wire a -> b via (120, 80)\n";

#[test]
fn moving_a_fixed_node_changes_its_entry_alone() {
    let edited = moves(
        &placed(PLACED),
        moving(&["a"], 8, -16),
        vec![],
        &placed("    node a at (48, 64) view compact\n    node b at (200, 80)\n    wire a -> b via (120, 80)\n"),
    );
    assert_eq!(edited.lists.get("nodes"), Some(&vec!["a".to_owned()]));
    // Two nodes at once, each by the same; up and left of the origin, the coordinates are negative (spec 11).
    moves(
        &placed(PLACED),
        moving(&["b", "a"], -64, -96),
        vec![],
        &placed("    node a at (-24, -16) view compact\n    node b at (136, -16)\n    wire a -> b via (120, 80)\n"),
    );
}

#[test]
fn moving_a_free_node_fixes_it_from_where_it_is_drawn() {
    // `a` starts on line 6 of the text: `labcraft 1`, a blank, `use core`, a blank, the header.
    let edited = moves(TWO, moving(&["a"], 16, 8), vec![place_of(6, "a", 40, 80), place_of(7, "b", 200, 80)], &placed("    node a at (56, 88)\n"));
    assert!(edited.renamed.is_empty());
    // A node that the drawing does not place has nowhere to move from.
    let error = run_with(TWO, moving(&["a"], 16, 8), vec![]).err().map(|error| (error.code, error.parameter));
    assert_eq!(error, Some(("params.invalid", Some("nodes"))));
}

/// A node off the grid of 8 of its frame comes back to it when it moves (notation 2.4, #327): each coordinate where it
/// goes, to the nearest multiple of 8, the larger on a tie. Worked by hand: `a` at (43, 76) by (8, 0) goes to (51, 76),
/// so (48, 80); `b`, drawn at (205, 84), by (-8, 8) goes to (197, 92), so (200, 96), a tie going to the larger; left
/// and above the origin, `a` at (-13, 2) by (-8, 8) goes to (-21, 10), so (-24, 8).
#[test]
fn a_node_moved_lands_on_the_grid_of_its_frame() {
    let off = placed("    node a at (43, 76) view compact\n");
    moves(&off, moving(&["a"], 8, 0), vec![], &placed("    node a at (48, 80) view compact\n"));
    moves(
        &off,
        moving(&["b"], -8, 8),
        vec![place_of(6, "a", 43, 76), place_of(7, "b", 205, 84)],
        &placed("    node a at (43, 76) view compact\n    node b at (200, 96)\n"),
    );
    moves(&placed("    node a at (-13, 2)\n"), moving(&["a"], -8, 8), vec![], &placed("    node a at (-24, 8)\n"));
}

/// A group moves as one (decision of the owner, 2026-11-25): the first node named lands on the grid, the others go as
/// far and keep their distances, on the grid or off it. Worked by hand: `b` at (200, 80) by (8, 0) goes to (208, 80), on
/// the grid, a move of (8, 0), and `a`, off it at (43, 76), goes as far, to (51, 76). Named the other way, `a` leads: to
/// (51, 76), so (48, 80), a move of (5, 4), and `b` goes as far, to (205, 84).
#[test]
fn a_group_moves_as_one_led_by_its_first_node() {
    let off = placed("    node a at (43, 76) view compact\n    node b at (200, 80)\n");
    moves(&off, moving(&["b", "a"], 8, 0), vec![], &placed("    node a at (51, 76) view compact\n    node b at (208, 80)\n"));
    moves(&off, moving(&["a", "b"], 8, 0), vec![], &placed("    node a at (48, 80) view compact\n    node b at (205, 84)\n"));
}

/// A move that comes to nothing once on the grid changes nothing: a free node drawn on the grid at (40, 80), by (3, 0),
/// goes to (43, 80), whose nearest point of the grid is (40, 80), where it is. No entry is written, no node is fixed.
#[test]
fn a_move_that_rounds_to_nothing_changes_nothing() {
    let edited =
        run_with(TWO, moving(&["a"], 3, 0), vec![place_of(6, "a", 40, 80), place_of(7, "b", 200, 80)]).unwrap_or_else(|error| panic!("{error:?}"));
    assert!(edited.texts.is_empty(), "{:?}", edited.texts);
    assert_eq!(edited.lists.get("nodes"), Some(&vec!["a".to_owned()]));
}

#[test]
fn a_move_by_nothing_changes_nothing() {
    let edited = run_with(&placed(PLACED), moving(&["a"], 0, 0), vec![]).unwrap_or_else(|error| panic!("{error:?}"));
    assert!(edited.texts.is_empty());
    let edited = run_with(TWO, moving(&["a"], 0, 0), vec![]).unwrap_or_else(|error| panic!("{error:?}"));
    assert!(edited.texts.is_empty());
}

/// `d` in two arms; `first` and `second` are what stands before each.
fn twice(first: &str, second: &str, layout: &str) -> String {
    format!(
        "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {{\n    m = match c {{\n        true => {{\n            {first}d = core.add(x, 1)\n            yield d\n        }}\n        false => {{\n            {second}d = core.add(x, 2)\n            yield d\n        }}\n    }}\n    y = m\n}}\n{layout}"
    )
}

#[test]
fn a_node_that_the_section_cannot_name_gets_a_label() {
    // `d` of the first arm starts on line 8, that of the second on line 12: a name of two bodies, so `#d`, then `#d2`.
    let edited = moves(
        &twice("", "", ""),
        moving(&["@8"], 8, 0),
        vec![place_of(8, "@8", 40, 64), place_of(12, "@12", 40, 64)],
        &twice("#d: ", "", "\nlayout {\n    node #d at (48, 64)\n}\n"),
    );
    assert_eq!(edited.lists.get("nodes"), Some(&vec!["#d".to_owned()]));
    assert_eq!(edited.renamed, vec![crate::Renamed { file: FILE.to_owned(), from: "@8".to_owned(), to: "#d".to_owned() }]);
    let edited = moves(&twice("#d: ", "", ""), placing("@12", 0, 0), vec![], &twice("#d: ", "#d2: ", "\nlayout {\n    node #d2 at (0, 0)\n}\n"));
    assert_eq!(edited.names.get("node").map(String::as_str), Some("#d2"));
    // `#d` is designated by its label alone (spec 11), so `node d` is the entry of the other one, and follows the label it gets.
    moves(
        &twice("#d: ", "", "\nlayout {\n    node d at (40, 64) view compact\n}\n"),
        moving(&["@12"], 8, 0),
        vec![place_of(12, "@12", 40, 64)],
        &twice("#d: ", "#d2: ", "\nlayout {\n    node #d2 at (48, 64) view compact\n}\n"),
    );
    // A call with no output is labelled from what it calls.
    moves(
        "use sound\n\nfn f(x: f64) -> (y: f64) {\n    sound.beep()\n    y = x\n}\n",
        placing("@6", 40, 40),
        vec![],
        "use sound\n\nfn f(x: f64) -> (y: f64) {\n    #beep: sound.beep()\n    y = x\n}\n\nlayout {\n    node #beep at (40, 40)\n}\n",
    );
}

/// Spec 11: `parts = w` gives a wire a second name, `parts = helper` names a function, `parts = step.low` reads a field, and none
/// of these lines designates a node: a path of one name never does, whatever it names, for `check` and canonical form too. So
/// `node parts` is the entry of the constant: a move of the constant, which takes a label since two lines have its name
/// (commands.md 9.2), changes the place in that entry and keeps the size. `parts = Mode.Fast` is a node of its own: the entry
/// named two nodes, so the constant moved gets an entry of its own, and the first one is left to `Mode.Fast`, which has no size.
#[test]
fn a_constant_whose_name_a_line_gives_to_a_wire_keeps_its_entry_when_it_moves() {
    let program = |label: &str, line: &str, entries: &str| {
        format!(
            "use string\n\nfn f(on: bool, step: Step, w: string) -> (t: string) {{\n    {label}parts = \"CONF\"\n    \
             a = string.concat(parts, \"A\")\n    t = match on {{\n        true => {{\n            \
             b = string.concat(a, \"B\")\n            {line}\n            yield b\n        }}\n        false => yield a\n    }}\n}}\n\nlayout {{\n{entries}}}\n"
        )
    };
    for (line, after) in [
        ("parts = w", "    node #parts at (32, 56) size (96, 48)\n"),
        ("parts = helper", "    node #parts at (32, 56) size (96, 48)\n"),
        ("parts = step.low", "    node #parts at (32, 56) size (96, 48)\n"),
        ("parts = Mode.Fast", "    node #parts at (32, 56)\n    node parts at (24, 40)\n"),
    ] {
        // Its place in the drawing is the one that the entry gives.
        let edited =
            run_with(&program("", line, "    node parts at (24, 40) size (96, 48)\n"), moving(&["@6"], 8, 16), vec![place_of(6, "@6", 24, 40)])
                .unwrap_or_else(|error| panic!("{line}: {error:?}"));
        assert_eq!(edited.texts.get(FILE).map(String::as_str), Some(text(&program("#parts: ", line, after)).as_str()), "{line}");
    }
}

/// The same for a line that gives the output `e` a constant or an array: it makes no node (spec 5.1, R-4), and the line of the arm binds a value
/// of its own (R-3), so `node e` is the entry of the node of the arm. That node, placed, takes a label, since two lines have its name
/// (commands.md 9.2), and its entries go along; a `node e` left behind would name nothing (`LC5004`). The wire to the output keeps its end.
/// A node that gives the output has the name too: `node e` is then the entry of neither, and stays.
#[test]
fn a_node_that_has_the_name_of_an_output_keeps_its_entry_when_it_is_placed() {
    let program = |line: &str, given: &str, entries: &str| {
        format!(
            "use core\n\nfn f(x: f64, z: f64, on: bool) -> (d: f64, e: f64) {{\n    d = match on {{\n        true => {{\n            {line}\n            \
             yield x\n        }}\n        false => yield x\n    }}\n    e = {given}\n}}\n\nlayout {{\n{entries}}}\n"
        )
    };
    let (before, after) = ("    node e at (24, 40)\n", "    node #e at (32, 56)\n");
    let (sized, sized_after) = ("    node e at (24, 40) size (96, 48)\n", "    node #e at (32, 56) size (96, 48)\n");
    let (routed, routed_after) = (
        "    node e at (24, 40)\n    wire x -> e via (8, 88)\n    wire z -> e.0 via (200, 88)\n",
        "    node #e at (32, 56)\n    wire x -> #e via (8, 88)\n    wire z -> e.0 via (200, 88)\n",
    );
    for (line, given, before, after) in [
        ("e = 1.5", "2.5", before, after),
        ("e = 1.5", "Mode.Fast", before, after),
        ("e = \"text\"", "[1.0, 2.5]", sized, sized_after),
        ("e = core.abs(x)", "[z, 2.5]", routed, routed_after),
        ("e = 1.5", "core.abs(x)", before, "    node #e at (32, 56)\n    node e at (24, 40)\n"),
    ] {
        // `labcraft 1`, a blank, `use core`, a blank, the header, the `match`, its first arm: the node of the arm is on line 8.
        moves(&program(line, given, before), placing("@8", 32, 56), vec![], &program(&format!("#e: {line}"), given, after));
    }
}

/// Spec 11: `d = x`, in an arm, only gives a wire a second name, so `wire x -> d` ends at the call. The call placed takes a label,
/// since two lines have its name (commands.md 9.2), and is designated by it from then on: the wire keeps its route.
#[test]
fn the_route_of_a_wire_follows_the_label_that_a_command_gives() {
    let program = |label: &str, entries: &str| {
        format!(
            "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {{\n    {label}d = core.abs(x)\n    y = match c {{\n        true => {{\n            \
             d = x\n            yield d\n        }}\n        false => yield d\n    }}\n}}\n\nlayout {{\n{entries}}}\n"
        )
    };
    moves(
        &program("", "    wire x -> d via (8, 88)\n"),
        placing("@6", 40, 80),
        vec![],
        &program("#d: ", "    node #d at (40, 80)\n    wire x -> #d via (8, 88)\n"),
    );
}

/// Spec 11: a name that is both a node and an output of the function designates the one that the value goes to. The node `y` gets
/// a label, and the wires that end at it follow; the wire that ends at the output `y` keeps its end: from `m` for the line `y = m`,
/// from `y` itself when the node gives the output, from `a` to its place for `y = [a, 1.0]`, which is no node (R-4). A wire
/// of that same value that names an input ends at the node. An array that gives no output is a node, and the label `#m` is not the
/// value `m`.
#[test]
fn a_wire_to_an_output_keeps_its_end_when_a_node_of_its_name_gets_a_label() {
    // Each program has `NODE` for the name of the line that gets a label.
    let in_an_arm = "use core\nuse sound\n\nfn f(x: f64, c: bool) -> (y: f64) {\n    m = match c {\n        true => {\n            #m: sound.beep()\n            NODE = core.abs(x, after: #m)\n            yield y\n        }\n        false => yield x\n    }\n    y = m\n}\n";
    let gives_the_output = "use core\n\nfn f(x: f64, c: bool) -> (y: f64, z: f64) {\n    m = match c {\n        true => {\n            y = x\n            yield y\n        }\n        false => yield x\n    }\n    NODE = core.abs(x)\n    z = m\n}\n";
    let input_of_its_name = "use core\n\nfn f(y: f64, v: f64, c: bool) -> (y: f64, z: f64) {\n    m = match c {\n        true => {\n            y = v\n            yield y\n        }\n        false => yield v\n    }\n    NODE = core.add(y, 1.0)\n    z = m\n}\n";
    let reads_what_the_output_takes = "use core\n\nfn f(v: f64, c: bool) -> (y: f64, z: f64) {\n    m = match c {\n        true => {\n            NODE = core.add(v, 1.0)\n            yield y\n        }\n        false => yield v\n    }\n    y = v\n    z = m\n}\n";
    let array_of_an_output = "fn f(a: f64, v: [f64], c: bool) -> (y: [f64], z: [f64]) {\n    z = match c {\n        true => {\n            y = v\n            yield y\n        }\n        false => yield v\n    }\n    NODE = [a, 1.0]\n}\n";
    let array = "fn f(a: f64, v: [f64], c: bool) -> (z: [f64]) {\n    NODE = [a, 1.0]\n    z = match c {\n        true => {\n            k = v\n            yield k\n        }\n        false => yield k\n    }\n}\n";
    for (program, name, op, before, after) in [
        (
            in_an_arm,
            "y",
            moving(&["@10"], 8, 0),
            "    node y at (16, 24)\n    wire #m -> y via (8, 16)\n    wire m -> y via (200, 40)\n    wire x -> y via (8, 32)\n",
            "    node #y at (24, 24)\n    wire #m -> #y via (8, 16)\n    wire m -> y via (200, 40)\n    wire x -> #y via (8, 32)\n",
        ),
        (
            gives_the_output,
            "y",
            moving(&["@13"], 8, 0),
            "    node y at (16, 24)\n    wire x -> y via (8, 32)\n    wire y -> y via (200, 40)\n",
            "    node #y at (24, 24)\n    wire x -> #y via (8, 32)\n    wire y -> y via (200, 40)\n",
        ),
        (
            input_of_its_name,
            "y",
            moving(&["@13"], 8, 0),
            "    node y at (16, 24)\n    wire y -> y via (200, 40)\n    wire y -> y.a via (8, 32)\n",
            "    node #y at (24, 24)\n    wire y -> #y.a via (8, 32)\n    wire y -> y via (200, 40)\n",
        ),
        (
            reads_what_the_output_takes,
            "y",
            moving(&["@8"], 8, 0),
            "    node y at (16, 24)\n    wire v -> y via (200, 40)\n    wire v -> y.a via (8, 32)\n",
            "    node #y at (24, 24)\n    wire v -> #y.a via (8, 32)\n    wire v -> y via (200, 40)\n",
        ),
        (
            array_of_an_output,
            "y",
            Op::NodeSetLabel { file: FILE.to_owned(), line: 11, label: "y".to_owned() },
            "    wire a -> y.0 via (8, 88)\n",
            "    wire a -> y.0 via (8, 88)\n",
        ),
        (
            array,
            "k",
            moving(&["@4"], 8, 0),
            "    node k at (16, 24)\n    wire a -> k.0 via (8, 88)\n",
            "    node #k at (24, 24)\n    wire a -> #k.0 via (8, 88)\n",
        ),
    ] {
        let text = |line: &str, entries: &str| format!("{}\nlayout {{\n{entries}}}\n", program.replace("NODE", line));
        moves(&text(name, before), op, vec![], &text(&format!("#{name}: {name}"), after));
    }
}

/// Which entries follow which label is found once for the nodes that one command labels. This test guards against a timeout: 300 nodes `t`
/// get a label beside 20,000 other entries to that name, and finding it again for each node takes far longer. It asserts no bound on the
/// cost. The last node `t` gets none: canonical form would leave out the other entries if no node had their name.
#[test]
fn a_command_that_labels_many_nodes_of_one_name_beside_many_entries_is_linear() {
    let (many, others) = (300, 20_000);
    let label = |at: usize| if at == 0 { "#t".to_owned() } else { format!("#t{}", at + 1) };
    let given = |at: usize, labelled: bool| labelled && at < many;
    let others: String = (0..others).map(|at| format!("    wire x -> t.p{at:05} via (8, 8)\n")).collect();
    let program = |labelled: bool| {
        let end = |at: usize| if given(at, labelled) { label(at) } else { "t".to_owned() };
        let nodes: String = (0..=many)
            .map(|at| {
                let line = if given(at, labelled) { format!("{}: t", label(at)) } else { "t".to_owned() };
                format!(
                    "    m{at:03} = match c {{\n        true => {{\n            w{at:03} = core.abs(x)\n            {line} = core.add(w{at:03}, 1)\n            \
                     yield t\n        }}\n        false => yield x\n    }}\n"
                )
            })
            .collect();
        let mut views: Vec<String> = (0..many).filter(|_| labelled).map(|at| format!("    node {} view compact\n", label(at))).collect();
        views.sort();
        let wires: String = (0..=many).map(|at| format!("    wire w{at:03} -> {}.a via (8, 8)\n", end(at))).collect();
        format!("use core\n\nfn f(x: f64, c: bool) -> (y: f64) {{\n{nodes}    y = x\n}}\n\nlayout {{\n{}{wires}{others}}}\n", views.concat())
    };
    // The first `match` is on line 6, and each takes eight lines, the fourth of them that of its node `t`.
    let lines: Vec<String> = (0..many).map(|at| format!("@{}", 9 + 8 * at)).collect();
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let edited = run_with(&program(false), viewing(&lines, Some(labcraft_graph::View::Compact)), vec![]).unwrap_or_else(|error| panic!("{error:?}"));
    assert!(edited.texts.get(FILE) == Some(&text(&program(true))), "an entry follows the label of another node, or none");
}

/// Spec 11: `wire w -> t.a` designates the wire into the first node `t` and follows its label, but not when what a command may read of the
/// nodes of one name is spent before it (`OutputWires`). Each `vI` is a name of the wire of `x`, which every other node `t` reads, so each
/// `wire vI -> t` designates none of them and needs a reading of them all: 450 names of 450 nodes are past what is allowed, 2 of 2 are not.
/// An entry that is not read stays as it is.
#[test]
fn a_label_moves_no_entry_after_too_many_names_of_a_wire_that_many_nodes_read() {
    let program = |many: usize, node: &str, end: &str| {
        let names: String = (0..many).map(|at| format!("    v{at:03} = x\n")).collect();
        let arms: String = (1..=many)
            .map(|at| {
                let pattern = if at == many { "_".to_owned() } else { at.to_string() };
                format!("        {pattern} => {{\n            t = core.abs(x)\n            yield t\n        }}\n")
            })
            .collect();
        let entries: String = (0..many).map(|at| format!("    wire v{at:03} -> t via (8, 8)\n")).collect();
        format!(
            "use core\n\nfn f(x: f64, s: i32) -> (y: f64) {{\n{names}    y = match s {{\n        0 => {{\n            w = core.abs(x)\n            \
             {node} = core.add(w, 1)\n            yield t\n        }}\n{arms}    }}\n}}\n\nlayout {{\n{entries}    wire w -> {end}.a via (8, 8)\n}}\n"
        )
    };
    for (many, end) in [(2, "#q"), (450, "t")] {
        // The names start on line 6, and the node is on the fourth line after them.
        let line = u32::try_from(9 + many).unwrap();
        let op = Op::NodeSetLabel { file: FILE.to_owned(), line, label: "q".to_owned() };
        let edited = run_with(&program(many, "t", "t"), op, vec![]).unwrap_or_else(|error| panic!("{error:?}"));
        assert!(edited.texts.get(FILE) == Some(&text(&program(many, "#q: t", end))), "{many} names: the text is not that of `wire w -> {end}.a`");
    }
}

/// Spec 11: `wire k -> t.b` and `wire x -> t.a00` designate wires into the outermost node `t` alone, and follow its label, but not when the
/// nodes of the name are more than a command may read (`OutputWires`). Each `t` holds the next one, and the innermost an array that reads
/// `x`, so a reading of them all passes the array once for each: 15 times 20,000 elements are past what is allowed, 2 times 2 are not.
/// When `t` is an output too, given here by the outermost node, a node can be read twice, so 15 times 10,000 are past it. No entry is judged
/// from the nodes that could still be read: another one could take the same entry.
#[test]
fn a_label_moves_no_entry_to_nodes_of_one_name_nested_around_too_many_reads() {
    let program = |output: &str, (depth, reads): (usize, usize), node: &str, end: &str| {
        let indent = |level: usize| "    ".repeat(level + 1);
        let heads: String = (1..depth).map(|level| format!("{}t = loop carry a{level:02} = x {{\n", indent(level))).collect();
        let ends: String = (0..depth).rev().map(|level| format!("{}until true\n{}}}\n", indent(level + 1), indent(level))).collect();
        let last = if output == "t" { "" } else { "    y = x\n" };
        format!(
            "fn f(x: f64, k: f64) -> ({output}: f64) {{\n    {node} = loop carry a00 = x, carry b = k {{\n{heads}{}r = [{}]\n{ends}{last}}}\n\n\
             layout {{\n    wire k -> {end}.b via (8, 8)\n    wire x -> {end}.a00 via (8, 8)\n}}\n",
            indent(depth),
            vec!["x"; reads].join(", ")
        )
    };
    for (output, size, end) in [("y", (2, 2), "#q"), ("y", (15, 20_000), "t"), ("t", (2, 2), "#q"), ("t", (15, 10_000), "t")] {
        let op = Op::NodeSetLabel { file: FILE.to_owned(), line: 4, label: "q".to_owned() };
        let edited = run_with(&program(output, size, "t", "t"), op, vec![]).unwrap_or_else(|error| panic!("{error:?}"));
        let wanted = text(&program(output, size, "#q: t", end));
        assert!(edited.texts.get(FILE) == Some(&wanted), "output {output}, {size:?}: the text is not that of `wire x -> {end}.a00`");
    }
}

/// The node `y` of the line `NODE = …` of `body` gets the label `#y`: the text that this gives, and the one where the entry `wire {before}`
/// says `wire {after}`.
#[track_caller]
fn node_labelled(case: &str, (signature, body): (&str, &str), before: &str, after: &str) -> (String, String) {
    let program = |line: &str, wire: &str| {
        text(&format!("use core\n\nfn f{signature} {{\n{}}}\n\nlayout {{\n    wire {wire} via (8, 88)\n}}\n", body.replace("NODE", line)))
    };
    let line = program("NODE", before).lines().position(|line| line.contains("NODE")).and_then(|at| u32::try_from(at + 1).ok()).unwrap();
    let edited = run(&program("y", before), Op::NodeSetLabel { file: FILE.to_owned(), line, label: "y".to_owned() });
    let edited = edited.unwrap_or_else(|error| panic!("{case}: {error:?}"));
    (edited.texts.get(FILE).cloned().unwrap_or_default(), program("#y: y", after))
}

#[track_caller]
fn labels_the_node(case: &str, function: (&str, &str), before: &str, after: &str) {
    let (given, wanted) = node_labelled(case, function, before, after);
    assert_eq!(given, wanted, "{case}");
}

/// `lines` in an arm that yields `y`, and `rest` after the structure.
fn in_an_arm(lines: &str, rest: &str) -> String {
    format!("    n = match c {{\n        true => {{\n{lines}            yield y\n        }}\n        false => yield x\n    }}\n{rest}")
}

/// An arm binds `k = m`, the value of the output `y`. In the other arm, the body of the `for` named `y` binds a `k` of its own, then
/// has `lines`.
fn bound_twice(lines: &str) -> String {
    format!(
        "    m = core.abs(x)\n    n = match c {{\n        true => {{\n            k = m\n            yield k\n        }}\n        false => {{\n            \
         NODE = for i in 0..3 {{\n                k = core.abs(x)\n                {lines}\n            }}\n            yield y\n        }}\n    }}\n    y = m\n"
    )
}

/// Spec 11: `z = m` gives the wire of `m` a second name. The wire that goes to the output `y` goes there by each of its names, so the
/// entry keeps its end when a node `y` gets a label: through a chain, by a name bound in an arm, by the value of a field read, by the
/// name that a line gives to the output of a node, and in a file under repair whose names wait for one another.
#[test]
fn a_wire_to_an_output_keeps_its_end_by_each_of_its_names() {
    let plain = "(x: f64, c: bool) -> (y: f64)";
    let node = "            NODE = core.abs(x)\n";
    let beside = |rest: &str| format!("    m = core.abs(x)\n{}", in_an_arm(node, rest));
    for (case, signature, body, wire) in [
        ("a second name of the value", plain, beside("    z = m\n    y = m\n"), "z -> y"),
        ("the value of a second name", plain, beside("    z = m\n    y = z\n"), "m -> y"),
        ("the end of a chain", plain, beside("    p = m\n    q = p\n    r = q\n    y = m\n"), "r -> y"),
        ("the start of a chain", plain, beside("    p = m\n    q = p\n    r = q\n    y = r\n"), "m -> y"),
        ("an element of an array", "(x: f64, c: bool) -> (y: [f64])", beside("    z = m\n    y = [z, 1.0]\n"), "m -> y.0"),
        (
            "a second name bound in the arm",
            plain,
            format!("    m = core.abs(x)\n{}", in_an_arm(&format!("            q = m\n{node}"), "    y = m\n")),
            "q -> y",
        ),
        ("a field of the value", "(s: Step, x: f64, c: bool) -> (y: f64)", in_an_arm(node, "    z = s\n    y = s.low\n"), "z -> y"),
        ("a second name of the output of a node", plain, "    m = core.abs(x)\n    NODE = core.abs(m)\n    k = y\n".to_owned(), "k -> y"),
        ("names that wait for one another", plain, in_an_arm(node, "    p = q\n    q = p\n    y = p\n"), "q -> y"),
        // Nothing binds `q`. The cycle beside it keeps the entry, which `fmt` would leave out.
        ("a name that nothing binds", plain, in_an_arm(node, "    p = r\n    r = p\n    y = q\n"), "q -> y"),
    ] {
        labels_the_node(case, (signature, body.as_str()), wire, wire);
    }
}

/// Spec 11: another value is not on the wire that goes to the output `y`, whatever its name, so its entry ends at the node `y` and
/// follows the label: a value named after one that an arm binds again (R-3), after the input that has the name of the output (R-2), or
/// a field, which is a value of its own (5.1).
#[test]
fn a_wire_of_another_value_ends_at_the_node_that_has_the_name_of_an_output() {
    let node = "            NODE = core.abs(k)\n";
    for (case, signature, body) in [
        (
            "a name that the arm binds again",
            "(x: f64, c: bool) -> (y: f64)",
            format!("    m = core.abs(x)\n{}", in_an_arm(&format!("            m = core.abs(1.0)\n            k = m\n{node}"), "    y = m\n")),
        ),
        ("the input of that name", "(y: f64, x: f64, c: bool) -> (y: f64)", format!("    k = y\n{}", in_an_arm(node, "    y = x\n"))),
        ("the input that the node reads", "(y: f64) -> (y: f64)", "    k = y\n    NODE = core.add(y, 1.0)\n".to_owned()),
        ("a field", "(s: Step, x: f64, c: bool) -> (y: Step)", format!("    k = s.low\n{}", in_an_arm(node, "    y = s\n"))),
    ] {
        labels_the_node(case, (signature, body.as_str()), "k -> y", "k -> #y");
    }
}

/// Spec 11: a value goes to the output `y` and, by a second name, to the node `y` of an arm. The entry of the name that the node reads,
/// and that the line of the output does not, ends at the node, and follows the label: the node reads the value as an argument, as an
/// element of an array, in an `after:`, as the source of an arm, or for its bodies, whose readers, `yield` and `collect` take it through its
/// edge. An array that reads the value twice has one wire for an entry that numbers no place.
#[test]
fn a_wire_that_a_node_reads_by_a_second_name_ends_at_that_node() {
    let plain = "(x: f64, c: bool) -> (y: f64)";
    let array = "(x: f64, c: bool) -> (y: [f64])";
    let m = "    m = core.abs(x)\n";
    // `k` is a second name in the arm, `z` one in the body of the function.
    let by_k = |node: &str| format!("{m}{}", in_an_arm(&format!("            k = m\n            NODE = {node}\n"), "    y = m\n"));
    let by_z = |node: &str| format!("{m}    z = m\n{}", in_an_arm(&format!("            NODE = {node}\n"), "    y = m\n"));
    let block = |head: &str, line: &str| format!("{head} {{\n                {line}\n            }}");
    let in_a_body = |line: &str| {
        format!(
            "match c {{\n                true => {{\n                    {line}\n                    yield j\n                }}\n                false => yield x\n            }}"
        )
    };
    let mut wrong = Vec::new();
    let arm_that_reads_z =
        |pattern: &str| format!("{pattern} => {{\n                    j = core.abs(z)\n                    yield j\n                }}");
    for (case, signature, body, before, after) in [
        ("a second name bound in the arm", plain, by_k("core.neg(k)"), "k -> y", "k -> #y"),
        ("a second name bound in the body", plain, by_z("core.neg(z)"), "z -> y", "z -> #y"),
        ("an element of an array", array, by_k("[k, 1.0]"), "k -> y", "k -> #y"),
        ("two elements of an array", array, by_k("[k, k]"), "k -> y", "k -> #y"),
        (
            "a named input, beside the wire of the output by another name",
            plain,
            format!("{m}{}", in_an_arm("            NODE = core.neg(m)\n", "    z = m\n    y = m\n")),
            "m -> y.a via (8, 32)\n    wire z -> y",
            "m -> #y.a via (8, 32)\n    wire z -> y",
        ),
        ("an order wire", plain, by_k("core.abs(x, after: k)"), "k -> y", "k -> #y"),
        ("the source of an arm", plain, by_k(&block("events", "k => yield x")), "k -> y", "k -> #y"),
        ("a carry", plain, by_k(&block("loop carry s = k", "until c")), "k -> y", "k -> #y"),
        ("a structure that holds a reader", plain, by_z(&in_a_body("j = core.abs(z)")), "z -> y", "z -> #y"),
        ("a structure that holds a node of its name", plain, by_z(&in_a_body("y = core.abs(z)").replace("yield j", "yield y")), "z -> y", "z -> #y"),
        ("a structure that yields the value", plain, by_k(&block("match c", "_ => yield k")), "k -> y", "k -> #y"),
        ("a structure that collects the value", array, by_k(&block("for i in 0..3", "collect k")), "k -> y", "k -> #y"),
        ("a structure that collects a value of its body, whose name another arm binds too", array, bound_twice("collect k"), "k -> y", "k -> #y"),
        ("both ends of a range, which are one input", array, by_k(&block("for i in k..k", "collect i")), "k -> y", "k -> #y"),
        ("a selector, the one input without a name, beside a reader", plain, by_z(&block("match z", &arm_that_reads_z("_"))), "z -> y", "z -> #y"),
        ("a duration, beside a reader", plain, by_z(&block("events", &arm_that_reads_z("timeout z"))), "z -> y", "z -> #y"),
        ("an `until`, beside a reader", plain, by_z(&block("loop", "j = core.abs(z)\n                until z")), "z -> y", "z -> #y"),
        (
            "an argument, beside a numbered element of the output",
            array,
            format!("{m}{}", in_an_arm("            k = m\n            NODE = core.neg(k)\n", "    z = m\n    y = [z, 1.0]\n")),
            "k -> y via (8, 32)\n    wire m -> y.0",
            "k -> #y via (8, 32)\n    wire m -> y.0",
        ),
    ] {
        let (given, wanted) = node_labelled(case, (signature, body.as_str()), before, after);
        if given != wanted {
            wrong.push((case, given));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Spec 11: the wire keeps its end at the output `y` when the line of the output reads its name, whatever the node `y` of the arm reads;
/// when that node reads the value by another name than that of the entry; when it reads another value of that name, by a named input; when only a node inside it reads that name, bound inside it too;
/// when the entry numbers an element of the output; when the node only has a unit, an error category or an element of the name of the
/// value (R-1, R-5); and when the line that gives the output is itself the node, in a file under repair whose lines wait for one another.
/// A line of the arm that only gives a new name, or that reads a field, is no node, and leaves the wire to the output. So does a node whose
/// label would name a wire that another entry names (`LC5007`), or several wires, unless exactly one of them reaches an input without a name
/// (`LC5006`).
#[test]
fn a_wire_that_the_node_does_not_take_keeps_its_end_at_the_output() {
    let plain = "(x: f64, c: bool) -> (y: f64)";
    let array = "(x: f64, c: bool) -> (y: [f64])";
    let m = "    m = core.abs(x)\n";
    let beside = |lines: &str, rest: &str| format!("{m}{}", in_an_arm(lines, rest));
    let numbered = "    z = m\n    y = [z, 1.0]\n";
    let by_z = |node: &str| format!("{m}    z = m\n{}", in_an_arm(&format!("            NODE = {node}\n"), "    y = m\n"));
    let block = |head: &str, first: &str, last: &str| format!("{head} {{\n                {first}\n                {last}\n            }}");
    let element = in_an_arm("            NODE = ui.get(x)\n", "    y = m\n");
    let mut wrong = Vec::new();
    for (case, signature, body, wire) in [
        ("the name that the output reads", plain, beside("            NODE = core.neg(m)\n", "    y = m\n"), "m -> y"),
        ("another name than the node reads", plain, beside("            NODE = core.neg(m)\n", "    z = m\n    y = m\n"), "z -> y"),
        ("a name that neither line reads", plain, beside("            k = m\n            NODE = core.neg(k)\n", "    z = m\n    y = z\n"), "m -> y"),
        ("a value that stays in the structure", array, bound_twice("j = core.abs(k)\n                collect j"), "k -> y"),
        ("a number", array, beside("            NODE = match m {\n                _ => yield x\n            }\n", numbered), "m -> y.0"),
        ("a number, beside an array", array, beside("            NODE = [m, 1.0]\n", numbered), "m -> y.0"),
        ("a line that only gives a new name", plain, beside("            k = m\n            NODE = k\n", "    y = m\n"), "k -> y"),
        (
            "a line that reads a field",
            "(s: Step, x: f64, c: bool) -> (y: Step)",
            format!("    k = s\n{}", in_an_arm("            NODE = k.low\n", "    y = s\n")),
            "k -> y",
        ),
        ("the node that gives the output", plain, "    k = y\n    NODE = core.add(k, 1.0)\n".to_owned(), "k -> y"),
        ("a unit", plain, by_z("core.with_unit(x, [z])"), "z -> y"),
        (
            "a unit, beside the value by another name",
            plain,
            format!("{m}    z = m\n{}", in_an_arm("            k = m\n            NODE = core.with_unit(k, [z])\n", "    y = m\n")),
            "z -> y",
        ),
        ("an error category", plain, by_z("errors.make(z.w)"), "z -> y"),
        ("an element", plain, format!("    m = x\n{element}}}\n\npanel {{\n    control x: numeric\n"), "x -> y"),
        ("an input that another entry names", plain, by_z("core.neg(z)"), "m -> y.x via (8, 32)\n    wire z -> y"),
        (
            "another value of the name",
            plain,
            beside(
                "            k = core.abs(1.0)\n            NODE = core.neg(k)\n",
                "    w = match c {\n        true => {\n            k = m\n            yield k\n        }\n        false => yield x\n    }\n    y = m\n",
            ),
            "k -> y",
        ),
        ("two arguments", plain, beside("            NODE = core.add(m, m)\n", "    w = m\n    y = w\n"), "m -> y"),
        (
            "two arguments, by two names",
            plain,
            format!("{m}    z = m\n{}", in_an_arm("            k = m\n            NODE = core.add(z, k)\n", "    y = m\n")),
            "z -> y",
        ),
        ("two fields", plain, by_z("Point { x: z, y: z }"), "z -> y"),
        ("an argument and an order wire", plain, by_z("core.abs(z, after: z)"), "z -> y"),
        ("a source that the body reads too", array, by_z(&block("for i in z", "j = core.abs(z)", "collect j")), "z -> y"),
        ("a next value from outside, in an array", array, by_z(&block("loop carry s = [0.0]", "next s = [z, 1.0]", "until c")), "z -> y"),
        ("two arms that yield the value", plain, by_z(&block("match c", "true => yield z", "false => yield z")), "z -> y"),
    ] {
        // An entry with a terminal follows the node, whatever the others do.
        let (given, wanted) = node_labelled(case, (signature, body.as_str()), wire, &wire.replace("y.x", "#y.x"));
        if given != wanted {
            wrong.push((case, given));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Spec 11: each arm has a node `y`, and `wire k -> y` ends at the node that reads `k`. That node takes the entry with its label; the
/// node `y` of the arm without `k` leaves it.
#[test]
fn a_label_takes_the_wire_of_the_node_that_reads_it_alone() {
    let body = |reader: &str, beside: &str| {
        format!(
            "    m = core.abs(x)\n    n = match c {{\n        true => {{\n            k = m\n            {reader} = core.neg(k)\n            yield y\n        \
             }}\n        false => {{\n            {beside} = core.abs(x)\n            yield y\n        }}\n    }}\n    y = m\n"
        )
    };
    let signature = "(x: f64, c: bool) -> (y: f64)";
    labels_the_node("the node that reads `k`", (signature, body("NODE", "y").as_str()), "k -> y", "k -> #y");
    labels_the_node("the node of the arm without `k`", (signature, body("y", "NODE").as_str()), "k -> y", "k -> y");
}

/// Commands.md 9.2: a node moved gets a label where the section names it by its line, and the wire that it reads by a second name
/// follows it (spec 11), as it follows a label that the user gives.
#[test]
fn the_wire_that_a_node_reads_by_a_second_name_follows_the_label_of_a_move() {
    let after = structures::node_that_reads_beside_an_output("#y: y")
        .replace("node y at (16, 24)", "node #y at (24, 24)")
        .replace("wire k -> y", "wire k -> #y");
    moves(&structures::node_that_reads_beside_an_output("y"), moving(&["@10"], 8, 0), vec![], &after);
}

/// Spec 11: `wire z -> y.x` names the wire into the node by its input, so `wire z -> y` stays at the output when the node moved gets
/// its label. Both would name one wire otherwise (`LC5007`).
#[test]
fn a_move_leaves_at_the_output_the_wire_whose_input_another_entry_names() {
    let entries = "    node y at (16, 24)\n    wire z -> y via (16, 16)\n    wire z -> y.x via (8, 8)\n";
    let moved = "    node #y at (24, 24)\n    wire z -> #y.x via (8, 8)\n    wire z -> y via (16, 16)\n";
    let before = structures::reads_the_value_of_an_output("            y = core.neg(z)\n", entries);
    let after = structures::reads_the_value_of_an_output("            #y: y = core.neg(z)\n", moved);
    moves(&before, moving(&["@10"], 8, 0), vec![], &after);
}

#[test]
fn the_nodes_of_one_move_are_in_one_frame() {
    let both = twice("", "", "");
    let error = run_with(&both, moving(&["@8", "@12"], 8, 0), vec![]).err().map(|error| (error.code, error.parameter));
    assert_eq!(error, Some(("params.invalid", Some("nodes"))));
    let error = run_with(&both, moving(&["m", "@8"], 8, 0), vec![]).err().map(|error| (error.code, error.parameter));
    assert_eq!(error, Some(("params.invalid", Some("nodes"))));
    refused(&both, moving(&["d"], 8, 0), "edit.ambiguous");
    refused(&both, moving(&[], 8, 0), "params.invalid");
}

#[test]
fn placing_a_node_where_it_is_changes_nothing() {
    let edited = run_with(&placed(PLACED), placing("b", 200, 80), vec![]).unwrap_or_else(|error| panic!("{error:?}"));
    assert!(edited.texts.is_empty());
    assert_eq!(edited.names.get("node").map(String::as_str), Some("b"));
    let error = run_with(&placed(PLACED), placing("b", 2_000_000, 80), vec![]).err().map(|error| (error.code, error.parameter));
    assert_eq!(error, Some(("params.invalid", Some("at"))));
}

#[test]
fn a_view_is_written_on_the_entry_of_its_node() {
    use labcraft_graph::View;
    gives(
        &placed(PLACED),
        viewing(&["b"], Some(View::Standard)),
        &placed("    node a at (40, 80) view compact\n    node b at (200, 80) view standard\n    wire a -> b via (120, 80)\n"),
    );
    gives(&placed(PLACED), viewing(&["a"], None), &placed("    node a at (40, 80)\n    node b at (200, 80)\n    wire a -> b via (120, 80)\n"));
    // A free node gets an entry with its view alone, which `default` takes away with the section.
    let compact = placed("    node a view compact\n");
    gives(TWO, viewing(&["a"], Some(View::Compact)), &compact);
    gives(&compact, viewing(&["a"], None), TWO);
}

#[test]
fn arranging_removes_the_entries_of_what_it_arranges() {
    // The whole function: every place and every route; a view stays.
    gives(&placed(PLACED), arranging(None, &[]), &placed("    node a view compact\n"));
    // A node alone: its place, not the route of a wire to a node that is not arranged.
    gives(&placed(PLACED), arranging(Some(&["b"]), &[]), &placed("    node a at (40, 80) view compact\n    wire a -> b via (120, 80)\n"));
    // Two nodes: the wires between them too.
    gives(&placed(PLACED), arranging(Some(&["a", "b"]), &[]), &placed("    node a view compact\n"));
    // A wire: its route alone.
    gives(&placed(PLACED), arranging(None, &["a -> b"]), &placed("    node a at (40, 80) view compact\n    node b at (200, 80)\n"));
    refused(&placed(PLACED), arranging(None, &["x -> b"]), "edit.unknown");
    refused(&placed(PLACED), arranging(Some(&["c"]), &[]), "edit.unknown");
    // Nothing to arrange: nothing changes.
    let edited = run(&text(TWO), arranging(None, &[])).unwrap_or_else(|error| panic!("{error:?}"));
    assert!(edited.texts.is_empty());
}

// What the independent review found (2026-11-17), each with its text written by hand.

#[test]
fn a_structure_with_no_name_gets_a_label_that_is_no_reserved_word() {
    // `_ = match …` starts on line 4, under the header; `match` is a reserved word, so its label is `#match_node`.
    let before = "fn f(x: f64, c: bool) -> (y: f64) {\n    _ = match c {\n        true => yield x\n        false => yield x\n    }\n    y = x\n}\n";
    moves(
        before,
        placing("@4", 40, 40),
        vec![],
        "fn f(x: f64, c: bool) -> (y: f64) {\n    #match_node: _ = match c {\n        true => yield x\n        false => yield x\n    }\n    y = x\n}\n\nlayout {\n    node #match_node at (40, 40)\n}\n",
    );
}

#[test]
fn a_node_on_the_line_of_its_structure_moves_from_its_own_place() {
    // `scaled` and `s` start on line 6; the drawing places the loop at (40, 40) in the frame of the function, and `s`
    // at (16, 24) in the frame of the loop.
    let before = "use core\n\nfn f(readings: [f64]) -> (out: [f64]) {\n    scaled = for x in readings { s = core.mul(x, 2.0)\n        collect s\n    }\n    out = scaled\n}\n";
    let edited = run_with(before, moving(&["s"], 8, 0), vec![place_of(6, "scaled", 40, 40), place_of(6, "s", 16, 24)]);
    let text = edited.unwrap_or_else(|error| panic!("{error:?}")).texts.get(FILE).cloned().unwrap_or_default();
    assert!(text.ends_with("\nlayout {\n    node s at (24, 24)\n}\n"), "{text}");
}

/// A name that is an input and an output of the function (R-2): reading it reads the input, and the line `err = …` binds
/// the output, so no wire closes a cycle through that line, and `from: err` is the input. The expected texts are written
/// by hand from spec R-2 and 5.2.
#[test]
fn reading_a_name_that_is_an_input_and_an_output_reads_the_input() {
    let before = "use visa\n\nfn f(r: string, err: error = none) -> (s: visa.Session, err: error) {\n    s, e1 = visa.open(r, err: err)\n    t, e2 = visa.open(r, err: e1)\n    err = e2\n}\n";
    let replace = |from: &str, to: &str| Op::WireConnect {
        file: FILE.to_owned(),
        from: from.to_owned(),
        to: to.to_owned(),
        replace: true,
        accept_mismatch: false,
        arm: None,
        through: None,
    };
    // `visa.open` reads the input `err`, not the line `err = e2`, which depends on `t`: no cycle; the wire is there
    // already, and nothing changes.
    let again = run(&text(before), replace("e1", "t.err")).unwrap_or_else(|error| panic!("{error:?}"));
    assert!(again.texts.is_empty(), "{:?}", again.texts);
    gives(
        before,
        replace("err", "t.err"),
        "use visa\n\nfn f(r: string, err: error = none) -> (s: visa.Session, err: error) {\n    s, e1 = visa.open(r, err: err)\n    t, e2 = visa.open(r, err: err)\n    err = e2\n}\n",
    );
    // A real cycle is still one.
    refused(before, replace("e2", "s.err"), "wire.cycle");
}

/// An output of a node named `node.output` is seen from the reader as a value is: from inside a loop to outside, it is
/// refused, and nothing is written (commands.md 6.7, `wire.connect`).
#[test]
fn an_output_named_by_its_node_is_seen_as_a_value_is() {
    let before = "use core\nuse time\n\nfn f(x: f64) -> (y: f64) {\n    t0, _ = time.now()\n    n = for v in [1.0, 2.0] {\n        w, _ = core.add(v, x)\n        collect w\n    }\n    y = x\n}\n";
    refused(before, connect("w.result", "t0.after"), "wire.out_of_scope");
}

/// The wires as a drawing would route them, written by hand for each text: `Table` otherwise.
struct Drawn {
    /// For a text that holds the first, these wires.
    by_text: Vec<(&'static str, Vec<crate::WireDrawn>)>,
}

impl Judge for Drawn {
    fn callable(&self, file: &str, call: &str) -> Lookup {
        Table.callable(file, call)
    }

    fn errors(&self, file: &str, text: &str) -> Vec<Diagnostic> {
        Table.errors(file, text)
    }

    fn template(&self, literal: &str) -> Result<Vec<String>, String> {
        Table.template(literal)
    }

    fn wires(&self, _: &str, text: &str) -> Vec<crate::WireDrawn> {
        self.by_text.iter().find(|(marker, _)| text.contains(marker)).map(|(_, wires)| wires.clone()).unwrap_or_default()
    }
}

fn drawn(name: &str, path: &[(i64, i64)]) -> crate::WireDrawn {
    let value = name.split(" -> ").next().unwrap_or_default().to_owned();
    crate::WireDrawn { name: name.to_owned(), value, body: 0, path: path.iter().map(|&(x, y)| (x * 100, y * 100)).collect() }
}

/// `Drawn`, with the open wires of the texts too.
struct Branches {
    drawn: Drawn,
    open: Vec<crate::OpenDrawn>,
}

impl Judge for Branches {
    fn callable(&self, file: &str, call: &str) -> Lookup {
        self.drawn.callable(file, call)
    }

    fn errors(&self, file: &str, text: &str) -> Vec<Diagnostic> {
        self.drawn.errors(file, text)
    }

    fn template(&self, literal: &str) -> Result<Vec<String>, String> {
        self.drawn.template(literal)
    }

    fn wires(&self, file: &str, text: &str) -> Vec<crate::WireDrawn> {
        self.drawn.wires(file, text)
    }

    fn open_wires(&self, _: &str, _: &str) -> Vec<crate::OpenDrawn> {
        self.open.clone()
    }
}

fn route(wire: &str, via: &[(i64, i64)]) -> Op {
    Op::WireRoute { file: FILE.to_owned(), wire: wire.to_owned(), arm: None, at: None, via: via.iter().map(|&(x, y)| Point { x, y }).collect() }
}

fn with_arm(op: Op, given: &str) -> Op {
    match op {
        Op::WireRoute { file, wire, via, .. } => Op::WireRoute { file, wire, arm: Some(given.to_owned()), at: None, via },
        other => other,
    }
}

/// The wires of [`WAITING`] as a drawing names them for `wire.route` (spec 11): a notifier by its name at the `events`.
fn waiting_wires() -> Vec<crate::WireDrawn> {
    vec![
        drawn("setpoint -> kept.setpoint", &[(0, 40), (40, 40)]),
        drawn("level -> kept.level", &[(0, 60), (40, 60)]),
        drawn("got -> kept", &[(60, 40), (100, 40)]),
        drawn("got -> kept", &[(60, 40), (100, 40)]),
        drawn("kept -> y", &[(140, 40), (200, 40)]),
    ]
}

/// The route of the notifier of an arm is written by its name (decision of the owner, 2026-12-09, #666); a `yield` that two
/// arms give keeps its automatic route (spec 11).
#[test]
fn the_source_of_an_arm_is_routed_and_a_yield_of_two_arms_is_not() {
    let judge = Drawn { by_text: vec![("fn f", waiting_wires())] };
    let routed = text(&format!(
        "{WAITING}
layout {{
    wire setpoint -> kept.setpoint via (20, 8)
}}
"
    ));
    for name in ["setpoint -> kept.source.setpoint", "setpoint -> kept.setpoint", "setpoint -> kept"] {
        let edited = run_judged(&judge, WAITING, route(name, &[(20, 8)])).unwrap_or_else(|error| panic!("{name}: {error:?}"));
        assert_eq!(edited.texts.get(FILE).map(String::as_str), Some(routed.as_str()), "{name}");
    }
    let error = run_judged(&judge, WAITING, route("got -> kept", &[(80, 8)])).err().map(|error| (error.code, error.parameter));
    assert_eq!(error, Some(("edit.ambiguous", Some("arm"))));
    let error = run_judged(&judge, WAITING, with_arm(route("got -> kept", &[(80, 8)]), "level(got)")).err();
    assert_eq!(error.as_ref().map(|error| (error.code, error.parameter)), Some(("params.invalid", Some("arm"))), "{error:?}");
    let error = run_judged(&judge, WAITING, with_arm(route("got -> kept", &[(80, 8)]), "stop")).err().map(|error| error.code);
    assert_eq!(error, Some("edit.unknown"));
}

/// A `yield` of one arm that bears the name of the selector keeps its automatic route too, and the refusal says why.
#[test]
fn a_yield_named_as_the_selector_is_not_routed() {
    let before = "fn f(x: i64) -> (r: i64) {\n    r = match x {\n        1 => yield x\n        _ => yield 0\n    }\n}\n";
    // The selector and the `yield` of `x`, both drawn `x -> r` for `layout` (spec 11).
    let wires = vec![drawn("x -> r", &[(0, 40), (40, 40)]), drawn("x -> r", &[(60, 40), (100, 40)])];
    let judge = Drawn { by_text: vec![("fn f", wires)] };
    let error = run_judged(&judge, before, with_arm(route("x -> r", &[(80, 8)]), "1")).err();
    assert_eq!(error.as_ref().map(|error| (error.code, error.parameter)), Some(("params.invalid", Some("arm"))), "{error:?}");
    let message = error.map(|error| error.message).unwrap_or_default();
    assert!(message.contains("selector") && !message.contains("several arms"), "{message}");
}

fn run_judged(judge: &dyn Judge, before: &str, op: Op) -> Result<Edited, EditError> {
    let before = text(before);
    let mut files = Files::new();
    files.insert(FILE, &before);
    apply(&files, &op, judge, &Limits::default())
}

const BRANCHED: &str = "use core\n\nfn f(x: f64) -> (y: f64, z: f64) {\n    a = core.abs(x)\n    y = core.abs(a)\n    z = core.abs(a)\n}\n";

/// Two readers of `a`: the trunk to `y` straight at height 40, and `z` below it.
fn two_readers() -> Vec<crate::WireDrawn> {
    vec![
        drawn("x -> a.x", &[(0, 40), (40, 40)]),
        drawn("a -> y.x", &[(100, 40), (200, 40)]),
        drawn("a -> z.x", &[(100, 40), (140, 40), (140, 120), (200, 120)]),
    ]
}

/// `wire.route` writes the `wire … via` entry of a wire, as short as the section can name it, in place of the one it
/// had (spec 11, commands.md 6.7).
#[test]
fn a_wire_routed_gets_its_entry() {
    let judge = Drawn { by_text: vec![("fn f", two_readers())] };
    let edited = run_judged(&judge, BRANCHED, route("a -> y.x", &[(120, 16)])).unwrap();
    let routed = text(&format!("{BRANCHED}\nlayout {{\n    wire a -> y via (120, 16)\n}}\n"));
    assert_eq!(edited.texts.get(FILE).map(String::as_str), Some(routed.as_str()));
    assert_eq!(edited.names.get("wire").map(String::as_str), Some("a -> y.x"));
    // Named without the input, it is the one wire from `a` to `y`; a second route takes the place of the first.
    let again = format!("{BRANCHED}\nlayout {{\n    wire a -> y via (120, 16)\n}}\n");
    let edited = run_judged(&judge, &again, route("a -> y", &[(120, 8), (160, 8)])).unwrap();
    let twice = text(&format!("{BRANCHED}\nlayout {{\n    wire a -> y via (120, 8) (160, 8)\n}}\n"));
    assert_eq!(edited.texts.get(FILE).map(String::as_str), Some(twice.as_str()));
}

#[test]
fn wire_route_refuses_what_it_cannot_route() {
    let judge = Drawn { by_text: vec![("fn f", two_readers())] };
    let refused_with = |op: Op, code: &str| {
        let error = run_judged(&judge, BRANCHED, op).unwrap_err();
        assert_eq!(error.code, code, "{error:?}");
        error
    };
    assert_eq!(refused_with(route("a -> y.x", &[]), "params.invalid").parameter, Some("via"));
    assert_eq!(refused_with(route("a -> y.x", &[(2_000_000, 0)]), "params.invalid").parameter, Some("via"));
    assert_eq!(refused_with(route("x -> y", &[(1, 1)]), "edit.unknown").parameter, Some("wire"));
    assert_eq!(refused_with(route("a y", &[(1, 1)]), "params.invalid").parameter, Some("wire"));
    // Not drawn: nothing to route.
    let error = run(&text(BRANCHED), route("a -> y.x", &[(1, 1)])).unwrap_err();
    assert_eq!((error.code, error.parameter), ("params.invalid", Some("wire")));
}

/// A junction follows its trunk (notation 2.5): its distance from the start of the segment it lies on, cut to the
/// length of that segment; when the trunk has another number of segments, the point goes and the junction is automatic.
#[test]
fn a_junction_follows_its_trunk() {
    // The branch to `z` leaves the trunk to `y` at (140, 40), 40 from the start of its only segment, which starts at
    // (100, 40).
    let before = format!("{BRANCHED}\nlayout {{\n    wire a -> z via (140, 40)\n}}\n");
    let branch = drawn("a -> z.x", &[(100, 40), (140, 40), (140, 120), (200, 120)]);
    let trunk_before = drawn("a -> y.x", &[(100, 40), (200, 40)]);
    // `a` moved down by 16: the trunk now starts at (100, 56), straight to `y` fixed at that height.
    let moved_straight = vec![drawn("a -> y.x", &[(100, 56), (200, 56)]), branch.clone()];
    let judge = Drawn { by_text: vec![("node a at (100, 56)", moved_straight), ("fn f", vec![trunk_before.clone(), branch.clone()])] };
    let move_a = Op::NodePlace { file: FILE.to_owned(), node: "a".to_owned(), at: Point { x: 100, y: 56 } };
    let edited = run_judged(&judge, &before, move_a.clone()).unwrap();
    let after = text(&format!("{BRANCHED}\nlayout {{\n    node a at (100, 56)\n    wire a -> z via (140, 56)\n}}\n"));
    assert_eq!(edited.texts.get(FILE).map(String::as_str), Some(after.as_str()));
    // A trunk that now bends: the point goes, and with it the entry, which held nothing else.
    let bent = vec![drawn("a -> y.x", &[(100, 56), (160, 56), (160, 40), (200, 40)]), branch.clone()];
    let judge = Drawn { by_text: vec![("node a at (100, 56)", bent), ("fn f", vec![trunk_before.clone(), branch.clone()])] };
    let edited = run_judged(&judge, &before, move_a.clone()).unwrap();
    let after = text(&format!("{BRANCHED}\nlayout {{\n    node a at (100, 56)\n}}\n"));
    assert_eq!(edited.texts.get(FILE).map(String::as_str), Some(after.as_str()));
    // A shorter segment cuts the distance to its length.
    let shorter = vec![drawn("a -> y.x", &[(100, 56), (120, 56)]), branch.clone()];
    let judge = Drawn { by_text: vec![("node a at (100, 56)", shorter), ("fn f", vec![trunk_before, branch])] };
    let edited = run_judged(&judge, &before, move_a).unwrap();
    let after = text(&format!("{BRANCHED}\nlayout {{\n    node a at (100, 56)\n    wire a -> z via (120, 56)\n}}\n"));
    assert_eq!(edited.texts.get(FILE).map(String::as_str), Some(after.as_str()));
}

/// The same when the node that the branch reaches shares its name with one of another arm: its entry designates the one wire that
/// matches it (spec 11), which the drawing names by the line of the node. The trunk, straight at 40, runs at 56 once `w` is placed.
#[test]
fn a_junction_of_a_branch_to_a_shared_name_follows_its_trunk() {
    let program = |entries: &str| {
        format!(
            "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {{\n    y = match c {{\n        true => {{\n            w = core.abs(x)\n            \
             t = core.add(w, 1)\n            u = core.mul(t, w)\n            yield u\n        }}\n        false => {{\n            \
             t = core.abs(x)\n            yield t\n        }}\n    }}\n}}\n\nlayout {{\n{entries}}}\n"
        )
    };
    let branch = drawn("w -> @9.a", &[(100, 40), (140, 40), (140, 120), (200, 120)]);
    let trunk = |height: i64| drawn("w -> u.b", &[(100, height), (200, height)]);
    let judge = Drawn { by_text: vec![("node w at (100, 56)", vec![trunk(56), branch.clone()]), ("fn f", vec![trunk(40), branch])] };
    let place = Op::NodePlace { file: FILE.to_owned(), node: "w".to_owned(), at: Point { x: 100, y: 56 } };
    let edited = run_judged(&judge, &program("    wire w -> t.a via (140, 40)\n"), place).unwrap();
    let after = text(&program("    node w at (100, 56)\n    wire w -> t.a via (140, 56)\n"));
    assert_eq!(edited.texts.get(FILE).map(String::as_str), Some(after.as_str()));
}

/// An open branch's junction follows its trunk too (notation 2.4, 2.5): the first point of an open wire that lies on a wire
/// of its value keeps its distance from the start of that segment, as a wire that ends on an input does.
#[test]
fn an_open_branch_junction_follows_its_trunk() {
    let before = format!("{BRANCHED}\nlayout {{\n    wire a -> ? via (140, 40) at (140, 120)\n}}\n");
    let trunk_before = drawn("a -> y.x", &[(100, 40), (200, 40)]);
    // `a` moved down by 16: the trunk now runs at height 56.
    let trunk_moved = drawn("a -> y.x", &[(100, 56), (200, 56)]);
    let wires = Drawn { by_text: vec![("node a at (100, 56)", vec![trunk_moved]), ("fn f", vec![trunk_before])] };
    let open = crate::OpenDrawn { value: "a".to_owned(), body: 0, at: (14000, 12000), via: vec![(14000, 4000)] };
    let judge = Branches { drawn: wires, open: vec![open] };
    let move_a = Op::NodePlace { file: FILE.to_owned(), node: "a".to_owned(), at: Point { x: 100, y: 56 } };
    let edited = run_judged(&judge, &before, move_a).unwrap();
    let after = text(&format!("{BRANCHED}\nlayout {{\n    node a at (100, 56)\n    wire a -> ? via (140, 56) at (140, 120)\n}}\n"));
    assert_eq!(edited.texts.get(FILE).map(String::as_str), Some(after.as_str()));
}

/// An open branch follows the trunk of the body that binds its value, not a wire of another body through its point: a
/// value read inside a loop keeps its name there, and its wires are in the frame of the loop (spec 11). Here the loop's
/// wire of `a` runs through the junction, and the trunk in the body of `a` does not: the junction stays where it is.
#[test]
fn an_open_branch_ignores_the_wires_of_another_body() {
    let before = format!("{BRANCHED}\nlayout {{\n    wire a -> ? via (140, 40) at (140, 120)\n}}\n");
    let trunk_before = crate::WireDrawn { body: 0, ..drawn("a -> y.x", &[(100, 24), (200, 24)]) };
    let inner_before = crate::WireDrawn { body: 1, ..drawn("a -> inner.x", &[(100, 40), (200, 40)]) };
    // `a` moved down by 16: its trunk runs at height 40, and the loop's wire at 56.
    let trunk_moved = crate::WireDrawn { body: 0, ..drawn("a -> y.x", &[(100, 40), (200, 40)]) };
    let inner_moved = crate::WireDrawn { body: 1, ..drawn("a -> inner.x", &[(100, 56), (200, 56)]) };
    let wires = Drawn { by_text: vec![("node a at (100, 56)", vec![inner_moved, trunk_moved]), ("fn f", vec![inner_before, trunk_before])] };
    let open = crate::OpenDrawn { value: "a".to_owned(), body: 0, at: (14000, 12000), via: vec![(14000, 4000)] };
    let judge = Branches { drawn: wires, open: vec![open] };
    let move_a = Op::NodePlace { file: FILE.to_owned(), node: "a".to_owned(), at: Point { x: 100, y: 56 } };
    let edited = run_judged(&judge, &before, move_a).unwrap();
    let after = text(&format!("{BRANCHED}\nlayout {{\n    node a at (100, 56)\n    wire a -> ? via (140, 40) at (140, 120)\n}}\n"));
    assert_eq!(edited.texts.get(FILE).map(String::as_str), Some(after.as_str()));
}

/// A junction lies on a wire of its own value (commands.md 9.1, "a wire of its value"). Here `go` is an input and an output: `y` reads the
/// input, and the line `go = …` gives the output (spec R-2), two values of one name. The wire into the output comes from its node at
/// (100, 120) and only crosses the wire of the input, at (140, 40). That point is no junction, so it stays when the other wire runs 16
/// lower.
#[test]
fn a_point_on_a_wire_of_another_value_of_the_same_name_stays() {
    let program = |placed: &str| {
        format!(
            "use core\n\nfn f(go: f64) -> (go: f64, y: f64) {{\n    go = core.abs(1.0)\n    y = core.abs(go)\n}}\n\nlayout {{\n{placed}    \
             wire go -> go via (140, 40) (140, 16)\n}}\n"
        )
    };
    let wires =
        |height: i64| vec![drawn("go -> y.x", &[(0, height), (200, height)]), drawn("go -> go", &[(100, 120), (140, 120), (140, 16), (300, 16)])];
    let judge = Drawn { by_text: vec![("node y at (200, 56)", wires(56)), ("fn f", wires(40))] };
    let edited = run_judged(&judge, &program(""), placing("y", 200, 56)).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(edited.texts.get(FILE), Some(&text(&program("    node y at (200, 56)\n"))));
}

/// The two tests below: `y` and `z` read the input `go`, and the line `go = …` gives the output of that name, whose wire starts at its node.
fn two_readers_of_an_input_beside_its_output(y: &str, placed: &str, via: &str) -> String {
    format!(
        "use core\n\nfn f(go: f64) -> (go: f64, y: f64, z: f64) {{\n    go = core.abs(1.0)\n    y = {y}\n    z = core.abs(go)\n}}\n\nlayout {{\n{placed}    \
         wire go -> z via {via}\n}}\n"
    )
}

/// A branch still follows a trunk of its own value beside a wire of another value of that name, here one that goes through the point too.
#[test]
fn a_junction_follows_the_trunk_of_its_value_beside_another_value_of_the_same_name() {
    let wires = |height: i64| {
        vec![
            drawn("go -> go", &[(100, 120), (140, 120), (140, 16), (300, 16)]),
            drawn("go -> y.x", &[(0, height), (200, height)]),
            drawn("go -> z.x", &[(0, height), (140, height), (140, 100), (200, 100)]),
        ]
    };
    let judge = Drawn { by_text: vec![("node y at (200, 56)", wires(56)), ("fn f", wires(40))] };
    let program = |placed: &str, via: &str| two_readers_of_an_input_beside_its_output("core.abs(go)", placed, via);
    let edited = run_judged(&judge, &program("", "(140, 40) (140, 100)"), placing("y", 200, 56)).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(edited.texts.get(FILE), Some(&text(&program("    node y at (200, 56)\n", "(140, 56) (140, 100)"))));
}

/// When the trunk goes, the other wires of the value say what became of the junction (commands.md 9.1). The wire into the output of its name is
/// none of them: the branch is alone, and keeps its whole route.
#[test]
fn a_branch_whose_trunk_goes_is_alone_beside_another_value_of_the_same_name() {
    let output = drawn("go -> go", &[(100, 120), (300, 120)]);
    let trunk = drawn("go -> y.x", &[(0, 40), (200, 40)]);
    let branch = drawn("go -> z.x", &[(0, 40), (140, 40), (140, 100), (200, 100)]);
    let judge = Drawn { by_text: vec![("y = core.abs()", vec![output.clone(), branch.clone()]), ("y = core.abs(go)", vec![output, trunk, branch])] };
    let program = |y: &str| two_readers_of_an_input_beside_its_output(y, "", "(140, 40) (140, 100)");
    let edited = run_judged(&judge, &program("core.abs(go)"), disconnect("go -> y.x")).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(edited.texts.get(FILE), Some(&text(&program("core.abs()"))));
}

/// `h = a` gives the wire of `a` a second name (spec 11), by which `y` reads it: the trunk of the branch to `z` is a wire of its value.
#[test]
fn a_junction_follows_a_trunk_read_by_a_second_name_of_its_value() {
    let program = |placed: &str, via: &str| {
        format!(
            "use core\n\nfn f(x: f64) -> (y: f64, z: f64) {{\n    a = core.abs(x)\n    h = a\n    y = core.abs(h)\n    z = core.abs(a)\n}}\n\nlayout {{\n\
             {placed}    wire a -> z via {via}\n}}\n"
        )
    };
    let wires = |height: i64| {
        vec![drawn("h -> y.x", &[(100, height), (200, height)]), drawn("a -> z.x", &[(100, height), (140, height), (140, 120), (200, 120)])]
    };
    let judge = Drawn { by_text: vec![("node y at (200, 56)", wires(56)), ("fn f", wires(40))] };
    let edited = run_judged(&judge, &program("", "(140, 40) (140, 120)"), placing("y", 200, 56)).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(edited.texts.get(FILE), Some(&text(&program("    node y at (200, 56)\n", "(140, 56) (140, 120)"))));
}

/// A branch that the command routes is as the command leaves it.
#[test]
fn a_branch_routed_is_as_the_command_leaves_it() {
    let before = format!("{BRANCHED}\nlayout {{\n    wire a -> z via (140, 40)\n}}\n");
    let branch = drawn("a -> z.x", &[(100, 40), (140, 40), (140, 120), (200, 120)]);
    let trunk = drawn("a -> y.x", &[(100, 40), (200, 40)]);
    let judge = Drawn { by_text: vec![("fn f", vec![trunk, branch])] };
    let edited = run_judged(&judge, &before, route("a -> z.x", &[(160, 40)])).unwrap();
    let after = text(&format!("{BRANCHED}\nlayout {{\n    wire a -> z via (160, 40)\n}}\n"));
    assert_eq!(edited.texts.get(FILE).map(String::as_str), Some(after.as_str()));
}

const LABELLED: &str = "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.abs(x)\n    #k: t = core.abs(a)\n    y = core.abs(t)\n}\n";

/// A node with a label is named by its label in `layout` and by its line in a command: both name it, and a second route
/// takes the place of the first (`LC5007` otherwise; spec 11).
#[test]
fn a_wire_to_a_node_with_a_label_is_routed_again_in_place() {
    let wires = vec![drawn("x -> a.x", &[(0, 40), (40, 40)]), drawn("a -> t.x", &[(80, 40), (120, 40)]), drawn("t -> y.x", &[(160, 40), (200, 40)])];
    let judge = Drawn { by_text: vec![("fn f", wires)] };
    let once = format!("{LABELLED}\nlayout {{\n    wire a -> #k via (40, 8)\n}}\n");
    let twice = text(&format!("{LABELLED}\nlayout {{\n    wire a -> #k via (48, 8)\n}}\n"));
    for name in ["a -> t.x", "a -> t", "a -> #k"] {
        let edited = run_judged(&judge, &once, route(name, &[(48, 8)])).unwrap_or_else(|error| panic!("{name}: {error:?}"));
        assert_eq!(edited.texts.get(FILE).map(String::as_str), Some(twice.as_str()), "{name}");
    }
    // "Arrange this wire" names it as the drawing does.
    let arranged = run_judged(
        &judge,
        &once,
        Op::LayoutArrange {
            file: FILE.to_owned(),
            nodes: None,
            wires: vec![WireName::new("a -> t.x")],
            terminals: Vec::new(),
            within: Default::default(),
        },
    )
    .unwrap();
    assert_eq!(arranged.texts.get(FILE).map(String::as_str), Some(text(LABELLED).as_str()));
}

/// Spec 11: the node `d` takes a label for the entry of the wire routed, since `d = x` in the arm has its name too. The other wire
/// into `d` keeps its route, and the wire routed has one entry (`LC5007`), in place of the one it had.
#[test]
fn a_wire_routed_into_a_node_that_gets_a_label_leaves_the_other_routes() {
    let program = |label: &str, entries: &str| {
        format!(
            "use core\n\nfn f(x: f64, z: f64, c: bool) -> (y: f64) {{\n    {label}d = core.add(x, z)\n    m = match c {{\n        true => {{\n            \
             d = x\n            yield d\n        }}\n        false => yield d\n    }}\n    y = m\n}}\n\nlayout {{\n{entries}}}\n"
        )
    };
    let wires = vec![drawn("x -> @6.a", &[(0, 40), (40, 40)]), drawn("z -> @6.b", &[(0, 60), (40, 60)])];
    let judge = Drawn { by_text: vec![("fn f", wires)] };
    let before = program("", "    wire x -> d via (8, 88)\n    wire z -> d.b via (8, 120)\n");
    let edited = run_judged(&judge, &before, route("x -> @6.a", &[(16, 40)])).unwrap_or_else(|error| panic!("{error:?}"));
    let after = text(&program("#d: ", "    wire x -> #d via (16, 40)\n    wire z -> #d.b via (8, 120)\n"));
    assert_eq!(edited.texts.get(FILE).map(String::as_str), Some(after.as_str()));
}

/// "Arrange this wire" names the wire as the drawing does, `x -> @6.a`, since `d = x` in the arm has the name of the node too
/// (commands.md 9.2). The entry says `wire x -> d.a`, which designates that wire all the same (spec 11), and goes.
#[test]
fn a_wire_to_a_node_named_by_its_line_is_arranged() {
    let program = |entries: &str| {
        format!(
            "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {{\n    d = core.add(x, 1)\n    m = match c {{\n        true => {{\n            \
             d = x\n            yield d\n        }}\n        false => yield d\n    }}\n    y = m\n}}\n\nlayout {{\n{entries}}}\n"
        )
    };
    let judge = Drawn { by_text: vec![("fn f", vec![drawn("x -> @6.a", &[(0, 40), (40, 40)])])] };
    let before = program("    node d at (40, 80)\n    wire x -> d.a via (8, 88)\n");
    let edited = run_judged(&judge, &before, arranging(None, &["x -> @6.a"])).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(edited.texts.get(FILE).map(String::as_str), Some(text(&program("    node d at (40, 80)\n")).as_str()));
}

/// The wires `names` as [`Drawn`] gives them for every text.
fn all_drawn(names: &[&str]) -> Drawn {
    Drawn { by_text: vec![("fn f", names.iter().map(|name| drawn(name, &[(0, 40), (40, 40)])).collect())] }
}

/// `text` with a node of its own in place of the line `d = x` of an arm: it has a label.
fn beside_a_node_with_a_label(text: &str) -> String {
    text.replace("            d = x\n", "            #d: d = core.abs(x)\n")
}

/// Commands.md 9.2: a name that several lines have names no node, though the drawing finds the wire, whose node it names by its
/// line. An entry of `layout` would designate that wire by the name (spec 11), and a command does not read it so.
#[test]
fn a_wire_is_not_routed_by_a_name_that_several_lines_have() {
    let second_name = structures::two_beside_a_second_name("d");
    for (case, before, wires, wire) in [
        ("a line that gives a second name", second_name.clone(), &["a -> @7.a"][..], "a -> d.a"),
        ("a node with a label", beside_a_node_with_a_label(&second_name), &["a -> @7.a"], "a -> d.a"),
        ("the line of an output", structures::node_beside_an_output(), &["m -> y", "x -> @8.x"], "x -> y"),
    ] {
        let routed = run_judged(&all_drawn(wires), &before, route(wire, &[(16, 40)]));
        let routed = routed.map(|edited| edited.texts).map_err(|error| (error.code, error.parameter));
        assert_eq!(routed, Err(("edit.ambiguous", Some("wire"))), "{case}");
    }
}

/// Spec 11: `a -> @8.a`, as the drawing names the wire, routes it. The node takes the label `#d`, which its entry `wire a -> d.a`
/// follows, so the new entry takes the place of that one (`LC5007`), and the wire of `a` to `b` has none.
#[test]
fn a_wire_named_by_the_line_of_its_node_has_one_entry_beside_another_wire_of_its_value() {
    let program = |label: &str, entries: &str| {
        structures::beside_a_second_name(&format!("    a = core.abs(x)\n    b = core.abs(a)\n    {label}d = core.add(a, 1)\n"), "d", entries)
    };
    let before = program("", "    wire a -> d.a via (8, 88)\n");
    let edited = run_judged(&all_drawn(&["a -> b.x", "a -> @8.a"]), &before, route("a -> @8.a", &[(16, 40)]));
    let edited = edited.unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(edited.texts.get(FILE), Some(&text(&program("#d: ", "    wire a -> #d via (16, 40)\n"))));
}

/// Commands.md 9.2: "Arrange this wire" by a name that several nodes have is refused, one of them with a label too, unless an entry
/// has that name, its input given or left out as typed: `wire a -> d.a` designates the wire into the node without a label (spec 11),
/// and goes. The line `d = x` draws no node, so `d` is the name of one. A wire drawn by the name given, here to an element of the
/// output `y`, is that wire.
#[test]
fn a_wire_is_arranged_by_a_name_of_several_nodes_only_when_it_has_an_entry() {
    let program = |entries: &str| structures::beside_a_second_name("    a = core.abs(x)\n    d = core.add(a, 1)\n", "d", entries);
    let alone = "    node a at (40, 80)\n";
    let routed = |wire: &str| beside_a_node_with_a_label(&program(&format!("{alone}    wire {wire} via (120, 96)\n")));
    let arm = "            y = core.abs(x)\n            yield y\n        }\n";
    let array = format!(
        "use core\n\nfn f(x: f64, c: bool) -> (y: [f64]) {{\n    m = match c {{\n        true => {{\n{arm}        false => {{\n{arm}    }}\n    y = [m, 1.0]\n}}\n"
    );
    let ambiguous: Result<Option<String>, _> = Err(("edit.ambiguous", Some("wires")));
    for (case, before, drawn, wire, after) in [
        ("two nodes", beside_a_node_with_a_label(&program(alone)), "a -> @7.a", "a -> d.a", ambiguous.clone()),
        ("two nodes, the entry without the input", routed("a -> d"), "a -> @7.a", "a -> d.a", ambiguous.clone()),
        ("two nodes, the entry alone with the input", routed("a -> d.a"), "a -> @7.a", "a -> d", ambiguous.clone()),
        ("two nodes, with the entry", routed("a -> d.a"), "a -> @7.a", "a -> d.a", Ok(Some(text(&beside_a_node_with_a_label(&program(alone)))))),
        ("one node", program(alone), "a -> @7.a", "a -> d.a", Ok(None)),
        ("a wire of that name", array, "m -> y.0", "m -> y.0", Ok(None)),
    ] {
        let arranged = run_judged(&all_drawn(&[drawn]), &before, arranging(None, &[wire]));
        let arranged = arranged.map(|edited| edited.texts.get(FILE).cloned()).map_err(|error| (error.code, error.parameter));
        assert_eq!(arranged, after, "{case}");
    }
}

/// Notation 2.5: when the wire that a junction lay on goes with its reader, the junction goes too, since another wire of its value is
/// left and does not go through it. The wire of the entry itself does not count: the drawing names it `a -> @9.a` before the command
/// and `a -> @8.a` after, since a line above `d` went.
#[test]
fn a_junction_goes_with_its_trunk_when_the_line_of_its_node_changes() {
    let program = |lines: &str, via: &str| {
        let lines = format!("    a = core.abs(x)\n{lines}    d = core.add(a, 1)\n");
        structures::beside_a_second_name(&lines, "d", &format!("    wire a -> d.a via {via}\n"))
    };
    let (trunk, other) = ("    b = core.mul(a, 1)\n", "    cc = core.abs(a)\n");
    let into_cc = drawn("a -> cc.x", &[(0, 40), (0, 60), (40, 60)]);
    let into_d = |name: &str| drawn(name, &[(0, 40), (8, 40), (8, 88), (40, 88)]);
    let before = vec![drawn("a -> b.a", &[(0, 40), (40, 40)]), into_cc.clone(), into_d("a -> @9.a")];
    let judge = Drawn { by_text: vec![(trunk, before), ("fn f", vec![into_cc, into_d("a -> @8.a")])] };
    let text_before = program(&format!("{trunk}{other}"), "(8, 40) (8, 88)");
    let edited = run_judged(&judge, &text_before, delete(&["b"])).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(edited.texts.get(FILE), Some(&text(&program(other, "(8, 88)"))));
}

/// The program of the three tests of a junction on the wire of `a` to `d`, which the drawing names by its line since `twin`, a line of an
/// arm, has the name `d` too. `above` is a line above `d`. The branch to `cc` leaves that wire at the first point of its entry, `via`.
fn a_branch_of_the_wire_to_a_shared_name(above: &str, label: &str, twin: &str, entries: &str, via: &str) -> String {
    let lines = format!("    a = core.abs(x)\n{above}    cc = core.abs(a)\n    {label}d = core.add(a, 1)\n");
    structures::beside_a_second_name(&lines, "d", &format!("{entries}    wire a -> cc via {via}\n"))
        .replace("            d = x\n", &format!("            {twin}\n"))
}

/// The wires of [`a_branch_of_the_wire_to_a_shared_name`], which start at this height: `into_d`, and the branch.
fn a_trunk_and_its_branch(into_d: &str, height: i64) -> Vec<crate::WireDrawn> {
    vec![drawn("a -> cc.x", &[(0, height), (8, height), (8, 88), (40, 88)]), drawn(into_d, &[(0, height), (40, height)])]
}

/// Notation 2.5: a junction follows its trunk, here the wire of `a` to `d`, drawn 16 higher when `b`, a line above `d`, goes. The
/// drawing names that wire `a -> @9.a` before the command and `a -> @8.a` after. It is the same wire when `d` can be told from the
/// other line of its name in both texts (spec 11). Two nodes of one name without a label cannot: the trunk counts as renamed, no wire
/// left goes through the junction, and its point goes.
#[test]
fn a_junction_follows_its_trunk_to_a_node_whose_line_changes() {
    for (case, label, twin, via) in [
        ("a second name", "", "d = x", "(8, 24) (8, 88)"),
        ("a label, and a second name", "#k: ", "d = x", "(8, 24) (8, 88)"),
        ("another node with a label", "", "#k: d = core.abs(x)", "(8, 24) (8, 88)"),
        ("a label, and another node", "#k: ", "d = core.abs(x)", "(8, 24) (8, 88)"),
        ("two nodes without a label", "", "d = core.abs(x)", "(8, 88)"),
    ] {
        let program = |above: &str, via: &str| a_branch_of_the_wire_to_a_shared_name(above, label, twin, "", via);
        let above = "    b = core.mul(a, 1)\n";
        let judge = Drawn { by_text: vec![(above, a_trunk_and_its_branch("a -> @9.a", 40)), ("fn f", a_trunk_and_its_branch("a -> @8.a", 24))] };
        let edited = run_judged(&judge, &program(above, "(8, 40) (8, 88)"), delete(&["b"])).unwrap_or_else(|error| panic!("{case}: {error:?}"));
        assert_eq!(edited.texts.get(FILE), Some(&text(&program("", via))), "{case}");
    }
}

/// The node `d` takes a label when it is placed, since another line has its name (commands.md 9.2), and its line stays: its wire,
/// drawn 16 higher, is the trunk of the junction before and after.
#[test]
fn a_junction_follows_its_trunk_to_a_node_that_gets_a_label() {
    for (case, twin, label) in [
        ("a second name", "d = x", "#d"),
        ("another node with a label", "#d: d = core.abs(x)", "#d2"),
        ("another node without a label", "d = core.abs(x)", "#d"),
    ] {
        let judge =
            Drawn { by_text: vec![("    node #", a_trunk_and_its_branch("a -> @8.a", 24)), ("fn f", a_trunk_and_its_branch("a -> @8.a", 40))] };
        let before = a_branch_of_the_wire_to_a_shared_name("", "", twin, "", "(8, 40) (8, 88)");
        let edited = run_judged(&judge, &before, placing("@8", 160, 80)).unwrap_or_else(|error| panic!("{case}: {error:?}"));
        let entry = format!("    node {label} at (160, 80)\n");
        let after = a_branch_of_the_wire_to_a_shared_name("", &format!("{label}: "), twin, &entry, "(8, 24) (8, 88)");
        assert_eq!(edited.texts.get(FILE), Some(&text(&after)), "{case}");
    }
}

/// The node `d` has the label `#k`, and the line `d = x` goes with the structure `m` that holds it. The drawing names the trunk
/// `a -> @8.a` before the command and `a -> d.a` after, by the name of the line and not by the label (commands.md 9.2).
#[test]
fn a_junction_follows_its_trunk_when_the_other_line_of_the_name_goes() {
    let judge =
        Drawn { by_text: vec![("    m = match c {\n", a_trunk_and_its_branch("a -> @8.a", 40)), ("fn f", a_trunk_and_its_branch("a -> d.a", 24))] };
    let before = a_branch_of_the_wire_to_a_shared_name("", "#k: ", "d = x", "", "(8, 40) (8, 88)");
    let edited = run_judged(&judge, &before, delete(&["m"])).unwrap_or_else(|error| panic!("{error:?}"));
    let after = "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {\n    a = core.abs(x)\n    cc = core.abs(a)\n    #k: d = core.add(a, 1)\n    y = ?\n}\n\nlayout {\n    wire a -> cc via (8, 24) (8, 88)\n}\n";
    assert_eq!(edited.texts.get(FILE), Some(&text(after)));
}

/// After a command, the wire of each entry with waypoints is found through one index of the nodes. This test guards against a
/// timeout: with this many entries into a node that the drawing names by its line, a walk of the function for each entry takes about a
/// minute instead of a second. It asserts no bound on the cost. The junction of the first entry shows that the entries were found: it
/// lies on the wire of `s000000` to `t`, 8 from its start, and follows that wire, drawn 16 lower after the command (notation 2.5).
#[test]
fn a_command_beside_many_wires_into_a_node_named_by_its_line_is_linear() {
    let many = 20_000;
    let values: String = (0..many).map(|at| format!("    s{at:06} = core.abs(x)\n")).collect();
    let array = (0..many).map(|at| format!("s{at:06}")).collect::<Vec<_>>().join(", ");
    let others: String = (1..many).map(|at| format!("    wire s{at:06} -> d.{at} via (8, 8)\n")).collect();
    // In canonical order (spec 5.2), without which no node is named by its line.
    let program = |entries: &str| {
        format!(
            "use core\n\nfn f(x: f64, v: [f64], c: bool) -> (y: [f64]) {{\n    a = core.abs(x)\n{values}    d = [{array}]\n    m = match c {{\n        \
             true => {{\n            d = v\n            yield d\n        }}\n        false => yield d\n    }}\n    t = core.abs(s000000)\n    \
             y = m\n}}\n\nlayout {{\n{entries}{others}}}\n"
        )
    };
    // `a` is on line 6 of the text, and `d` follows the values.
    let line = 7 + many;
    let wires = |height: i64| -> Vec<crate::WireDrawn> {
        // The two wires of `s000000` start at one point.
        let start = |at: usize| if at == 0 { height } else { 40 };
        let into_d = (0..many).map(|at| drawn(&format!("s{at:06} -> @{line}.{at}"), &[(0, start(at)), (0, 40), (40, 40)]));
        into_d.chain([drawn("s000000 -> t.x", &[(0, height), (40, height)])]).collect()
    };
    let judge = Drawn { by_text: vec![("    node a at (40, 80)\n", wires(24)), ("fn f", wires(8))] };
    let before = program("    wire s000000 -> d.0 via (8, 8)\n");
    let edited = run_judged(&judge, &before, placing("a", 40, 80)).unwrap_or_else(|error| panic!("{error:?}"));
    let after = text(&program("    node a at (40, 80)\n    wire s000000 -> d.0 via (8, 24)\n"));
    assert!(edited.texts.get(FILE) == Some(&after), "the junction did not follow, or another entry changed");
}

/// An entry finds its wire among those that it can name. The two tests below guard against a timeout: a walk of all the wires of its value for each
/// entry takes 40 million steps in the first and 400 million in the second. They assert no bound on the cost.
///
/// Here each of many arms binds `k` and holds a node `t` that reads it, and each entry `k -> t.x` can name any of their wires, so it names none.
#[test]
fn a_command_beside_many_entries_of_a_name_that_many_bodies_bind_is_linear() {
    let (arms, entries) = (2_000, 20_000);
    let arm = |at: usize| {
        let pattern = if at + 1 == arms { "_".to_owned() } else { at.to_string() };
        format!("        {pattern} => {{\n            k = core.abs(x)\n            t = core.abs(k)\n            yield t\n        }}\n")
    };
    let body: String = (0..arms).map(arm).collect();
    let program = |placed: &str| {
        let wires = "    wire k -> t.x via (8, 8)\n".repeat(entries);
        format!(
            "use core\n\nfn f(x: f64, n: i64) -> (y: f64) {{\n    a = core.abs(x)\n    m = match n {{\n{body}    }}\n    y = core.add(a, m)\n}}\n\n\
             layout {{\n{placed}{wires}}}\n"
        )
    };
    // `t` of the first arm is on line 10 of the text, and that of each arm five lines below the one before.
    let wires: Vec<crate::WireDrawn> =
        (0..arms).map(|at| crate::WireDrawn { body: at + 1, ..drawn(&format!("k -> @{}.x", 10 + 5 * at), &[(0, 8), (40, 8)]) }).collect();
    let judge = Drawn { by_text: vec![("fn f", wires)] };
    let edited = run_judged(&judge, &program(""), placing("a", 40, 80)).unwrap_or_else(|error| panic!("{error:?}"));
    assert!(edited.texts.get(FILE) == Some(&text(&program("    node a at (40, 80)\n"))), "an entry changed");
}

/// Here one node reads one value in many places, each with an entry of its own. The junction of the first entry shows that the entries find their
/// wires: it lies on the wire of `x` to `a`, which is drawn 16 lower after the command (notation 2.5), and no other wire goes through the point of
/// another entry.
#[test]
fn a_command_beside_many_entries_that_differ_by_their_input_is_linear() {
    let many = 20_000;
    let array = vec!["x"; many].join(", ");
    let program = |placed: &str, first: &str| {
        let mut wires: Vec<String> = (1..many).map(|at| format!("    wire x -> d.{at} via ({}, 400)\n", 8 + 8 * at)).collect();
        wires.push(format!("    wire x -> d.0 via {first}\n"));
        wires.sort_unstable();
        format!(
            "use core\n\nfn f(x: f64) -> (y: [f64], z: f64) {{\n    a = core.abs(x)\n    d = [{array}]\n    y = d\n    z = a\n}}\n\nlayout {{\n{placed}{}}}\n",
            wires.concat()
        )
    };
    let wires = |height: i64| -> Vec<crate::WireDrawn> {
        let into_d = (0..many).map(|at| drawn(&format!("x -> d.{at}"), &[(0, height), (0, 60), (40, 60)]));
        into_d.chain([drawn("x -> a.x", &[(0, height), (40, height)])]).collect()
    };
    let judge = Drawn { by_text: vec![("    node a at (40, 80)\n", wires(24)), ("fn f", wires(8))] };
    let edited = run_judged(&judge, &program("", "(8, 8)"), placing("a", 40, 80)).unwrap_or_else(|error| panic!("{error:?}"));
    let after = text(&program("    node a at (40, 80)\n", "(8, 24)"));
    assert!(edited.texts.get(FILE) == Some(&after), "the junction did not follow, or another entry changed");
}

/// From inside a structure, `s -> z` is the wire to `until`, the input without a name, not the one into the loop
/// (spec 11).
#[test]
fn a_wire_to_until_is_routed() {
    let looping = "fn f(s: bool) -> (z: bool) {\n    z = loop carry a = s {\n        next a = a\n        until s\n    }\n}\n";
    let wires = vec![drawn("s -> z.a", &[(0, 40), (40, 40)]), drawn("s -> z.s", &[(0, 40), (40, 56)]), drawn("s -> z", &[(0, 16), (60, 16)])];
    let judge = Drawn { by_text: vec![("fn f", wires)] };
    let edited = run_judged(&judge, looping, route("s -> z", &[(16, 4), (40, 4)])).unwrap();
    let after = text(&format!("{looping}\nlayout {{\n    wire s -> z via (16, 4) (40, 4)\n}}\n"));
    assert_eq!(edited.texts.get(FILE).map(String::as_str), Some(after.as_str()));
}

/// A command that adds names, which the two texts then read in another order, still moves the junction with its trunk.
#[test]
fn a_junction_follows_its_trunk_whatever_names_a_command_adds() {
    let before = format!("{BRANCHED}\nlayout {{\n    wire a -> z via (140, 40)\n}}\n");
    let branch = drawn("a -> z.x", &[(100, 40), (140, 40), (140, 120), (200, 120)]);
    let trunk_before = drawn("a -> y.x", &[(100, 40), (200, 40)]);
    let trunk_after = drawn("a -> y.x", &[(100, 56), (200, 56)]);
    let judge = Drawn { by_text: vec![("aa = core.abs()", vec![trunk_after, branch.clone()]), ("fn f", vec![trunk_before, branch])] };
    let add = Op::NodeAdd {
        file: FILE.to_owned(),
        call: "core.abs".to_owned(),
        at: None,
        name: Some("aa".to_owned()),
        into: None,
        within: Default::default(),
    };
    let edited = run_judged(&judge, &before, add).unwrap();
    let written = edited.texts.get(FILE).unwrap();
    assert!(written.contains("    wire a -> z via (140, 56)\n"), "{written}");
}

const LOOPING: &str = "fn f(s: bool) -> (z: bool) {\n    z = loop carry a = s {\n        next a = a\n        until s\n    }\n}\n";

/// `s` reaches `z` by three wires; `s -> z` is the one to `until`, which reaches an input without a name (spec 11).
fn looping_wires() -> Vec<crate::WireDrawn> {
    vec![drawn("s -> z.a", &[(0, 40), (40, 40)]), drawn("s -> z.s", &[(0, 40), (40, 56)]), drawn("s -> z", &[(0, 16), (60, 16)])]
}

/// The entry `s -> z` designates the wire to `until` alone: routing or arranging another wire of `s` to `z` keeps it.
#[test]
fn an_entry_without_its_input_is_the_route_of_one_wire() {
    let before = format!("{LOOPING}\nlayout {{\n    wire s -> z via (16, 4) (40, 4)\n}}\n");
    let judge = Drawn { by_text: vec![("fn f", looping_wires())] };
    let edited = run_judged(&judge, &before, route("s -> z.s", &[(20, 50)])).unwrap();
    let written = edited.texts.get(FILE).unwrap();
    assert!(written.contains("    wire s -> z via (16, 4) (40, 4)\n") && written.contains("    wire s -> z.s via (20, 50)\n"), "{written}");
    // Arranging `s -> z.s` takes its entry, and leaves the other.
    let both = format!("{LOOPING}\nlayout {{\n    wire s -> z via (16, 4) (40, 4)\n    wire s -> z.s via (20, 50)\n}}\n");
    let edited = run_judged(&judge, &both, arranging(None, &["s -> z.s"])).unwrap();
    let written = edited.texts.get(FILE).unwrap();
    assert!(written.contains("    wire s -> z via (16, 4) (40, 4)\n") && !written.contains("z.s via"), "{written}");
    // Arranging `s -> z` takes the entry of the wire to `until` alone.
    let edited = run_judged(&judge, &both, arranging(None, &["s -> z"])).unwrap();
    let written = edited.texts.get(FILE).unwrap();
    assert!(!written.contains("wire s -> z via") && written.contains("    wire s -> z.s via (20, 50)\n"), "{written}");
}

/// When a junction goes, the entry that it leaves with no point goes with it; an entry that the file writes with no
/// point stays.
#[test]
fn a_junction_that_goes_takes_only_its_own_entry() {
    let before = format!("{BRANCHED}\nlayout {{\n    wire a -> z via (140, 40)\n    wire a -> y\n}}\n");
    let branch = drawn("a -> z.x", &[(100, 40), (140, 40), (140, 120), (200, 120)]);
    let trunk_before = drawn("a -> y.x", &[(100, 40), (200, 40)]);
    // After, the trunk has another number of segments, and no longer goes through the junction.
    let trunk_after = drawn("a -> y.x", &[(100, 40), (120, 40), (120, 80), (200, 80)]);
    let judge = Drawn { by_text: vec![("aa = core.abs()", vec![trunk_after, branch.clone()]), ("fn f", vec![trunk_before, branch])] };
    let add = Op::NodeAdd {
        file: FILE.to_owned(),
        call: "core.abs".to_owned(),
        at: None,
        name: Some("aa".to_owned()),
        into: None,
        within: Default::default(),
    };
    let edited = run_judged(&judge, &before, add).unwrap();
    let written = edited.texts.get(FILE).unwrap();
    assert!(!written.contains("a -> z") && written.contains("    wire a -> y\n"), "{written}");
}

/// A junction that its trunk would take off the grid of units goes: the file could not write it on the trunk.
#[test]
fn a_junction_off_the_grid_of_units_goes() {
    let before = format!("{BRANCHED}\nlayout {{\n    wire a -> z via (140, 40) (160, 120)\n}}\n");
    let branch = drawn("a -> z.x", &[(100, 40), (140, 40), (140, 120), (200, 120)]);
    let trunk_before = drawn("a -> y.x", &[(100, 40), (200, 40)]);
    let mut trunk_after = drawn("a -> y.x", &[(100, 40), (200, 40)]);
    trunk_after.path = vec![(10_000, 5_650), (20_000, 5_650)];
    let judge = Drawn { by_text: vec![("aa = core.abs()", vec![trunk_after, branch.clone()]), ("fn f", vec![trunk_before, branch])] };
    let add = Op::NodeAdd {
        file: FILE.to_owned(),
        call: "core.abs".to_owned(),
        at: None,
        name: Some("aa".to_owned()),
        into: None,
        within: Default::default(),
    };
    let edited = run_judged(&judge, &before, add).unwrap();
    let written = edited.texts.get(FILE).unwrap();
    assert!(written.contains("    wire a -> z via (160, 120)\n"), "{written}");
}

/// When no wire after the command has the name of the trunk of a junction, the other wires of its value in its frame say
/// what became of it (notation 2.5, decision of the owner, 2026-11-25). None left: the trunk was removed and the branch
/// is alone, so it keeps its whole route. `node.set_template` removes the wire of a field that goes.
#[test]
fn a_branch_keeps_its_route_when_its_trunk_is_removed_by_a_template() {
    const FORMAT: &str = "use string\n\nfn f(x: f64) -> (y: string) {\n    text = string.format(\"{v} {w}\", v: x, w: x)\n    y = text\n}\n";
    let before = format!("{FORMAT}\nlayout {{\n    wire x -> text.w via (100, 40) (100, 60)\n}}\n");
    // `x -> text.v` runs straight at height 40: (100, 40) lies on it, so the first point of the route of `x -> text.w` is
    // read as a branch of it. After, only `x -> text.w` is left, with the same path: nothing else has the value `x`, the
    // route stays whole, and the text after is the text of the template alone, the layout as it was.
    let trunk = drawn("x -> text.v", &[(0, 40), (200, 40)]);
    let branch = || drawn("x -> text.w", &[(0, 40), (100, 40), (100, 60), (200, 60)]);
    let judge = Drawn { by_text: vec![("format(\"{w}\"", vec![branch()]), ("fn f", vec![trunk, branch()])] };
    let op = Op::NodeSetTemplate { file: FILE.to_owned(), node: "text".to_owned(), template: "\"{w}\"".to_owned() };
    let edited = run_judged(&judge, &before, op).unwrap();
    let after = "use string\n\nfn f(x: f64) -> (y: string) {\n    text = string.format(\"{w}\", w: x)\n    y = text\n}\n";
    let after = text(&format!("{after}\nlayout {{\n    wire x -> text.w via (100, 40) (100, 60)\n}}\n"));
    assert_eq!(edited.texts.get(FILE).map(String::as_str), Some(after.as_str()));
}

/// The same for any command that removes a wire: `wire.disconnect` of the trunk, and `node.delete` of its reader.
#[test]
fn a_branch_keeps_its_route_when_its_trunk_is_disconnected_or_deleted() {
    let layout = "\nlayout {\n    wire a -> z via (140, 40) (140, 100)\n}\n";
    let trunk = drawn("a -> y.x", &[(100, 40), (200, 40)]);
    let branch = || drawn("a -> z.x", &[(100, 40), (140, 40), (140, 100), (200, 120)]);
    // Before: `a -> z` leaves `a -> y` at (140, 40), which lies on it. After: `z` is the only reader of `a`, drawn as it
    // was, and the entry, written by hand, is the one before.
    let judge = Drawn { by_text: vec![("y = core.abs()", vec![branch()]), ("y = core.abs(a)", vec![trunk, branch()])] };
    let disconnected = run_judged(&judge, &format!("{BRANCHED}{layout}"), disconnect("a -> y.x")).unwrap();
    let written = BRANCHED.replace("y = core.abs(a)", "y = core.abs()");
    assert_eq!(disconnected.texts.get(FILE).map(String::as_str), Some(text(&format!("{written}{layout}")).as_str()));
    // `y` bound to a local, deleted: its line goes, and with it the wire into it.
    let local = BRANCHED.replace("(y: f64, z: f64)", "(z: f64)");
    let trunk = drawn("a -> y.x", &[(100, 40), (200, 40)]);
    let judge = Drawn { by_text: vec![("y = core.abs(a)", vec![trunk, branch()]), ("fn f", vec![branch()])] };
    let deleted = run_judged(&judge, &format!("{local}{layout}"), delete(&["y"])).unwrap();
    let written = local.replace("    y = core.abs(a)\n", "");
    assert_eq!(deleted.texts.get(FILE).map(String::as_str), Some(text(&format!("{written}{layout}")).as_str()));
}

/// A wire of another frame that has the name of the trunk is not the trunk: the branch is alone in its frame, and keeps
/// its whole route.
#[test]
fn the_trunk_is_looked_for_in_the_frame_of_the_branch() {
    let before = format!("{BRANCHED}\nlayout {{\n    wire a -> z via (140, 40) (140, 100)\n}}\n");
    let trunk = drawn("a -> y.x", &[(100, 40), (200, 40)]);
    let branch = || drawn("a -> z.x", &[(100, 40), (140, 40), (140, 100), (200, 120)]);
    // After, a wire of the same name is drawn in the frame 1, far from the point: followed, it would move the point to
    // (140, 300).
    let mut elsewhere = drawn("a -> y.x", &[(100, 300), (200, 300)]);
    elsewhere.body = 1;
    let judge = Drawn { by_text: vec![("y = core.abs()", vec![branch(), elsewhere]), ("y = core.abs(a)", vec![trunk, branch()])] };
    let edited = run_judged(&judge, &before, disconnect("a -> y.x")).unwrap();
    let written = edited.texts.get(FILE).unwrap();
    assert!(written.contains("    wire a -> z via (140, 40) (140, 100)\n"), "{written}");
}

/// The reader of the trunk is renamed: the trunk has another name, and is drawn after on a path that no longer goes
/// through the point. Some wires of the value remain, none through the point: the point goes (decision of the owner,
/// 2026-11-25).
#[test]
fn a_junction_goes_when_its_trunk_is_renamed_and_moved() {
    const LOCAL: &str =
        "use core\n\nfn f(x: f64) -> (r: f64, z: f64) {\n    a = core.abs(x)\n    y = core.abs(a)\n    r = core.abs(y)\n    z = core.abs(a)\n}\n";
    let before = format!("{LOCAL}\nlayout {{\n    wire a -> z via (140, 40) (140, 100)\n}}\n");
    let branch = || drawn("a -> z.x", &[(100, 40), (140, 40), (140, 100), (200, 120)]);
    let trunk = drawn("a -> y.x", &[(100, 40), (200, 40)]);
    // After `value.rename` of `y` to `q`, the trunk is `a -> q.x`, drawn with two more bends: (140, 40) is off it.
    let renamed = drawn("a -> q.x", &[(100, 40), (120, 40), (120, 60), (200, 60)]);
    let judge = Drawn { by_text: vec![("q = core.abs(a)", vec![renamed, branch()]), ("y = core.abs(a)", vec![trunk, branch()])] };
    let rename = Op::ValueRename { file: FILE.to_owned(), value: "y".to_owned(), name: "q".to_owned() };
    let edited = run_judged(&judge, &before, rename).unwrap();
    // The rename writes `q` for `y` in the two lines that name it, and the order of lines of spec 5.2 puts them `a`, `q`,
    // `r` (which reads `q`), `z`: by name, among the lines whose inputs are written. The first point of the entry goes.
    let after = LOCAL.replace("y = core.abs(a)", "q = core.abs(a)").replace("core.abs(y)", "core.abs(q)");
    let after = text(&format!("{after}\nlayout {{\n    wire a -> z via (140, 100)\n}}\n"));
    assert_eq!(edited.texts.get(FILE).map(String::as_str), Some(after.as_str()));
}

/// The trunk is removed but another wire of the value, in the same frame, goes through the point: the junction is still
/// one, on a part that did not move, and stays where it is. When that wire does not go through it, the point goes.
#[test]
fn a_junction_stays_on_another_wire_of_its_value_that_goes_through_it() {
    const THREE: &str = "use core\n\nfn f(x: f64) -> (y: f64, z: f64, w: f64) {\n    a = core.abs(x)\n    w = core.abs(a)\n    y = core.abs(a)\n    z = core.abs(a)\n}\n";
    let before = format!("{THREE}\nlayout {{\n    wire a -> z via (140, 40) (140, 100)\n}}\n");
    let trunk = drawn("a -> y.x", &[(100, 40), (200, 40)]);
    let branch = || drawn("a -> z.x", &[(100, 40), (140, 40), (140, 100), (200, 120)]);
    // `a -> w` runs along height 40 up to 160: it goes through (140, 40) as well.
    let through = || drawn("a -> w.x", &[(100, 40), (160, 40), (160, 140), (200, 140)]);
    let aside = drawn("a -> w.x", &[(100, 40), (100, 56), (200, 56)]);
    let disconnected = THREE.replace("y = core.abs(a)", "y = core.abs()");
    let judge = Drawn { by_text: vec![("y = core.abs()", vec![branch(), through()]), ("y = core.abs(a)", vec![trunk, branch(), through()])] };
    let edited = run_judged(&judge, &before, disconnect("a -> y.x")).unwrap();
    let kept = text(&format!("{disconnected}\nlayout {{\n    wire a -> z via (140, 40) (140, 100)\n}}\n"));
    assert_eq!(edited.texts.get(FILE).map(String::as_str), Some(kept.as_str()));
    // `a -> w` at height 56 is off the point: the point goes, and the second one stays.
    let trunk = drawn("a -> y.x", &[(100, 40), (200, 40)]);
    let judge = Drawn { by_text: vec![("y = core.abs()", vec![branch(), aside]), ("y = core.abs(a)", vec![trunk, branch(), through()])] };
    let edited = run_judged(&judge, &before, disconnect("a -> y.x")).unwrap();
    let dropped = text(&format!("{disconnected}\nlayout {{\n    wire a -> z via (140, 100)\n}}\n"));
    assert_eq!(edited.texts.get(FILE).map(String::as_str), Some(dropped.as_str()));
}

/// The trunk of a branch is a wire without a junction of its own, when one goes through it: another branch along the
/// same trunk is drawn from its old junction until this pass moves it.
#[test]
fn a_junction_follows_the_trunk_and_not_another_branch() {
    let before = format!("{BRANCHED}\nlayout {{\n    wire a -> y via (180, 40)\n    wire a -> z via (140, 40)\n}}\n");
    // `a -> y` is a branch too, from (180, 40), along the trunk `a -> x` up to there.
    let z = drawn("a -> z.x", &[(100, 40), (140, 40), (140, 120), (200, 120)]);
    let y_before = drawn("a -> y.x", &[(100, 40), (180, 40), (180, 160), (200, 160)]);
    let y_after = drawn("a -> y.x", &[(100, 40), (180, 40), (180, 160), (200, 160)]);
    let trunk_before = drawn("a -> b.x", &[(100, 40), (240, 40)]);
    let trunk_after = drawn("a -> b.x", &[(100, 48), (240, 48)]);
    let judge = Drawn { by_text: vec![("aa = core.abs()", vec![y_after, z.clone(), trunk_after]), ("fn f", vec![y_before, z, trunk_before])] };
    let add = Op::NodeAdd {
        file: FILE.to_owned(),
        call: "core.abs".to_owned(),
        at: None,
        name: Some("aa".to_owned()),
        into: None,
        within: Default::default(),
    };
    let edited = run_judged(&judge, &before, add).unwrap();
    let written = edited.texts.get(FILE).unwrap();
    assert!(written.contains("    wire a -> z via (140, 48)\n"), "{written}");
}

mod block;
mod fields;
mod fill;
mod fragment;
mod frames;
mod imports;
mod members;
mod notches;
mod open;
mod panel;
mod parts;
mod paths;
mod reframe;
mod signature;
mod structures;
mod terminals;
mod whole;
mod wiring;
