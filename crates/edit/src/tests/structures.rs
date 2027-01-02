//! Structures of M1 step 5a (commands.md 6.7 and 9.6, visual notation 2.6). Each expected text is written by hand from
//! commands.md 9.6 and 9.2, spec 6 and 5.2 (the order of lines: by name among those ready, `collect` and `until` last in a
//! loop body), and notation 2.4 (a value bound to an output takes the name of its node when it leaves it).

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

use labcraft_types::{Diagnostic, Limits};

use super::{FILE, Table, delete, refused, text};
use crate::model::Edit;
use crate::scope::{self, Sight};
use crate::{EditError, Edited, Files, Judge, Lookup, Op, Point, StructureKind, TypeKind, ValueType, VariantShape, Within, apply};

/// The judge of the table, with the types of some values by their name.
pub(super) struct Typed(BTreeMap<&'static str, TypeKind>);

impl Judge for Typed {
    fn callable(&self, file: &str, call: &str) -> Lookup {
        Table.callable(file, call)
    }
    fn errors(&self, file: &str, text: &str) -> Vec<Diagnostic> {
        Table.errors(file, text)
    }
    fn value_type(&self, _: &str, _: &str, _: u32, name: &str) -> ValueType {
        let kind = self.0.get(name).cloned().unwrap_or_default();
        let shown = match &kind {
            TypeKind::Other => "f64".to_owned(),
            TypeKind::Error => "error".to_owned(),
            TypeKind::Bool => "bool".to_owned(),
            _ => String::new(),
        };
        ValueType { kind, shown, private: None }
    }
}

/// [`Typed`], for a function drawn with one node, on line 6 at (40, 80), which the drawing names by its line.
struct Drawn(Typed);

impl Judge for Drawn {
    fn callable(&self, file: &str, call: &str) -> Lookup {
        self.0.callable(file, call)
    }
    fn errors(&self, file: &str, text: &str) -> Vec<Diagnostic> {
        self.0.errors(file, text)
    }
    fn value_type(&self, file: &str, text: &str, line: u32, name: &str) -> ValueType {
        self.0.value_type(file, text, line, name)
    }
    fn places(&self, _: &str, _: &str) -> Vec<crate::Place> {
        let at = Point { x: 40, y: 80 };
        vec![crate::Place { line: 6, name: "@6".to_owned(), at, absolute: at }]
    }
}

pub(super) fn typed(pairs: &[(&'static str, TypeKind)]) -> Typed {
    Typed(pairs.iter().cloned().collect())
}

fn run_with(judge: &dyn Judge, before: &str, op: Op) -> Result<Edited, EditError> {
    let before = text(before);
    let mut files = Files::new();
    files.insert(FILE, &before);
    apply(&files, &op, judge, &Limits::default())
}

#[track_caller]
fn gives_with(judge: &dyn Judge, before: &str, op: Op, after: &str) -> Edited {
    let edited = run_with(judge, before, op).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(edited.texts.get(FILE).map(String::as_str), Some(text(after).as_str()));
    edited
}

#[track_caller]
fn refused_with(judge: &dyn Judge, before: &str, op: Op, code: &str, parameter: &str) -> EditError {
    match run_with(judge, before, op) {
        Ok(edited) => panic!("{code} expected, got {edited:?}"),
        Err(error) => {
            assert_eq!((error.code, error.parameter), (code, Some(parameter)), "{error:?}");
            error
        }
    }
}

fn surround(kind: StructureKind, nodes: &[&str]) -> Op {
    Op::StructureSurround {
        file: FILE.to_owned(),
        kind,
        nodes: nodes.iter().map(|node| (*node).to_owned()).collect(),
        selector: None,
        over: None,
        arm: None,
        within: Within::default(),
        at: None,
        size: None,
    }
}

fn with_selector(op: Op, value: &str) -> Op {
    match op {
        Op::StructureSurround { file, kind, nodes, over, arm, within, at, size, .. } => {
            Op::StructureSurround { file, kind, nodes, selector: Some(value.to_owned()), over, arm, within, at, size }
        }
        other => other,
    }
}

fn with_over(op: Op, value: &str) -> Op {
    match op {
        Op::StructureSurround { file, kind, nodes, selector, arm, within, at, size, .. } => {
            Op::StructureSurround { file, kind, nodes, selector, over: Some(value.to_owned()), arm, within, at, size }
        }
        other => other,
    }
}

fn renamed(edited: &Edited) -> Vec<(String, String)> {
    edited.renamed.iter().map(|renamed| (renamed.from.clone(), renamed.to.clone())).collect()
}

/// `b` is read outside, by `y`; `a` comes from outside.
const CHAIN: &str = "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    a = core.add(x, 1)\n    b = core.mul(a, 2)\n    y = core.abs(b)\n}\n";

#[test]
fn a_match_on_a_boolean_has_both_arms_and_its_output_keeps_the_name() {
    let judge = typed(&[("ok", TypeKind::Bool)]);
    let edited = gives_with(
        &judge,
        CHAIN,
        with_selector(surround(StructureKind::Match, &["b"]), "ok"),
        "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    a = core.add(x, 1)\n    b = match ok {\n        true => {\n            b2 = core.mul(a, 2)\n            yield b2\n        }\n        false => yield ?\n    }\n    y = core.abs(b)\n}\n",
    );
    assert_eq!(renamed(&edited), [("b".to_owned(), "b2".to_owned())]);
    assert_eq!(edited.names.get("structure").map(String::as_str), Some("b"));
    assert_eq!(edited.lists.get("outputs"), Some(&vec!["b".to_owned()]));
    // The nodes go into the arm named.
    let mut op = with_selector(surround(StructureKind::Match, &["b"]), "ok");
    if let Op::StructureSurround { arm, .. } = &mut op {
        *arm = Some("false".to_owned());
    }
    gives_with(
        &judge,
        CHAIN,
        op,
        "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    a = core.add(x, 1)\n    b = match ok {\n        true => yield ?\n        false => {\n            b2 = core.mul(a, 2)\n            yield b2\n        }\n    }\n    y = core.abs(b)\n}\n",
    );
}

#[test]
fn a_match_on_an_enumeration_has_an_arm_per_variant_and_names_what_they_hold() {
    let state = TypeKind::Enum {
        library: None,
        variants: vec![
            VariantShape { path: "Reading.Value".to_owned(), values: vec!["value".to_owned()] },
            VariantShape { path: "Reading.Missing".to_owned(), values: Vec::new() },
        ],
    };
    let judge = typed(&[("r", state)]);
    let before = "use core\n\nfn f(x: f64, r: Reading) -> () {\n    #beep: sound.beep()\n}\n";
    gives_with(
        &judge,
        before,
        with_selector(surround(StructureKind::Match, &["#beep"]), "r"),
        "use core\n\nfn f(x: f64, r: Reading) -> () {\n    #match_node: _ = match r {\n        Reading.Value(value) => {\n            #beep: sound.beep()\n        }\n        Reading.Missing => {\n        }\n    }\n}\n",
    );
}

#[test]
fn a_match_on_an_enumeration_of_a_library_renames_a_value_named_after_it() {
    // #317: the arms name the variants by their library, so the command adds `use visa`; the value `visa` takes a
    // suffix (N-14). The line of the `match`, named by its label, comes before `visa2` (spec 5.2, by name).
    let state = TypeKind::Enum {
        library: Some("visa".to_owned()),
        variants: vec![
            VariantShape { path: "visa.State.Open".to_owned(), values: Vec::new() },
            VariantShape { path: "visa.State.Closed".to_owned(), values: Vec::new() },
        ],
    };
    let judge = typed(&[("r", state)]);
    let before = "use core\n\nfn f(x: f64, r: visa.State) -> () {\n    visa = core.abs(x)\n    #beep: sound.beep()\n}\n";
    let edited = gives_with(
        &judge,
        before,
        with_selector(surround(StructureKind::Match, &["#beep"]), "r"),
        "use core\nuse visa\n\nfn f(x: f64, r: visa.State) -> () {\n    #match_node: _ = match r {\n        visa.State.Open => {\n            #beep: sound.beep()\n        }\n        visa.State.Closed => {\n        }\n    }\n    visa2 = core.abs(x)\n}\n",
    );
    assert_eq!(renamed(&edited), [("visa".to_owned(), "visa2".to_owned())]);
}

/// The last arm of a new `handle` binds its error to `other` (commands.md 9.6, #828), numbered when a value of the function
/// has that name (N-14): here the parameter `other`, so `other2`.
#[test]
fn the_last_arm_of_a_handle_binds_its_error_to_other() {
    let judge = typed(&[("other", TypeKind::Error)]);
    gives_with(
        &judge,
        "fn f(other: error) -> () {\n}\n",
        with_selector(surround(StructureKind::Handle, &[]), "other"),
        "fn f(other: error) -> () {\n    #handle_node: _ = handle other {\n        ok => {\n        }\n        _(other2) => {\n        }\n    }\n}\n",
    );
}

#[test]
fn a_selector_of_another_type_is_refused() {
    let judge = typed(&[("x", TypeKind::Other)]);
    let error = refused_with(&judge, CHAIN, with_selector(surround(StructureKind::Match, &["b"]), "x"), "wire.type_mismatch", "selector");
    assert!(error.message.contains("f64"), "{}", error.message);
    refused_with(&judge, CHAIN, with_selector(surround(StructureKind::Handle, &["b"]), "x"), "wire.type_mismatch", "selector");
    // What a kind needs, and what it does not take.
    refused_with(&judge, CHAIN, surround(StructureKind::Match, &["b"]), "params.invalid", "selector");
    refused_with(&judge, CHAIN, surround(StructureKind::For, &["b"]), "params.invalid", "over");
    refused_with(&judge, CHAIN, with_selector(surround(StructureKind::Loop, &["b"]), "ok"), "params.invalid", "selector");
    // A selector made by the nodes surrounded: the structure would read its own output.
    refused_with(&typed(&[]), CHAIN, with_selector(surround(StructureKind::Match, &["a", "b"]), "a"), "wire.cycle", "selector");
}

#[test]
fn the_nodes_of_one_frame_are_surrounded() {
    let before = "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    m = match ok {\n        true => {\n            d = core.add(x, 1)\n            yield d\n        }\n        false => yield x\n    }\n    y = core.abs(m)\n}\n";
    refused_with(&typed(&[]), before, surround(StructureKind::Loop, &["d", "y"]), "params.invalid", "nodes");
    // Inside an arm, the structure goes in that arm.
    gives_with(
        &typed(&[]),
        before,
        surround(StructureKind::Loop, &["d"]),
        "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    m = match ok {\n        true => {\n            d = loop {\n                d2 = core.add(x, 1)\n                collect d2\n                until ?\n            }\n            yield d\n        }\n        false => yield x\n    }\n    y = core.abs(m)\n}\n",
    );
}

#[test]
fn a_value_bound_to_an_output_takes_the_name_of_its_node_inside() {
    // In a loop, the value read outside becomes a `collect`: an array, which the output does not take (`LC3001`).
    let edited = gives_with(
        &typed(&[]),
        CHAIN,
        surround(StructureKind::Loop, &["y"]),
        "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    a = core.add(x, 1)\n    b = core.mul(a, 2)\n    y = loop {\n        abs = core.abs(b)\n        collect abs\n        until ?\n    }\n}\n",
    );
    assert_eq!(renamed(&edited), [("y".to_owned(), "abs".to_owned())]);
}

/// One error enters `#close`, one leaves it.
const CLOSING: &str =
    "use visa\n\nfn f(r: string, ok: bool) -> (err: error) {\n    s, e1 = visa.open(r)\n    #close: e2 = visa.close(s, err: e1)\n    err = e2\n}\n";

fn errors() -> Typed {
    typed(&[("e1", TypeKind::Error), ("e2", TypeKind::Error), ("ok", TypeKind::Bool)])
}

#[test]
fn the_error_chain_goes_through_the_other_arms_and_through_a_carry() {
    gives_with(
        &errors(),
        CLOSING,
        with_selector(surround(StructureKind::Match, &["#close"]), "ok"),
        "use visa\n\nfn f(r: string, ok: bool) -> (err: error) {\n    s, e1 = visa.open(r)\n    e2 = match ok {\n        true => {\n            #close: e2_2 = visa.close(s, err: e1)\n            yield e2_2\n        }\n        false => yield e1\n    }\n    err = e2\n}\n",
    );
    // In a loop, a carry `err`, numbered since the output has the name: the node reads the carry, its `next` is the
    // error that leaves.
    gives_with(
        &errors(),
        CLOSING,
        surround(StructureKind::Loop, &["#close"]),
        "use visa\n\nfn f(r: string, ok: bool) -> (err: error) {\n    s, e1 = visa.open(r)\n    e2 = loop carry err2 = e1 {\n        #close: e2_2 = visa.close(s, err: err2)\n        next err2 = e2_2\n        until ?\n    }\n    err = e2\n}\n",
    );
}

/// Spec R-2: a name that is an input and an output designates the input where it is read. Surrounded, the line that gives the output takes
/// a name of its own inside (commands.md 9.6, N-14), and what reads the input reads it still: the line itself (`err: err`), another
/// node surrounded (`v` in `w`), whatever the order of the lines, an `after:`, the source of an arm, and a structure among the nodes.
#[test]
fn a_node_surrounded_reads_the_input_that_has_the_name_of_its_output() {
    let same = "use core\n\nfn f(v: f64, x: f64) -> (v: f64, w: f64) {\n    v, w = match ? {\n        _ => {\n            abs = core.abs(x)\n            sum = core.add(v, 1)\n            yield (abs, sum)\n        }\n    }\n}\n";
    for (before, nodes, after) in [
        (
            "use visa\n\nfn f(r: string, err: error) -> (err: error) {\n    _, err = visa.open(r, err: err)\n}\n",
            &["err"][..],
            "use visa\n\nfn f(r: string, err: error) -> (err: error) {\n    err = match ? {\n        _ => {\n            _, err2 = visa.open(r, err: err)\n            yield err2\n        }\n    }\n}\n",
        ),
        ("use core\n\nfn f(v: f64, x: f64) -> (v: f64, w: f64) {\n    v = core.abs(x)\n    w = core.add(v, 1)\n}\n", &["v", "w"], same),
        ("use core\n\nfn f(v: f64, x: f64) -> (v: f64, w: f64) {\n    w = core.add(v, 1)\n    v = core.abs(x)\n}\n", &["v", "w"], same),
        (
            "use core\n\nfn f(v: f64, x: f64) -> (v: f64, w: f64) {\n    v = core.abs(x)\n    w = core.add(x, 1, after: v)\n}\n",
            &["v", "w"],
            "use core\n\nfn f(v: f64, x: f64) -> (v: f64, w: f64) {\n    v, w = match ? {\n        _ => {\n            abs = core.abs(x)\n            sum = core.add(x, 1, after: v)\n            yield (abs, sum)\n        }\n    }\n}\n",
        ),
        (
            "use notifier\n\nfn f(quit: notifier<bool>) -> (quit: notifier<bool>, y: bool) {\n    quit = notifier.new(initial: false)\n    y = events {\n        quit(q) => yield q\n    }\n}\n",
            &["quit", "y"],
            "use notifier\n\nfn f(quit: notifier<bool>) -> (quit: notifier<bool>, y: bool) {\n    quit, y = match ? {\n        _ => {\n            value = notifier.new(initial: false)\n            value2 = events {\n                quit(q) => yield q\n            }\n            yield (value, value2)\n        }\n    }\n}\n",
        ),
        (
            "use core\n\nfn f(v: f64, x: f64, ok: bool) -> (v: f64, w: f64) {\n    v = core.abs(x)\n    w = match ok {\n        true => {\n            a = core.add(v, 1)\n            yield a\n        }\n        false => yield v\n    }\n}\n",
            &["v", "w"],
            "use core\n\nfn f(v: f64, x: f64, ok: bool) -> (v: f64, w: f64) {\n    v, w = match ? {\n        _ => {\n            abs = core.abs(x)\n            value = match ok {\n                true => {\n                    a = core.add(v, 1)\n                    yield a\n                }\n                false => yield v\n            }\n            yield (abs, value)\n        }\n    }\n}\n",
        ),
    ] {
        gives_with(&typed(&[]), before, with_selector(surround(StructureKind::Match, nodes), "?"), after);
    }
}

/// A `for` over a hole and a `loop` around `nodes`, each with its head, which holds `carry` unless that is empty, and its `until`.
fn loops(nodes: &[&str], carry: &str) -> [(Op, String, &'static str); 2] {
    let comma = if carry.is_empty() { "" } else { ", " };
    [
        (with_over(surround(StructureKind::For, nodes), "?"), format!("for item in ?{comma}{carry}"), ""),
        (surround(StructureKind::Loop, nodes), format!("loop {carry}").trim_end().to_owned(), "        until ?\n"),
    ]
}

/// Spec R-2 and commands.md 9.6: in a `for` or a `loop` around the line that gives the output `v`, the node beside that line reads the input
/// `v` still, and the new structure alone reads the name given inside, by its `collect` or its `next`. The input `err` is the error that
/// enters, so the node that reads `err` reads the carry.
#[test]
fn a_node_surrounded_by_a_loop_reads_the_input_or_the_carry_not_its_output() {
    let same = |lines: &str| format!("use core\n\nfn f(v: f64, x: f64) -> (v: f64, w: f64) {{\n{lines}}}\n");
    for (op, head, until) in loops(&["v", "w"], "") {
        gives_with(
            &typed(&[]),
            &same("    v = core.abs(x)\n    w = core.add(v, 1)\n"),
            op,
            &same(&format!(
                "    v, w = {head} {{\n        abs = core.abs(x)\n        sum = core.add(v, 1)\n        collect abs\n        collect sum\n{until}    }}\n"
            )),
        );
    }
    let open = |lines: &str| format!("use visa\n\nfn f(r: string, err: error) -> (err: error) {{\n{lines}}}\n");
    for (op, head, until) in loops(&["err"], "carry err3 = err") {
        gives_with(
            &typed(&[("err", TypeKind::Error)]),
            &open("    _, err = visa.open(r, err: err)\n"),
            op,
            &open(&format!("    err = {head} {{\n        _, err2 = visa.open(r, err: err3)\n        next err3 = err2\n{until}    }}\n")),
        );
    }
}

/// Spec R-3: in an arm, the line `v` hides the input `v`, so the node beside it reads that line, and follows its name inside.
#[test]
fn a_node_surrounded_in_an_arm_reads_the_line_that_hides_an_input() {
    let program = |lines: &str| {
        format!(
            "use core\n\nfn f(v: f64, x: f64, ok: bool) -> (y: f64) {{\n    y = match ok {{\n        true => {{\n{lines}            z = core.add(v, w)\n            yield z\n        }}\n        false => yield v\n    }}\n}}\n"
        )
    };
    gives_with(
        &typed(&[]),
        &program("            v = core.abs(x)\n            w = core.add(v, 1)\n"),
        with_selector(surround(StructureKind::Match, &["v", "w"]), "?"),
        &program(
            "            v, w = match ? {\n                _ => {\n                    v2 = core.abs(x)\n                    w2 = core.add(v2, 1)\n                    yield (v2, w2)\n                }\n            }\n",
        ),
    );
}

/// Commands.md 9.6, "The error chain": the nodes that read the error that enters read the carry. The `e1` that an arm, a pattern, a carry or
/// an `in` clause binds is another value, which hides that error (R-3): the nodes that read this `e1` do not read the carry. A clause reads outside its body.
#[test]
fn a_value_that_hides_the_error_that_enters_a_loop_is_not_the_carry() {
    let judge = typed(&["e1", "e2", "e3"].map(|name| (name, TypeKind::Error)));
    let program = |lines: &str| {
        format!("use visa\n\nfn f(r: string, es: [error], ok: bool) -> (err: error) {{\n    s, e1 = visa.open(r)\n{lines}    err = e2\n}}\n")
    };
    for node in [
        "e2 = match ok {\n    true => {\n        t, e1 = visa.open(r)\n        e3 = visa.close(t, err: e1)\n        yield e3\n    }\n    false => yield ENTERS\n}\n",
        "e2 = handle ENTERS {\n    ok => yield none\n    _(e1) => {\n        e3 = visa.close(s, err: e1)\n        yield e3\n    }\n}\n",
        "e2 = loop carry e1 = ENTERS {\n    e3 = visa.close(s, err: e1)\n    next e1 = e3\n    until true\n}\n",
        "e2 = for e1 in es, carry e = ENTERS {\n    e3 = g(e1, e)\n    next e = e3\n}\n",
    ] {
        let indented = |by: &str| node.lines().map(|line| format!("{by}{line}\n")).collect::<String>();
        let before = program(&indented("    ").replace("ENTERS", "e1"));
        let inside = indented("        ").replacen("e2 =", "e2_2 =", 1).replace("ENTERS", "err2");
        for (op, head, until) in loops(&["e2"], "carry err2 = e1") {
            gives_with(&judge, &before, op, &program(&format!("    e2 = {head} {{\n{inside}        next err2 = e2_2\n{until}    }}\n")));
        }
    }
}

/// Commands.md 9.6, "The error chain": no error enters when the nodes read only an `e1` of their own, which hides the one outside (R-3). A
/// loop then gives a `collect`, and the other arm of a `match` a hole. The line of `e2` waits for no line, so it comes before that of `s`, by
/// name (spec 5.2).
#[test]
fn an_error_that_a_value_inside_hides_does_not_enter() {
    let kinds = ["e1", "e2", "e3"].map(|name| (name, TypeKind::Error));
    let program =
        |lines: &str| format!("use visa\n\nfn f(r: string, ok: bool) -> (err: error) {{\n{lines}    s, e1 = visa.open(r)\n    err = e2\n}}\n");
    let node = |by: &str, name: &str| {
        format!(
            "{by}{name} = match ok {{\n{by}    true => {{\n{by}        t, e1 = visa.open(r)\n{by}        e3 = visa.close(t, err: e1)\n{by}        yield e3\n{by}    }}\n{by}    false => yield none\n{by}}}\n"
        )
    };
    let before = program(&node("    ", "e2"));
    for (op, head, until) in loops(&["e2"], "") {
        let inside = node("        ", "e2_2");
        gives_with(&typed(&kinds), &before, op, &program(&format!("    e2 = {head} {{\n{inside}        collect e2_2\n{until}    }}\n")));
    }
    let inside = node("            ", "e2_2");
    gives_with(
        &typed(&[&kinds[..], &[("ok", TypeKind::Bool)]].concat()),
        &before,
        with_selector(surround(StructureKind::Match, &["e2"]), "ok"),
        &program(&format!(
            "    e2 = match ok {{\n        true => {{\n{inside}            yield e2_2\n        }}\n        false => yield ?\n    }}\n"
        )),
    );
}

/// The loop `head`, which waits in an `events` on `source`, in the value `stop`, after the lines `first` and before the lines `last`.
fn waiting_on(source: &str, head: &str, stop: &str, first: &str, last: &str) -> String {
    format!(
        "    {head} {{\n{first}        {stop} = events {{\n            {source}(q) => yield q\n            timeout 1 s => yield false\n        }}\n{last}        until {stop}\n    }}\n"
    )
}

/// Commands.md 9.6 and spec 6.5: an arm of an `events` outside reads the notifier that it names as its source, so the notifier becomes an
/// output, whose name the arm keeps, whether an operand reads it too or not: from the arm of a `match`, or as a `collect` of a loop. Its
/// route in the loop outside goes, as that of any value of the nodes.
#[test]
fn a_notifier_that_an_events_outside_waits_on_becomes_an_output() {
    let made = "quit = notifier.new(initial: false)\n";
    let waits = waiting_on("quit", "_ = loop", "stop", "", "");
    let around_match =
        "    quit = match ? {\n        _ => {\n            quit2 = notifier.new(initial: false)\n            yield quit2\n        }\n    }\n";
    let program = |lines: &str, end: &str| format!("use notifier\n\nfn f() -> () {{\n{lines}}}\n{end}");
    for (rest, entries, entries_after) in [
        (waits.clone(), "", ""),
        (format!("{waits}    e = notifier.send(quit, true)\n"), "", ""),
        (
            waits.clone(),
            "\nlayout {\n    node quit at (40, 80)\n    wire quit -> stop.quit via (24, 40)\n}\n",
            "\nlayout {\n    node quit at (40, 80)\n    node quit2 at (0, 0)\n}\n",
        ),
    ] {
        gives_with(
            &typed(&[]),
            &program(&format!("    {made}{rest}"), entries),
            with_selector(surround(StructureKind::Match, &["quit"]), "?"),
            &program(&format!("{around_match}{rest}"), entries_after),
        );
    }
    for (op, head, until) in loops(&["quit"], "") {
        let collected = format!("    quit = {head} {{\n        quit2 = notifier.new(initial: false)\n        collect quit2\n{until}    }}\n");
        gives_with(&typed(&[]), &program(&format!("    {made}{waits}"), ""), op, &program(&format!("{collected}{waits}"), ""));
    }
}

/// Commands.md 9.6 and spec 6.5: an `events` surrounded with the notifier that it waits on names that notifier by the name inside, and so does
/// the route `quit -> halt.quit` into that `events` (spec 11). The route into the `events` outside goes.
#[test]
fn an_events_surrounded_with_its_notifier_follows_the_name_inside() {
    let program = |lines: &str, entry: &str| {
        let outside = waiting_on("quit", "#b: _ = loop", "stop", "", "");
        format!("use notifier\n\nfn f() -> () {{\n{lines}{outside}}}\n\nlayout {{\n{entry}}}\n")
    };
    let beside = waiting_on("quit", "#a: _ = loop", "halt", "", "");
    let beside_after: String = waiting_on("quit2", "#a: _ = loop", "halt", "", "").lines().map(|line| format!("        {line}\n")).collect();
    gives_with(
        &typed(&[]),
        &program(
            &format!("    quit = notifier.new(initial: false)\n{beside}"),
            "    wire quit -> halt.quit via (24, 40)\n    wire quit -> stop.quit via (24, 40)\n",
        ),
        with_selector(surround(StructureKind::Match, &["quit", "#a"]), "?"),
        &program(
            &format!(
                "    quit = match ? {{\n        _ => {{\n            quit2 = notifier.new(initial: false)\n{beside_after}            yield quit2\n        }}\n    }}\n"
            ),
            "    wire quit2 -> halt.quit2 via (24, 40)\n",
        ),
    );
}

/// Spec R-23 and R-3: the source of an arm outside is an element of the panel, or an element parameter, even if a value has its name, or a
/// value of its loop, bound by a line or by a carry, that hides the value of the nodes. None of these arms reads the `quit` of the nodes.
#[test]
fn a_source_outside_that_is_no_value_of_the_nodes_gives_no_output() {
    let waits = waiting_on("quit", "#wait: _ = loop", "stop", "", "");
    let line = waiting_on("quit", "#wait: _ = loop", "stop", "        quit = notifier.new(initial: true)\n", "");
    let carry = waiting_on("quit", "#wait: _ = loop carry quit = other", "stop", "", "        next quit = quit\n");
    for (inputs, outside, panel) in [
        ("", &waits, "\npanel {\n    control quit: button\n}\n"),
        ("quit: element bool", &waits, ""),
        ("", &line, ""),
        ("other: notifier<bool>", &carry, ""),
    ] {
        let program = |lines: &str| format!("use notifier\n\nfn f({inputs}) -> () {{\n{lines}{outside}}}\n{panel}");
        gives_with(
            &typed(&[]),
            &program("    #q: quit = notifier.new(initial: false)\n"),
            with_selector(surround(StructureKind::Match, &["#q"]), "?"),
            &program("    #match_node: _ = match ? {\n        _ => {\n            #q: quit = notifier.new(initial: false)\n        }\n    }\n"),
        );
    }
}

/// What each node of a structure surrounded reads is found through one table of the values (R-3), for the carry of the error that enters.
/// This test guards against a timeout: an arm holds 20,000 nodes that read the error, and a walk of that arm for each read makes the command
/// quadratic. It asserts no bound on the cost.
#[test]
fn a_loop_around_an_arm_of_many_nodes_that_read_the_error_is_linear() {
    let arm = |by: &str, error: &str| -> String {
        let lines: String = (0..20_000).map(|at| format!("{by}        a{at:06} = visa.close(s, err: {error})\n")).collect();
        format!("match ok {{\n{by}    true => {{\n{lines}{by}        yield a000000\n{by}    }}\n{by}    false => yield {error}\n{by}}}\n")
    };
    let program = |line: &str| format!("use visa\n\nfn f(s: visa.Session, ok: bool, err: error) -> (err: error) {{\n    err = {line}}}\n");
    let before = program(&arm("    ", "err"));
    let edited = run_with(&typed(&[("err", TypeKind::Error)]), &before, surround(StructureKind::Loop, &["err"]));
    let edited = edited.unwrap_or_else(|error| panic!("{error:?}"));
    let value = arm("        ", "err2");
    let after = text(&program(&format!("loop carry err2 = err {{\n        value = {value}        next err2 = value\n        until ?\n    }}\n")));
    assert!(edited.texts.get(FILE) == Some(&after), "a node does not read the carry, or another line changed");
}

/// What each node outside the structure reads is found through one table of the values (R-3), to tell which values become outputs. This test
/// guards against a timeout: a loop outside holds 20,000 nodes that read a `quit` of that loop, after 20,000 other lines, and a walk of that
/// loop for each read makes the command quadratic. It asserts no bound on the cost.
#[test]
fn a_structure_beside_many_nodes_that_read_a_value_of_the_same_name_is_linear() {
    let many = 20_000;
    let others: String = (0..many).map(|at| format!("        a{at:06} = core.abs(x)\n")).collect();
    let readers: String = (0..many).map(|at| format!("        s{at:06} = notifier.send(quit, true)\n")).collect();
    let program = |lines: &str| {
        text(&format!(
            "use core\nuse notifier\n\nfn f(x: f64) -> () {{\n{lines}    #wait: _ = loop {{\n{others}        quit = notifier.new(initial: true)\n{readers}        until true\n    }}\n}}\n"
        ))
    };
    let before = program("    #q: quit = notifier.new(initial: false)\n");
    let mut files = Files::new();
    files.insert(FILE, &before);
    let op = with_selector(surround(StructureKind::Match, &["#q"]), "?");
    let edited = apply(&files, &op, &typed(&[]), &Limits::default()).unwrap_or_else(|error| panic!("{error:?}"));
    let after = program("    #match_node: _ = match ? {\n        _ => {\n            #q: quit = notifier.new(initial: false)\n        }\n    }\n");
    assert!(edited.texts.get(FILE) == Some(&after), "the `quit` of the loop made an output, or another line changed");
}

/// [`Typed`], which knows no type of a value that a line makes while the line is 0: the check gives lines only to a file
/// whose lines are in canonical order (`Edit::lines` is empty otherwise).
struct Unlined(Typed);

impl Judge for Unlined {
    fn callable(&self, file: &str, call: &str) -> Lookup {
        self.0.callable(file, call)
    }
    fn errors(&self, file: &str, text: &str) -> Vec<Diagnostic> {
        self.0.errors(file, text)
    }
    fn value_type(&self, file: &str, text: &str, line: u32, name: &str) -> ValueType {
        if line == 0 && name == "done" { ValueType::default() } else { self.0.value_type(file, text, line, name) }
    }
}

/// The error chain of a `for` is a carry whatever the order of the lines of its body (commands.md 9.6, spec 5.2): a file
/// not in canonical order gives the same text as its canonical form.
#[test]
fn a_for_takes_the_error_chain_whatever_the_order_of_the_lines() {
    let judge = Unlined(typed(&[("e", TypeKind::Error), ("done", TypeKind::Error)]));
    let before =
        "use visa\n\nfn f(r: string, errs: [f64], e: error) -> (y: f64, done: error) {\n    y = 1.0\n    s, done = visa.open(r, err: e)\n}\n";
    let canonical = Edit::read(FILE, &text(before), &Limits::default()).and_then(|edit| edit.render()).unwrap_or_else(|error| panic!("{error:?}"));
    let canonical = canonical.trim_start_matches("labcraft 1\n\n");
    let op = || with_over(surround(StructureKind::For, &["s"]), "errs");
    let unordered = run_with(&judge, before, op()).unwrap_or_else(|error| panic!("{error:?}"));
    let ordered = run_with(&judge, canonical, op()).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(unordered.texts.get(FILE), ordered.texts.get(FILE));
    assert!(ordered.texts.get(FILE).is_some_and(|text| text.contains("carry")), "{:?}", ordered.texts.get(FILE));
}

/// Spec R-2: a name that is an input and an output designates the input where the head of a new structure reads it: the selector of a `match`
/// or a `handle`, what a `for` goes over, the duration of a `timeout` and the source of an arm. So the structure does not read the line that
/// gives the output, whether that line goes into the structure or, as in the second program, reads what the structure gives.
#[test]
fn a_structure_looks_at_the_input_that_has_the_name_of_an_output() {
    let judge = typed(&[("ok", TypeKind::Bool), ("vs", TypeKind::Array), ("err", TypeKind::Error)]);
    let ok = |lines: &str| format!("use core\n\nfn f(ok: bool, x: f64) -> (ok: bool, y: f64) {{\n{lines}}}\n");
    let vs = |lines: &str| format!("use array\n\nfn f(vs: [f64], x: f64) -> (vs: [f64]) {{\n{lines}}}\n");
    let n = |lines: &str| format!("use core\n\nfn f(n: i32) -> (n: i32) {{\n{lines}}}\n");
    let quit = |lines: &str| format!("use notifier\n\nfn f(quit: notifier<bool>) -> (quit: notifier<bool>) {{\n{lines}}}\n");
    let d = |lines: &str| format!("use core\n\nfn f(d: duration) -> (d: duration) {{\n{lines}}}\n");
    let err = |lines: &str| format!("use visa\n\nfn f(r: string, err: error) -> (err: error) {{\n{lines}}}\n");
    let mut wrong = Vec::new();
    for (before, op, after) in [
        (
            ok("    ok = core.lt(x, 1)\n    y = core.abs(x)\n"),
            with_selector(surround(StructureKind::Match, &["ok"]), "ok"),
            ok(
                "    ok = match ok {\n        true => {\n            lt = core.lt(x, 1)\n            yield lt\n        }\n        false => yield ?\n    }\n    y = core.abs(x)\n",
            ),
        ),
        (
            ok("    y = core.abs(x)\n    ok = core.lt(y, 1)\n"),
            with_selector(surround(StructureKind::Match, &["y"]), "ok"),
            ok(
                "    y = match ok {\n        true => {\n            abs = core.abs(x)\n            yield abs\n        }\n        false => yield ?\n    }\n    ok = core.lt(y, 1)\n",
            ),
        ),
        (
            vs("    vs, _ = array.repeat(x, 3)\n"),
            with_over(surround(StructureKind::For, &["vs"]), "vs"),
            vs("    vs = for v in vs {\n        array2, _ = array.repeat(x, 3)\n        collect array2\n    }\n"),
        ),
        (
            n("    n = core.quotient(n, 2)\n"),
            with_over(surround(StructureKind::For, &["n"]), "0..n"),
            n("    n = for i in 0..n {\n        quotient = core.quotient(n, 2)\n        collect quotient\n    }\n"),
        ),
        (
            quit("    quit = notifier.new(initial: false)\n"),
            with_arm(surround(StructureKind::Events, &["quit"]), "quit(q)"),
            quit(
                "    quit = events {\n        quit(q) => {\n            value = notifier.new(initial: false)\n            yield value\n        }\n    }\n",
            ),
        ),
        (
            d("    d = core.add(d, 1 s)\n"),
            with_arm(surround(StructureKind::Events, &["d"]), "timeout d"),
            d("    d = events {\n        timeout d => {\n            sum = core.add(d, 1 s)\n            yield sum\n        }\n    }\n"),
        ),
        (
            err("    _, err = visa.open(r, err: err)\n"),
            with_selector(surround(StructureKind::Handle, &["err"]), "err"),
            err(
                "    err = handle err {\n        ok => {\n            _, err2 = visa.open(r, err: err)\n            yield err2\n        }\n        _(other) => yield err\n    }\n",
            ),
        ),
    ] {
        match run_with(&judge, &before, op) {
            Ok(edited) if edited.texts.get(FILE) == Some(&text(&after)) => {}
            other => wrong.push(format!("{before}{other:?}")),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Spec 5.2: a selector that the nodes make, or that reads what they make, is a cycle. So is the selector `ok` in an arm, where the line `ok`
/// hides the input (R-3) and gives no output. `ok.result` names what the node `ok` gives, not the input (commands.md 9.2), and so do the
/// `node.output` of a `for` and of the source of an arm.
#[test]
fn a_structure_that_reads_what_its_nodes_make_is_a_cycle_beside_an_input_of_the_name() {
    let judge = typed(&[("ok", TypeKind::Bool)]);
    let in_an_arm = "use core\n\nfn f(ok: bool, x: f64) -> (ok: bool, y: f64) {\n    y = match ok {\n        true => {\n            a = core.abs(x)\n            ok = core.lt(a, 1)\n            b = match ok {\n                true => yield a\n                false => yield x\n            }\n            yield b\n        }\n        false => yield x\n    }\n    ok = core.lt(y, 1)\n}\n";
    let own = "use core\n\nfn f(ok: bool, x: f64) -> (ok: bool, y: f64) {\n    ok = core.lt(x, 1)\n    y = core.abs(x)\n}\n";
    // The `ok` of the arm by its line, 9: `labcraft 1`, a blank line, `use core`, a blank line, `fn f`, `y`, `true`, `a`, then it.
    for (before, node, selector) in [(CHAIN, "a", "b"), (in_an_arm, "@9", "ok"), (in_an_arm, "a", "ok"), (own, "ok", "ok.result")] {
        refused_with(&judge, before, with_selector(surround(StructureKind::Match, &[node]), selector), "wire.cycle", "selector");
    }
    let array = "use array\n\nfn f(vs: [f64], x: f64) -> (vs: [f64]) {\n    vs, _ = array.repeat(x, 3)\n}\n";
    refused_with(&judge, array, with_over(surround(StructureKind::For, &["vs"]), "vs.array"), "wire.cycle", "over");
    // No notifier, since the judge of these tests does not know the outputs of `notifier.new`: the cycle is judged by the names alone.
    let queue = "use queue\n\nfn f(q: queue<f64>) -> (q: queue<f64>) {\n    q, _ = queue.new(3)\n}\n";
    refused_with(&judge, queue, with_arm(surround(StructureKind::Events, &["q"]), "q.queue(x)"), "wire.cycle", "arm");
}

/// A judge of a library that has a type `abs`, which counts how many times it is asked for the types.
struct Counted(Cell<usize>);

impl Judge for Counted {
    fn callable(&self, file: &str, call: &str) -> Lookup {
        Table.callable(file, call)
    }
    fn errors(&self, file: &str, text: &str) -> Vec<Diagnostic> {
        Table.errors(file, text)
    }
    fn refused_types(&self, _: &str) -> BTreeSet<String> {
        self.0.set(self.0.get() + 1);
        BTreeSet::from(["abs".to_owned()])
    }
}

/// A command that gives several names (`abs2`, since `abs` is a type, and `product`: N-14) asks for the types of the library once,
/// which can hold very many.
#[test]
fn the_types_of_the_library_are_asked_once_for_all_the_names_of_a_command() {
    let judge = Counted(Cell::new(0));
    let before = "use core\n\nfn f(x: f64) -> (y: f64, z: f64) {\n    y = core.abs(x)\n    z = core.mul(x, x)\n}\n";
    let edited = run_with(&judge, before, surround(StructureKind::Loop, &["y", "z"])).unwrap_or_else(|error| panic!("{error:?}"));
    let after = edited.texts.get(FILE).map(String::as_str).unwrap_or_default();
    assert!(after.contains("abs2 = core.abs(x)\n") && after.contains("product = core.mul(x, x)\n"), "{after}");
    assert_eq!(judge.0.get(), 1);
}

#[test]
fn an_empty_structure_goes_where_it_is_asked_and_gives_nothing() {
    let before = "fn f(items: [f64], ok: bool) -> () {\n}\n";
    let mut op = with_over(surround(StructureKind::For, &[]), "items");
    if let Op::StructureSurround { at, .. } = &mut op {
        *at = Some(Point { x: 40, y: 80 });
    }
    let edited = gives_with(
        &typed(&[]),
        before,
        op,
        "fn f(items: [f64], ok: bool) -> () {\n    #for_node: _ = for item in items {}\n}\n\nlayout {\n    node #for_node at (40, 80)\n}\n",
    );
    assert_eq!(edited.names.get("structure").map(String::as_str), Some("#for_node"));
    // A range gives `i`; a value whose name does not end in `s` gives `item`.
    gives_with(
        &typed(&[]),
        before,
        with_over(surround(StructureKind::For, &[]), "0..10"),
        "fn f(items: [f64], ok: bool) -> () {\n    #for_node: _ = for i in 0..10 {}\n}\n",
    );
    // Based integers are bounds too, as written (spec 3.4, #228); `0x_1` is none (14.1), and names no value.
    refused_with(&typed(&[]), before, with_over(surround(StructureKind::For, &[]), "0x_1..10"), "params.invalid", "over");
    gives_with(
        &typed(&[]),
        before,
        with_over(surround(StructureKind::For, &[]), "0x10..-0b1"),
        "fn f(items: [f64], ok: bool) -> () {\n    #for_node: _ = for i in 0x10..-0b1 {}\n}\n",
    );
    gives_with(
        &typed(&[("ok", TypeKind::Bool)]),
        before,
        with_selector(surround(StructureKind::Match, &[]), "ok"),
        "fn f(items: [f64], ok: bool) -> () {\n    #match_node: _ = match ok {\n        true => {\n        }\n        false => {\n        }\n    }\n}\n",
    );
    gives_with(
        &typed(&[]),
        before,
        surround(StructureKind::Loop, &[]),
        "fn f(items: [f64], ok: bool) -> () {\n    #loop_node: _ = loop {\n        until ?\n    }\n}\n",
    );
    // In an arm of another structure, by `inside` and `inside_arm`.
    let nested =
        "fn f(items: [f64], ok: bool) -> () {\n    #m: _ = match ok {\n        true => {\n        }\n        false => {\n        }\n    }\n}\n";
    let mut op = surround(StructureKind::Loop, &[]);
    if let Op::StructureSurround { within, .. } = &mut op {
        *within = Within { inside: Some("#m".to_owned()), arm: Some("false".to_owned()) };
    }
    gives_with(
        &typed(&[]),
        nested,
        op,
        "fn f(items: [f64], ok: bool) -> () {\n    #m: _ = match ok {\n        true => {\n        }\n        false => {\n            #loop_node: _ = loop {\n                until ?\n            }\n        }\n    }\n}\n",
    );
    // With nodes, the frame is theirs.
    let mut op = surround(StructureKind::Loop, &["b"]);
    if let Op::StructureSurround { within, .. } = &mut op {
        *within = Within { inside: Some("b".to_owned()), arm: None };
    }
    refused_with(&typed(&[]), CHAIN, op, "params.invalid", "inside");
}

/// `op` with a corner and a size (9.11).
fn placed(op: Op, corner: Option<(i64, i64)>, area: Option<(i64, i64)>) -> Op {
    let point = |pair: Option<(i64, i64)>| pair.map(|(x, y)| Point { x, y });
    match op {
        Op::StructureSurround { file, kind, nodes, selector, over, arm, within, .. } => {
            Op::StructureSurround { file, kind, nodes, selector, over, arm, within, at: point(corner), size: point(area) }
        }
        other => other,
    }
}

#[test]
fn a_structure_starts_from_a_hole() {
    // A `match` on a hole has the arm `_` alone, which takes the nodes; nothing reads its type.
    gives_with(
        &typed(&[]),
        CHAIN,
        with_selector(surround(StructureKind::Match, &["b"]), "?"),
        "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    a = core.add(x, 1)\n    b = match ? {\n        _ => {\n            b2 = core.mul(a, 2)\n            yield b2\n        }\n    }\n    y = core.abs(b)\n}\n",
    );
    let before = "fn f(item: f64) -> () {\n}\n";
    let empty = |op: Op, body: &str| gives_with(&typed(&[]), before, op, &format!("fn f(item: f64) -> () {{\n{body}}}\n"));
    empty(
        with_selector(surround(StructureKind::Handle, &[]), "?"),
        "    #handle_node: _ = handle ? {\n        ok => {\n        }\n        _(other) => {\n        }\n    }\n",
    );
    // The clause is named `item`, numbered when taken (N-14).
    empty(with_over(surround(StructureKind::For, &[]), "?"), "    #for_node: _ = for item2 in ? {}\n");
    // A hole is not a bound of a range, and a kind that takes no value takes no hole.
    refused_with(&typed(&[]), before, with_over(surround(StructureKind::For, &[]), "?..3"), "params.invalid", "over");
    refused_with(&typed(&[]), before, with_selector(surround(StructureKind::Loop, &[]), "?"), "params.invalid", "selector");
}

#[test]
fn a_place_and_a_size_are_written_and_the_nodes_stay_where_they_are() {
    let before = "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(x, 1)\n    b = core.mul(a, 2)\n    y = core.abs(b)\n}\n\nlayout {\n    node a at (160, 80)\n    node b at (320, 88)\n    node y at (480, 80)\n    wire a -> b.a via (240, 40) (240, 48)\n}\n";
    // 160 - 104 and 80 + 16, and so on: each place, the points of a wire included, from the corner of the structure.
    let edited = gives_with(
        &typed(&[]),
        before,
        placed(with_selector(surround(StructureKind::Match, &["a", "b"]), "?"), Some((104, -16)), Some((320, 200))),
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    b = match ? {\n        _ => {\n            a = core.add(x, 1)\n            b2 = core.mul(a, 2)\n            yield b2\n        }\n    }\n    y = core.abs(b)\n}\n\nlayout {\n    frame b size (320, 200)\n    node a at (56, 96)\n    node b at (104, -16)\n    node b2 at (216, 104)\n    node y at (480, 80)\n    wire a -> b2.a via (136, 56) (136, 64)\n}\n",
    );
    assert_eq!(edited.points.get("at"), Some(&Point { x: 104, y: -16 }));
    assert_eq!(edited.points.get("size"), Some(&Point { x: 320, y: 200 }));
    // An empty one, at its corner.
    let edited = gives_with(
        &typed(&[]),
        "fn f() -> () {\n}\n",
        placed(surround(StructureKind::Loop, &[]), Some((40, 80)), Some((160, 96))),
        "fn f() -> () {\n    #loop_node: _ = loop {\n        until ?\n    }\n}\n\nlayout {\n    frame #loop_node size (160, 96)\n    node #loop_node at (40, 80)\n}\n",
    );
    assert_eq!(edited.points.get("size"), Some(&Point { x: 160, y: 96 }));
    // Without `size`, none is written, and nothing says one was.
    let edited = run_with(&typed(&[]), "fn f() -> () {\n}\n", surround(StructureKind::Loop, &[])).unwrap_or_else(|error| panic!("{error:?}"));
    assert!(edited.points.is_empty());
    for size in [(0, 96), (160, -8), (1_000_001, 96)] {
        refused_with(&typed(&[]), before, placed(surround(StructureKind::Loop, &["a"]), None, Some(size)), "params.invalid", "size");
    }
    refused_with(&typed(&[]), before, placed(surround(StructureKind::Loop, &["a"]), Some((1_000_001, 0)), None), "params.invalid", "at");
}

fn with_arm(op: Op, source: &str) -> Op {
    match op {
        Op::StructureSurround { file, kind, nodes, selector, over, within, at, size, .. } => {
            Op::StructureSurround { file, kind, nodes, selector, over, arm: Some(source.to_owned()), within, at, size }
        }
        other => other,
    }
}

/// An `events` (0.7.0, commands.md 9.6 and 9.10): the nodes go in the arm of the source `arm`, as the parser writes it, and
/// what leaves them is yielded by that arm, the one there is.
#[test]
fn an_events_surrounds_the_nodes_in_the_arm_of_its_source() {
    let edited = gives_with(
        &typed(&[]),
        CHAIN,
        with_arm(surround(StructureKind::Events, &["b"]), "voltage( v )"),
        "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    a = core.add(x, 1)\n    b = events {\n        voltage(v) => {\n            b2 = core.mul(a, 2)\n            yield b2\n        }\n    }\n    y = core.abs(b)\n}\n",
    );
    assert_eq!(renamed(&edited), [("b".to_owned(), "b2".to_owned())]);
    assert_eq!(edited.names.get("structure").map(String::as_str), Some("b"));
    // A source with no value, and a `timeout` whose duration is a hole.
    gives_with(
        &typed(&[]),
        CHAIN,
        with_arm(surround(StructureKind::Events, &["b"]), "timeout ?"),
        "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    a = core.add(x, 1)\n    b = events {\n        timeout ? => {\n            b2 = core.mul(a, 2)\n            yield b2\n        }\n    }\n    y = core.abs(b)\n}\n",
    );
    // Its source is not a hole, it has no selector, and goes over nothing.
    refused_with(&typed(&[]), CHAIN, surround(StructureKind::Events, &["b"]), "params.invalid", "arm");
    refused_with(&typed(&[]), CHAIN, with_selector(with_arm(surround(StructureKind::Events, &["b"]), "stop"), "ok"), "params.invalid", "selector");
    refused_with(&typed(&[]), CHAIN, with_over(with_arm(surround(StructureKind::Events, &["b"]), "stop"), "x"), "params.invalid", "over");
    // Patterns of a `match`, or two arms, are no source.
    refused_with(&typed(&[]), CHAIN, with_arm(surround(StructureKind::Events, &["b"]), "1, 2"), "params.invalid", "arm");
    refused_with(&typed(&[]), CHAIN, with_arm(surround(StructureKind::Events, &["b"]), "stop => { } quit"), "params.invalid", "arm");
    // The value of the event would hide `a`, which the nodes read; `ok`, which they do not read, it may hide (R-3).
    refused_with(&typed(&[]), CHAIN, with_arm(surround(StructureKind::Events, &["b"]), "voltage(a)"), "name.taken", "arm");
    gives_with(
        &typed(&[]),
        CHAIN,
        with_arm(surround(StructureKind::Events, &["b"]), "voltage(ok)"),
        "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    a = core.add(x, 1)\n    b = events {\n        voltage(ok) => {\n            b2 = core.mul(a, 2)\n            yield b2\n        }\n    }\n    y = core.abs(b)\n}\n",
    );
    // A duration that the frame sees and that the nodes do not make, as a wire to `b.timeout`.
    gives_with(
        &typed(&[]),
        CHAIN,
        with_arm(surround(StructureKind::Events, &["b"]), "timeout x"),
        "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    a = core.add(x, 1)\n    b = events {\n        timeout x => {\n            b2 = core.mul(a, 2)\n            yield b2\n        }\n    }\n    y = core.abs(b)\n}\n",
    );
    refused_with(&typed(&[]), CHAIN, with_arm(surround(StructureKind::Events, &["a", "b"]), "timeout a"), "wire.cycle", "arm");
    refused_with(&typed(&[]), CHAIN, with_arm(surround(StructureKind::Events, &["b"]), "timeout nowhere"), "params.invalid", "arm");
    // A notifier that the nodes make would be heard by the structure that holds it.
    refused_with(&typed(&[]), CHAIN, with_arm(surround(StructureKind::Events, &["a", "b"]), "a(v)"), "wire.cycle", "arm");
}

#[test]
fn an_empty_events_has_the_arm_of_its_source() {
    let before = "fn f(items: [f64], ok: bool) -> () {\n}\n";
    let edited = gives_with(
        &typed(&[]),
        before,
        with_arm(surround(StructureKind::Events, &[]), "stop"),
        "fn f(items: [f64], ok: bool) -> () {\n    #events_node: _ = events {\n        stop => {\n        }\n    }\n}\n",
    );
    assert_eq!(edited.names.get("structure").map(String::as_str), Some("#events_node"));
    // In a loop, where it waits (spec 6.5).
    let looping = "fn f(items: [f64], ok: bool) -> () {\n    #l: _ = loop {\n        until ?\n    }\n}\n";
    let mut op = with_arm(surround(StructureKind::Events, &[]), "timeout 1 s");
    if let Op::StructureSurround { within, .. } = &mut op {
        *within = Within { inside: Some("#l".to_owned()), arm: None };
    }
    gives_with(
        &typed(&[]),
        looping,
        op,
        "fn f(items: [f64], ok: bool) -> () {\n    #l: _ = loop {\n        #events_node: _ = events {\n            timeout 1 s => {\n            }\n        }\n        until ?\n    }\n}\n",
    );
}

/// The arms of an `events` take what those of a `match` take (commands.md 9.10): a node by `arm`, a wire out of an arm.
#[test]
fn an_arm_of_an_events_takes_nodes_and_gives_its_values() {
    let before = "use core\n\nfn f(x: f64) -> (y: f64) {\n    #h: _ = events {\n        stop => {\n        }\n        voltage(v) => {\n        }\n    }\n    y = core.abs(x)\n}\n";
    let within = Within { inside: Some("#h".to_owned()), arm: Some("voltage".to_owned()) };
    let op = Op::ConstantAdd { file: FILE.to_owned(), value: "1 V".to_owned(), at: None, name: None, within };
    gives_with(
        &typed(&[]),
        before,
        op,
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    #h: _ = events {\n        stop => {\n        }\n        voltage(v) => {\n            constant = 1 V\n        }\n    }\n    y = core.abs(x)\n}\n",
    );
    let yielding = "use core\n\nfn f(x: f64) -> (y: f64) {\n    h = events {\n        stop => yield ?\n        voltage(v) => yield ?\n    }\n    y = core.abs(h)\n}\n";
    gives_with(
        &typed(&[]),
        yielding,
        connect_arm("v", "h", Some("voltage(v)")),
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    h = events {\n        stop => yield ?\n        voltage(v) => yield v\n    }\n    y = core.abs(h)\n}\n",
    );
    gives_with(
        &typed(&[]),
        yielding,
        connect_arm("x", "h", Some("stop")),
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    h = events {\n        stop => yield x\n        voltage(v) => yield ?\n    }\n    y = core.abs(h)\n}\n",
    );
    refused_with(&typed(&[]), yielding, connect_arm("x", "h", Some("quit")), "edit.unknown", "arm");
    // Into an `events` that gives nothing, from inside an arm: its first output, the other arm yielding a hole.
    let nothing = "use core\n\nfn f(x: f64) -> (y: f64) {\n    #h: _ = events {\n        stop => {\n        }\n        voltage(v) => {\n            d = core.abs(v)\n        }\n    }\n    y = x\n}\n";
    gives_with(
        &typed(&[]),
        nothing,
        connect_arm("d", "#h", Some("voltage")),
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    #h: d2 = events {\n        stop => yield ?\n        voltage(v) => {\n            d = core.abs(v)\n            yield d\n        }\n    }\n    y = x\n}\n",
    );
}

fn connect_arm(from: &str, to: &str, arm: Option<&str>) -> Op {
    Op::WireConnect {
        file: FILE.to_owned(),
        from: from.to_owned(),
        to: to.to_owned(),
        arm: arm.map(str::to_owned),
        replace: false,
        accept_mismatch: false,
        through: None,
    }
}

/// A loop with a carry, a `collect` and its `until` holes, and a match whose second arm yields a hole.
const PARTS: &str = "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    m = match ok {\n        true => yield x\n        false => yield ?\n    }\n    t, c = loop carry n = 0.0 {\n        z = core.abs(n)\n        collect ?\n        until ?\n    }\n    y = m\n}\n";

#[test]
fn a_wire_reaches_the_yield_the_collect_the_until_and_the_next_of_a_structure() {
    gives_with(
        &typed(&[]),
        PARTS,
        connect_arm("x", "m", Some("false")),
        "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    m = match ok {\n        true => yield x\n        false => yield x\n    }\n    t, c = loop carry n = 0.0 {\n        z = core.abs(n)\n        collect ?\n        until ?\n    }\n    y = m\n}\n",
    );
    gives_with(
        &typed(&[]),
        PARTS,
        connect_arm("z", "c", None),
        "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    m = match ok {\n        true => yield x\n        false => yield ?\n    }\n    t, c = loop carry n = 0.0 {\n        z = core.abs(n)\n        collect z\n        until ?\n    }\n    y = m\n}\n",
    );
    gives_with(
        &typed(&[]),
        PARTS,
        connect_arm("ok", "t", None),
        "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    m = match ok {\n        true => yield x\n        false => yield ?\n    }\n    t, c = loop carry n = 0.0 {\n        z = core.abs(n)\n        collect ?\n        until ok\n    }\n    y = m\n}\n",
    );
    // `next n` has no line yet: one comes.
    gives_with(
        &typed(&[]),
        PARTS,
        connect_arm("z", "t.next.n", None),
        "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    m = match ok {\n        true => yield x\n        false => yield ?\n    }\n    t, c = loop carry n = 0.0 {\n        z = core.abs(n)\n        next n = z\n        collect ?\n        until ?\n    }\n    y = m\n}\n",
    );
    refused_with(&typed(&[]), PARTS, connect_arm("x", "m", Some("maybe")), "edit.unknown", "arm");
    refused_with(&typed(&[]), PARTS, connect_arm("x", "t.next.q", None), "edit.unknown", "to");
}

#[test]
fn a_node_a_constant_and_a_paste_go_into_the_arm_named() {
    let before = "fn f(x: f64, ok: bool) -> () {\n    #m: _ = match ok {\n        true => {\n        }\n        false => {\n        }\n    }\n}\n";
    let within = Within { inside: Some("#m".to_owned()), arm: Some("false".to_owned()) };
    let op = Op::NodeAdd { file: FILE.to_owned(), call: "core.abs".to_owned(), at: None, name: None, into: None, within: within.clone() };
    gives_with(
        &typed(&[]),
        before,
        op,
        "use core\n\nfn f(x: f64, ok: bool) -> () {\n    #m: _ = match ok {\n        true => {\n        }\n        false => {\n            abs = core.abs()\n        }\n    }\n}\n",
    );
    let op = Op::ConstantAdd { file: FILE.to_owned(), value: "1 V".to_owned(), at: None, name: None, within: within.clone() };
    gives_with(
        &typed(&[]),
        before,
        op,
        "fn f(x: f64, ok: bool) -> () {\n    #m: _ = match ok {\n        true => {\n        }\n        false => {\n            constant = 1 V\n        }\n    }\n}\n",
    );
    let fragment = "labcraft 1\n\nfn clipboard() -> () {\n    k = 2.0\n}\n";
    let op = Op::FragmentPaste { file: FILE.to_owned(), text: fragment.to_owned(), at: Point { x: 0, y: 0 }, within: within.clone() };
    gives_with(
        &typed(&[]),
        before,
        op,
        "fn f(x: f64, ok: bool) -> () {\n    #m: _ = match ok {\n        true => {\n        }\n        false => {\n            k = 2.0\n        }\n    }\n}\n",
    );
    let unknown = Within { inside: Some("#m".to_owned()), arm: Some("1".to_owned()) };
    let op = Op::ConstantAdd { file: FILE.to_owned(), value: "1 V".to_owned(), at: None, name: None, within: unknown };
    let error = refused_with(&typed(&[]), before, op, "edit.unknown", "arm");
    assert_eq!(error.expected, ["true", "false"]);
    let lone = Within { inside: None, arm: Some("true".to_owned()) };
    let op = Op::ConstantAdd { file: FILE.to_owned(), value: "1 V".to_owned(), at: None, name: None, within: lone };
    refused_with(&typed(&[]), before, op, "params.invalid", "arm");
}

fn disconnect_arm(wire: &str, arm: Option<&str>) -> Op {
    Op::WireDisconnect { file: FILE.to_owned(), wire: wire.to_owned(), arm: arm.map(str::to_owned), at: None }
}

/// Every part of `PARTS` wired.
const WIRED: &str = "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    m = match ok {\n        true => yield x\n        false => yield x\n    }\n    t, c = loop carry n = 0.0 {\n        z = core.abs(n)\n        next n = z\n        collect z\n        until ok\n    }\n    y = m\n}\n";

#[test]
fn a_wire_to_a_part_of_a_structure_is_disconnected() {
    // A `yield` gets a hole, as a `collect` and an `until` do (9.1); the line of a `next` goes.
    gives_with(
        &typed(&[]),
        WIRED,
        disconnect_arm("x -> m", Some("false")),
        "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    m = match ok {\n        true => yield x\n        false => yield ?\n    }\n    t, c = loop carry n = 0.0 {\n        z = core.abs(n)\n        next n = z\n        collect z\n        until ok\n    }\n    y = m\n}\n",
    );
    gives_with(
        &typed(&[]),
        WIRED,
        disconnect_arm("z -> c", None),
        "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    m = match ok {\n        true => yield x\n        false => yield x\n    }\n    t, c = loop carry n = 0.0 {\n        z = core.abs(n)\n        next n = z\n        collect ?\n        until ok\n    }\n    y = m\n}\n",
    );
    gives_with(
        &typed(&[]),
        WIRED,
        disconnect_arm("ok -> t", None),
        "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    m = match ok {\n        true => yield x\n        false => yield x\n    }\n    t, c = loop carry n = 0.0 {\n        z = core.abs(n)\n        next n = z\n        collect z\n        until ?\n    }\n    y = m\n}\n",
    );
    gives_with(
        &typed(&[]),
        WIRED,
        disconnect_arm("z -> t.next.n", None),
        "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    m = match ok {\n        true => yield x\n        false => yield x\n    }\n    t, c = loop carry n = 0.0 {\n        z = core.abs(n)\n        collect z\n        until ok\n    }\n    y = m\n}\n",
    );
    refused_with(&typed(&[]), WIRED, disconnect_arm("z -> m", Some("true")), "edit.unknown", "wire");
}

#[test]
fn a_yield_wire_is_found_without_its_arm_when_one_arm_yields_the_value() {
    let before = "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    m = match ok {\n        true => {\n            d = core.abs(x)\n            yield d\n        }\n        false => yield x\n    }\n    y = m\n}\n";
    gives_with(
        &typed(&[]),
        before,
        disconnect_arm("d -> m", None),
        "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    m = match ok {\n        true => {\n            d = core.abs(x)\n            yield ?\n        }\n        false => yield x\n    }\n    y = m\n}\n",
    );
    // `x` is yielded by one arm, and is no selector: that arm.
    gives_with(
        &typed(&[]),
        before,
        disconnect_arm("x -> m", None),
        "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    m = match ok {\n        true => {\n            d = core.abs(x)\n            yield d\n        }\n        false => yield ?\n    }\n    y = m\n}\n",
    );
}

/// Commands.md 9.6: a wire between two nodes surrounded keeps its route, counted from the corner of the nodes, and names
/// the values by the names they take inside; the nodes are fixed in the new frame, from that corner. Without a drawing,
/// the structure stands at the corner. Spec 5.2: the `node` entries by name, then the `wire` entries.
#[test]
fn a_route_between_two_nodes_surrounded_is_kept_with_their_names_inside() {
    let before = "use core\n\nfn f(x: f64, ok: bool) -> (y: f64, z: f64) {\n    a = core.abs(x)\n    b = core.abs(a)\n    y = core.abs(b)\n    z = core.abs(a)\n}\n\nlayout {\n    node a at (40, 80)\n    node b at (200, 120)\n    wire a -> b via (120, 80) (120, 136)\n}\n";
    gives_with(
        &typed(&[("ok", TypeKind::Bool)]),
        before,
        with_selector(surround(StructureKind::Match, &["a", "b"]), "ok"),
        "use core\n\nfn f(x: f64, ok: bool) -> (y: f64, z: f64) {\n    a, b = match ok {\n        true => {\n            a2 = core.abs(x)\n            b2 = core.abs(a2)\n            yield (a2, b2)\n        }\n        false => yield (?, ?)\n    }\n    y = core.abs(b)\n    z = core.abs(a)\n}\n\nlayout {\n    node a at (40, 80)\n    node a2 at (0, 0)\n    node b2 at (160, 40)\n    wire a2 -> b2 via (80, 0) (80, 56)\n}\n",
    );
}

/// Commands.md 9.6: the entries of the nodes surrounded are rewritten in the new frame, and the size of the new structure is
/// automatic. The `for` read outside takes the name `ys2` inside, so the size of its frame goes to `ys2`, not to the `match`.
#[test]
fn a_structure_surrounded_keeps_the_size_of_its_frame() {
    gives_with(
        &typed(&[]),
        "fn f() -> (y: [f64]) {\n    ys = for item in [1.0, 2.0] {\n        collect item\n    }\n    y = ys\n}\n\nlayout {\n    frame ys size (320, 200)\n    node ys at (40, 80)\n}\n",
        with_selector(surround(StructureKind::Match, &["ys"]), "?"),
        "fn f() -> (y: [f64]) {\n    ys = match ? {\n        _ => {\n            ys2 = for item in [1.0, 2.0] {\n                collect item\n            }\n            yield ys2\n        }\n    }\n    y = ys\n}\n\nlayout {\n    frame ys2 size (320, 200)\n    node ys at (40, 80)\n    node ys2 at (0, 0)\n}\n",
    );
}

/// Spec 11: the points of a wire are in the frame of the wire, so a structure that moves moves what it holds, and the entries of that
/// do not change. The wire between two nodes of the `for` keeps its route when a `match` surrounds the `for`.
#[test]
fn a_route_inside_a_structure_surrounded_stays() {
    gives_with(
        &typed(&[]),
        "use core\n\nfn f() -> () {\n    ys = for item in [1.0, 2.0] {\n        a = core.abs(item)\n        b = core.abs(a)\n        collect b\n    }\n}\n\nlayout {\n    node a at (16, 24)\n    node b at (120, 64)\n    node ys at (40, 80)\n    wire a -> b via (80, 48)\n}\n",
        with_selector(surround(StructureKind::Match, &["ys"]), "?"),
        "use core\n\nfn f() -> () {\n    #match_node: _ = match ? {\n        _ => {\n            ys = for item in [1.0, 2.0] {\n                a = core.abs(item)\n                b = core.abs(a)\n                collect b\n            }\n        }\n    }\n}\n\nlayout {\n    node #match_node at (40, 80)\n    node a at (16, 24)\n    node b at (120, 64)\n    node ys at (0, 0)\n    wire a -> b via (80, 48)\n}\n",
    );
}

/// Commands.md 9.6 and spec 11: the size of a structure surrounded is that of the same structure after the command, by the name or the
/// label that designates it, its comment with it, also when it has no `node` entry and is not drawn. The new structure has a size
/// only when `size` gives one, and then has one `frame` entry (`LC5007`). Without `size`, a line that has a label leaves its name to
/// the `for` of an arm, whose size stays.
#[test]
fn the_size_of_a_frame_stays_with_its_structure() {
    let alone = "fn f() -> (y: [f64]) {\n    ys = for item in [1.0, 2.0] {\n        collect item\n    }\n    y = ys\n}\n";
    let around = "fn f() -> (y: [f64]) {\n    ys = match ? {\n        _ => {\n            ys2 = for item in [1.0, 2.0] {\n                collect item\n            }\n            yield ys2\n        }\n    }\n    y = ys\n}\n";
    // A line of an arm gives a wire the name `ys` too.
    let second =
        "    m = match c {\n        true => {\n            ys = v\n            yield ys\n        }\n        false => yield ys\n    }\n    y = m\n}\n";
    let beside = format!("fn f(v: [f64], c: bool) -> (y: [f64]) {{\n    ys = for item in [1.0, 2.0] {{\n        collect item\n    }}\n{second}");
    let labelled = format!(
        "fn f(v: [f64], c: bool) -> (y: [f64]) {{\n    #ys: ys = match ? {{\n        _ => {{\n            ys2 = for item in [1.0, 2.0] {{\n                collect item\n            }}\n            yield ys2\n        }}\n    }}\n{second}"
    );
    let unread = "    #match_node: _ = match ? {\n        _ => {\n            ys = for item in [1.0, 2.0] {\n                collect item\n            }\n        }\n    }\n";
    let kept = SIZED.replace("    node ys at (40, 80)\n", "");
    // The `for` of an arm has the size: the node outside has the label `#a`.
    let in_an_arm = "fn f(v: [f64], c: bool) -> (y: [f64], z: [f64]) {\n    m = match c {\n        true => {\n            ys = for item in v {\n                collect item\n            }\n            yield ys\n        }\n        false => yield v\n    }\n    y = g(m)\n";
    let (at, area) = (Some((16, 40)), Some((400, 320)));
    for (before, node, (corner, size), after) in [
        (
            format!("{alone}\nlayout {{\n    frame ys size (320, 200)\n    node ys at (40, 80)\n}}\n"),
            "ys",
            (at, area),
            format!(
                "{around}\nlayout {{\n    frame ys size (400, 320)\n    frame ys2 size (320, 200)\n    node ys at (16, 40)\n    node ys2 at (24, 40)\n}}\n"
            ),
        ),
        (
            format!("{beside}\nlayout {{\n    frame ys size (320, 200)\n    node ys at (40, 80)\n}}\n"),
            "@4",
            (at, area),
            format!(
                "{labelled}\nlayout {{\n    frame #ys size (400, 320)\n    frame ys2 size (320, 200)\n    node #ys at (16, 40)\n    node ys2 at (24, 40)\n}}\n"
            ),
        ),
        (
            format!("{alone}\nlayout {{\n    // Wide enough for the plot.\n    frame ys size (320, 200)\n}}\n"),
            "ys",
            (None, None),
            format!("{around}\nlayout {{\n    // Wide enough for the plot.\n    frame ys2 size (320, 200)\n}}\n"),
        ),
        // Named by its label, which is not the value `a`: the label stays.
        (
            "fn f() -> (y: [f64]) {\n    #a: a = for item in [1.0, 2.0] {\n        collect item\n    }\n    y = a\n}\n\nlayout {\n    frame #a size (320, 200)\n    node #a at (40, 80)\n}\n".to_owned(),
            "#a",
            (None, None),
            "fn f() -> (y: [f64]) {\n    a = match ? {\n        _ => {\n            #a: a2 = for item in [1.0, 2.0] {\n                collect item\n            }\n            yield a2\n        }\n    }\n    y = a\n}\n\nlayout {\n    frame #a size (320, 200)\n    node #a at (0, 0)\n    node a at (40, 80)\n}\n".to_owned(),
        ),
        (kept.clone(), "@11", (None, None), kept.replace("    ys = for item in [1.0, 2.0] {\n        collect item\n    }\n", unread)),
        (
            format!("{in_an_arm}    #a: ys = g(v)\n    z = g(ys)\n}}\n\nlayout {{\n    frame ys size (320, 200)\n    node #a at (40, 80)\n}}\n"),
            "#a",
            (None, None),
            format!(
                "{in_an_arm}    #ys: ys = match ? {{\n        _ => {{\n            #a: ys2 = g(v)\n            yield ys2\n        }}\n    }}\n    z = g(ys)\n}}\n\nlayout {{\n    frame ys size (320, 200)\n    node #a at (0, 0)\n    node #ys at (40, 80)\n}}\n"
            ),
        ),
    ] {
        let op = placed(with_selector(surround(StructureKind::Match, &[node]), "?"), corner, size);
        gives_with(&typed(&[]), &before, op, &after);
    }
}

/// Commands.md 9.6 and spec 11, one entry per frame: `a -> m`, between two nodes surrounded, is counted from the corner (40, 80);
/// `a -> b`, from the edge of `m` to a node in it, and `b -> m`, from that node to the `yield`, are in the frame of the arm and stay.
/// Each names `a` and `m` by their names inside. `m -> y` crosses the edge of the new structure, and goes. Around `a` alone, `a -> m`
/// and `a -> b`, which start at the new structure now, go, and the other wires, which are outside, do not change.
#[test]
fn a_route_into_a_structure_surrounded_takes_the_names_inside() {
    let m = "    m = match c {\n        true => {\n            b = core.add(a, 1)\n            yield b\n        }\n        false => yield x\n    }\n";
    let m2 = "            m2 = match c {\n                true => {\n                    b = core.add(a2, 1)\n                    yield b\n                }\n                false => yield x\n            }\n";
    let function = |lines: &str, entries: &str| {
        format!(
            "use core\n\nfn f(x: f64, c: bool) -> (y: f64, z: f64) {{\n{lines}    y = core.abs(m)\n    z = core.abs(a)\n}}\n\nlayout {{\n{entries}}}\n"
        )
    };
    let before = function(
        &format!("    a = core.abs(x)\n{m}"),
        "    node a at (40, 80)\n    node b at (16, 24)\n    node m at (200, 80)\n    wire a -> b via (8, 40)\n    wire a -> m via (160, 96)\n    wire b -> m via (80, 48)\n    wire m -> y via (300, 96)\n",
    );
    let both = function(
        &format!("    a, m = match ? {{\n        _ => {{\n            a2 = core.abs(x)\n{m2}            yield (a2, m2)\n        }}\n    }}\n"),
        "    node a at (40, 80)\n    node a2 at (0, 0)\n    node b at (16, 24)\n    node m2 at (160, 0)\n    wire a2 -> b via (8, 40)\n    wire a2 -> m2 via (120, 16)\n    wire b -> m2 via (80, 48)\n",
    );
    let alone = function(
        &format!("    a = match ? {{\n        _ => {{\n            a2 = core.abs(x)\n            yield a2\n        }}\n    }}\n{m}"),
        "    node a at (40, 80)\n    node a2 at (0, 0)\n    node b at (16, 24)\n    node m at (200, 80)\n    wire b -> m via (80, 48)\n    wire m -> y via (300, 96)\n",
    );
    for (nodes, after) in [(&["a", "m"][..], both), (&["a"], alone)] {
        gives_with(&typed(&[]), &before, with_selector(surround(StructureKind::Match, nodes), "?"), &after);
    }
}

/// Spec 11: `wire #a -> b.after`, an order wire, starts at a label, and `wire k -> #a` ends at one. The line of `#a` gives the value `a`,
/// which takes the name `a2` inside; its label stays, and so do the two ends.
#[test]
fn a_route_from_a_label_or_to_one_keeps_the_label_inside() {
    gives_with(
        &typed(&[]),
        "use core\n\nfn f(x: f64) -> (y: f64, z: f64) {\n    k = core.abs(x)\n    #a: a = core.abs(k)\n    b = core.add(a, 1, after: #a)\n    y = core.abs(a)\n    z = core.abs(b)\n}\n\nlayout {\n    node #a at (200, 80)\n    node b at (360, 80)\n    node k at (40, 80)\n    wire #a -> b.after via (320, 120)\n    wire k -> #a via (120, 96)\n}\n",
        with_selector(surround(StructureKind::Match, &["k", "#a", "b"]), "?"),
        "use core\n\nfn f(x: f64) -> (y: f64, z: f64) {\n    a, b = match ? {\n        _ => {\n            k = core.abs(x)\n            #a: a2 = core.abs(k)\n            b2 = core.add(a2, 1, after: #a)\n            yield (a2, b2)\n        }\n    }\n    y = core.abs(a)\n    z = core.abs(b)\n}\n\nlayout {\n    node #a at (160, 0)\n    node a at (40, 80)\n    node b2 at (320, 0)\n    node k at (0, 0)\n    wire #a -> b2.after via (280, 40)\n    wire k -> #a via (80, 16)\n}\n",
    );
}

/// Spec 11: the wire of a value from outside has one entry per frame. `x -> m.x` enters `m` in the frame that the nodes leave: it crosses
/// the edge of the new structure, and goes. `x -> b`, from the edge of `m` to a node, and `x -> m`, to the `yield` of the other arm, are
/// in frames that `m` holds: they stay as written. So does `k -> n.s`, from the edge of a loop to its `next s`, while `k -> n.k` goes.
#[test]
fn a_route_inside_a_structure_surrounded_stays_when_its_value_comes_from_outside() {
    let surrounded = |before: &str, node: &str, after: &str| {
        gives_with(&typed(&[]), before, with_selector(surround(StructureKind::Match, &[node]), "?"), after);
    };
    surrounded(
        "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {\n    m = match c {\n        true => {\n            b = core.add(x, 1)\n            yield b\n        }\n        false => yield x\n    }\n    y = core.abs(m)\n}\n\nlayout {\n    node b at (64, 24)\n    node m at (200, 80)\n    wire x -> b via (24, 40)\n    wire x -> m via (100, 150)\n    wire x -> m.x via (120, 96)\n}\n",
        "m",
        "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {\n    m = match ? {\n        _ => {\n            m2 = match c {\n                true => {\n                    b = core.add(x, 1)\n                    yield b\n                }\n                false => yield x\n            }\n            yield m2\n        }\n    }\n    y = core.abs(m)\n}\n\nlayout {\n    node b at (64, 24)\n    node m at (200, 80)\n    node m2 at (0, 0)\n    wire x -> b via (24, 40)\n    wire x -> m2 via (100, 150)\n}\n",
    );
    surrounded(
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    k = core.abs(x)\n    n = loop carry s = 0.0 {\n        next s = k\n        until true\n    }\n    y = core.abs(n)\n}\n\nlayout {\n    node k at (40, 80)\n    node n at (200, 80)\n    wire k -> n.k via (160, 96)\n    wire k -> n.s via (24, 40)\n}\n",
        "n",
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    k = core.abs(x)\n    n = match ? {\n        _ => {\n            n2 = loop carry s = 0.0 {\n                next s = k\n                until true\n            }\n            yield n2\n        }\n    }\n    y = core.abs(n)\n}\n\nlayout {\n    node k at (40, 80)\n    node n at (200, 80)\n    node n2 at (0, 0)\n    wire k -> n2.s via (24, 40)\n}\n",
    );
}

/// Commands.md 9.6, "The error chain": in a loop, what reads the error `e1` that enters reads the carry `err2`, so the wires in the arms
/// of the `match` surrounded carry `err2` and their entries name it (spec 11). An order wire, of `after: e1`, still starts at `e1`: into
/// `#close`, which reads the error too, into `t`, which only waits, and into `ws`, where a node only waits. `es` reads the error in the
/// `collect` that it holds. In a `match` there is no carry, and every entry keeps `e1`. `e1 -> e2.e1`, which enters the `match`
/// surrounded from outside, goes.
#[test]
fn a_route_from_the_error_that_enters_a_loop_takes_the_name_of_its_carry() {
    let judge = typed(&[("e1", TypeKind::Error), ("e2", TypeKind::Error), ("e3", TypeKind::Error)]);
    let function = |line: &str, entries: &str| {
        format!(
            "use time\nuse visa\n\nfn f(r: string, ok: bool, v: [f64]) -> (err: error) {{\n    s, e1 = visa.open(r)\n{line}    err = e2\n}}\n\nlayout {{\n    node #close at (64, 24)\n    node e2 at (240, 80)\n{entries}}}\n"
        )
    };
    let before = function(
        "    e2 = match ok {\n        true => {\n            #close: e3 = visa.close(s, err: e1, after: e1)\n            es = for item in v {\n                collect e1\n            }\n            t, _ = time.now(after: e1)\n            ws = for item in v {\n                u, _ = time.now(after: e1)\n                collect u\n            }\n            yield e3\n        }\n        false => yield e1\n    }\n",
        "    node t at (64, 120)\n    wire e1 -> #close.after via (24, 64)\n    wire e1 -> #close.err via (24, 40)\n    wire e1 -> e2 via (100, 150)\n    wire e1 -> e2.e1 via (200, 96)\n    wire e1 -> es via (24, 200)\n    wire e1 -> t via (24, 136)\n    wire e1 -> ws via (24, 240)\n",
    );
    let in_a_loop = function(
        "    e2 = loop carry err2 = e1 {\n        e2_2 = match ok {\n            true => {\n                #close: e3 = visa.close(s, err: err2, after: e1)\n                es = for item in v {\n                    collect err2\n                }\n                t, _ = time.now(after: e1)\n                ws = for item in v {\n                    u, _ = time.now(after: e1)\n                    collect u\n                }\n                yield e3\n            }\n            false => yield err2\n        }\n        next err2 = e2_2\n        until ?\n    }\n",
        "    node e2_2 at (0, 0)\n    node t at (64, 120)\n    wire e1 -> #close.after via (24, 64)\n    wire e1 -> t via (24, 136)\n    wire e1 -> ws via (24, 240)\n    wire err2 -> #close.err via (24, 40)\n    wire err2 -> e2_2 via (100, 150)\n    wire err2 -> es via (24, 200)\n",
    );
    let in_a_match = function(
        "    e2 = match ? {\n        _ => {\n            e2_2 = match ok {\n                true => {\n                    #close: e3 = visa.close(s, err: e1, after: e1)\n                    es = for item in v {\n                        collect e1\n                    }\n                    t, _ = time.now(after: e1)\n                    ws = for item in v {\n                        u, _ = time.now(after: e1)\n                        collect u\n                    }\n                    yield e3\n                }\n                false => yield e1\n            }\n            yield e2_2\n        }\n    }\n",
        "    node e2_2 at (0, 0)\n    node t at (64, 120)\n    wire e1 -> #close.after via (24, 64)\n    wire e1 -> #close.err via (24, 40)\n    wire e1 -> e2_2 via (100, 150)\n    wire e1 -> es via (24, 200)\n    wire e1 -> t via (24, 136)\n    wire e1 -> ws via (24, 240)\n",
    );
    gives_with(&judge, &before, surround(StructureKind::Loop, &["e2"]), &in_a_loop);
    gives_with(&judge, &before, with_selector(surround(StructureKind::Match, &["e2"]), "?"), &in_a_match);
}

/// Spec R-2 and 11: `v -> a` and `v -> w`, to the `yield` of the other arm, start at the input `v`, and are in frames that `w` holds: they
/// stay, by that name. `v -> w.v`, from the input to the edge of `w`, crosses the edge of the new structure, and goes. In a loop, the
/// input `err` is the error that enters, so `err -> e` carries `err2`.
#[test]
fn a_route_from_an_input_that_has_the_name_of_an_output_keeps_the_name() {
    gives_with(
        &typed(&[]),
        "use core\n\nfn f(v: f64, x: f64, ok: bool) -> (v: f64, w: f64) {\n    v = core.abs(x)\n    w = match ok {\n        true => {\n            a = core.add(v, 1)\n            yield a\n        }\n        false => yield v\n    }\n}\n\nlayout {\n    wire v -> a via (24, 40)\n    wire v -> w via (24, 100)\n    wire v -> w.v via (120, 96)\n}\n",
        with_selector(surround(StructureKind::Match, &["v", "w"]), "?"),
        "use core\n\nfn f(v: f64, x: f64, ok: bool) -> (v: f64, w: f64) {\n    v, w = match ? {\n        _ => {\n            abs = core.abs(x)\n            value = match ok {\n                true => {\n                    a = core.add(v, 1)\n                    yield a\n                }\n                false => yield v\n            }\n            yield (abs, value)\n        }\n    }\n}\n\nlayout {\n    wire v -> a via (24, 40)\n    wire v -> value via (24, 100)\n}\n",
    );
    gives_with(
        &typed(&[("err", TypeKind::Error), ("e", TypeKind::Error)]),
        "use visa\n\nfn f(r: string, ok: bool, err: error) -> (err: error) {\n    err = match ok {\n        true => {\n            _, e = visa.open(r, err: err)\n            yield e\n        }\n        false => yield err\n    }\n}\n\nlayout {\n    wire err -> e via (24, 40)\n}\n",
        surround(StructureKind::Loop, &["err"]),
        "use visa\n\nfn f(r: string, ok: bool, err: error) -> (err: error) {\n    err = loop carry err2 = err {\n        value = match ok {\n            true => {\n                _, e = visa.open(r, err: err2)\n                yield e\n            }\n            false => yield err2\n        }\n        next err2 = value\n        until ?\n    }\n}\n\nlayout {\n    wire err2 -> e via (24, 40)\n}\n",
    );
}

/// Spec R-3 and 11: the `e1` of the first arm hides the error that enters, so `e1 -> e3`, into the node that reads it, stays, and so does
/// `e1 -> h.e1`, into the structure that reads it. `e1 -> e2`, to the `yield` of the other arm, starts at the error that enters: it names
/// the carry.
#[test]
fn a_route_from_a_value_that_hides_the_error_that_enters_keeps_its_name() {
    let judge = typed(&["e1", "e2", "e3"].map(|name| (name, TypeKind::Error)));
    let program = |lines: &str, entries: &str| {
        format!(
            "use visa\n\nfn f(r: string, ok: bool) -> (err: error) {{\n    s, e1 = visa.open(r)\n{lines}    err = e2\n}}\n\nlayout {{\n{entries}}}\n"
        )
    };
    gives_with(
        &judge,
        &program(
            "    e2 = match ok {\n        true => {\n            t, e1 = visa.open(r)\n            e3 = visa.close(t, err: e1)\n            h = match ok {\n                true => yield e1\n                false => yield e3\n            }\n            yield h\n        }\n        false => yield e1\n    }\n",
            "    wire e1 -> e2 via (100, 150)\n    wire e1 -> e3 via (24, 40)\n    wire e1 -> h.e1 via (24, 72)\n",
        ),
        surround(StructureKind::Loop, &["e2"]),
        &program(
            "    e2 = loop carry err2 = e1 {\n        e2_2 = match ok {\n            true => {\n                t, e1 = visa.open(r)\n                e3 = visa.close(t, err: e1)\n                h = match ok {\n                    true => yield e1\n                    false => yield e3\n                }\n                yield h\n            }\n            false => yield err2\n        }\n        next err2 = e2_2\n        until ?\n    }\n",
            "    wire e1 -> e3 via (24, 40)\n    wire e1 -> h.e1 via (24, 72)\n    wire err2 -> e2_2 via (100, 150)\n",
        ),
    );
}

/// Spec 11: `z = e1` gives the wire of the error a second name. In a loop, that line reads the carry, and so the wire into `e3` is no more
/// one of `e1`: the command does not follow it by its new name, and the entry goes, rather than name no wire (`LC5006`).
#[test]
fn a_route_from_the_error_to_what_reads_its_second_name_goes() {
    let kinds = ["e1", "e2", "e3", "z"].map(|name| (name, TypeKind::Error));
    gives_with(
        &typed(&kinds),
        "use visa\n\nfn f(r: string, ok: bool) -> (err: error) {\n    s, e1 = visa.open(r)\n    e2 = match ok {\n        true => {\n            z = e1\n            e3 = visa.close(s, err: z)\n            yield e3\n        }\n        false => yield e1\n    }\n    err = e2\n}\n\nlayout {\n    node e2 at (240, 80)\n    wire e1 -> e3 via (24, 40)\n}\n",
        surround(StructureKind::Loop, &["e2"]),
        "use visa\n\nfn f(r: string, ok: bool) -> (err: error) {\n    s, e1 = visa.open(r)\n    e2 = loop carry err2 = e1 {\n        e2_2 = match ok {\n            true => {\n                z = err2\n                e3 = visa.close(s, err: z)\n                yield e3\n            }\n            false => yield err2\n        }\n        next err2 = e2_2\n        until ?\n    }\n    err = e2\n}\n\nlayout {\n    node e2 at (240, 80)\n    node e2_2 at (0, 0)\n}\n",
    );
}

/// Commands.md 9.6 and spec 11: with `z = e1`, a node can read the error by one name and wait for it by the other. In a loop `z` is the
/// carry, and `after: e1` still waits for `e1`. `e1 -> e3.after`, and `e1 -> #h.e1` to the node that waits in the arm of `#h`, stay;
/// `e1 -> e3.err` and `e1 -> #h`, the selector, which are read as `z`, go. `c` reads the carry, and waits for it as `z`: its
/// entry names the carry. `d -> t` goes: `t` waits for `e1`, and `d = e1`, in the other arm, is the carry.
#[test]
fn a_route_from_an_error_read_by_one_name_and_waited_for_by_another_is_that_of_its_input() {
    let kinds = ["c", "e1", "e2", "e3", "z"].map(|name| (name, TypeKind::Error));
    gives_with(
        &typed(&kinds),
        "use time\nuse visa\n\nfn f(r: string, ok: bool) -> (err: error) {\n    s, e1 = visa.open(r)\n    e2 = match ok {\n        true => {\n            z = e1\n            c = visa.close(s, err: e1, after: z)\n            e3 = visa.close(s, err: z, after: e1)\n            #h: _ = handle z {\n                ok => {\n                    t, _ = time.now(after: e1)\n                }\n                _(other) => {\n                }\n            }\n            yield e3\n        }\n        false => {\n            d = e1\n            yield d\n        }\n    }\n    err = e2\n}\n\nlayout {\n    node e2 at (240, 80)\n    wire d -> t via (24, 136)\n    wire e1 -> #h via (24, 200)\n    wire e1 -> #h.e1 via (24, 216)\n    wire e1 -> c.after via (24, 40)\n    wire e1 -> e3.after via (24, 120)\n    wire e1 -> e3.err via (24, 104)\n}\n",
        surround(StructureKind::Loop, &["e2"]),
        "use time\nuse visa\n\nfn f(r: string, ok: bool) -> (err: error) {\n    s, e1 = visa.open(r)\n    e2 = loop carry err2 = e1 {\n        e2_2 = match ok {\n            true => {\n                z = err2\n                c = visa.close(s, err: err2, after: z)\n                e3 = visa.close(s, err: z, after: e1)\n                #h: _ = handle z {\n                    ok => {\n                        t, _ = time.now(after: e1)\n                    }\n                    _(other) => {\n                    }\n                }\n                yield e3\n            }\n            false => {\n                d = err2\n                yield d\n            }\n        }\n        next err2 = e2_2\n        until ?\n    }\n    err = e2\n}\n\nlayout {\n    node e2 at (240, 80)\n    node e2_2 at (0, 0)\n    wire e1 -> #h.e1 via (24, 216)\n    wire e1 -> e3.after via (24, 120)\n    wire err2 -> c.after via (24, 40)\n}\n",
    );
}

/// Spec 11: outside, `q = e1` and `z = a` give a wire a second name. The entries by that name, `q -> e3` and `a -> n.z`, would name no wire
/// (`LC5006`, `LC5004`) once `e3` reads the carry, and once `z` has another name inside: they go. Between two nodes surrounded, `a -> b`
/// still names the wire that `b` reads as `z`, and stays. `d -> b` goes: `d = a` is in an arm surrounded, which `b` does not see.
#[test]
fn a_route_inside_by_a_second_name_goes() {
    let kinds = ["e1", "e2", "e3"].map(|name| (name, TypeKind::Error));
    gives_with(
        &typed(&kinds),
        "use visa\n\nfn f(r: string, ok: bool) -> (err: error) {\n    s, e1 = visa.open(r)\n    e2 = match ok {\n        true => {\n            e3 = visa.close(s, err: e1)\n            yield e3\n        }\n        false => yield e1\n    }\n    q = e1\n    err = e2\n}\n\nlayout {\n    node e2 at (240, 80)\n    wire q -> e3 via (24, 40)\n}\n",
        surround(StructureKind::Loop, &["e2"]),
        "use visa\n\nfn f(r: string, ok: bool) -> (err: error) {\n    s, e1 = visa.open(r)\n    e2 = loop carry err2 = e1 {\n        e2_2 = match ok {\n            true => {\n                e3 = visa.close(s, err: err2)\n                yield e3\n            }\n            false => yield err2\n        }\n        next err2 = e2_2\n        until ?\n    }\n    q = e1\n    err = e2\n}\n\nlayout {\n    node e2 at (240, 80)\n    node e2_2 at (0, 0)\n}\n",
    );
    gives_with(
        &typed(&[]),
        "use core\n\nfn f(x: f64, v: [f64], c: bool) -> (y: [f64], p: f64, q: f64) {\n    a = core.abs(x)\n    p = core.abs(a)\n    z = a\n    m = match c {\n        true => {\n            n = for item in v {\n                w = core.add(a, z)\n                collect w\n            }\n            yield n\n        }\n        false => yield v\n    }\n    q = core.abs(z)\n    y = g(m)\n}\n\nlayout {\n    node a at (40, 80)\n    node m at (200, 80)\n    wire a -> n.z via (8, 40)\n}\n",
        with_selector(surround(StructureKind::Match, &["a", "z", "m"]), "?"),
        "use core\n\nfn f(x: f64, v: [f64], c: bool) -> (y: [f64], p: f64, q: f64) {\n    a, z, m = match ? {\n        _ => {\n            a2 = core.abs(x)\n            z2 = a2\n            m2 = match c {\n                true => {\n                    n = for item in v {\n                        w = core.add(a2, z2)\n                        collect w\n                    }\n                    yield n\n                }\n                false => yield v\n            }\n            yield (a2, z2, m2)\n        }\n    }\n    p = core.abs(a)\n    q = core.abs(z)\n    y = g(m)\n}\n\nlayout {\n    node a at (40, 80)\n    node a2 at (0, 0)\n    node m2 at (160, 0)\n}\n",
    );
    gives_with(
        &typed(&[]),
        "use core\n\nfn f(x: f64) -> (p: f64, q: f64) {\n    a = core.abs(x)\n    p = core.abs(a)\n    z = a\n    b = core.abs(z)\n    q = core.abs(b)\n}\n\nlayout {\n    node a at (40, 80)\n    node b at (200, 80)\n    wire a -> b via (120, 96)\n}\n",
        with_selector(surround(StructureKind::Match, &["a", "z", "b"]), "?"),
        "use core\n\nfn f(x: f64) -> (p: f64, q: f64) {\n    a, b = match ? {\n        _ => {\n            a2 = core.abs(x)\n            z = a2\n            b2 = core.abs(z)\n            yield (a2, b2)\n        }\n    }\n    p = core.abs(a)\n    q = core.abs(b)\n}\n\nlayout {\n    node a at (40, 80)\n    node a2 at (0, 0)\n    node b2 at (160, 0)\n    wire a2 -> b2 via (80, 16)\n}\n",
    );
    gives_with(
        &typed(&[]),
        "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {\n    a = core.abs(x)\n    b = core.abs(a)\n    m = match c {\n        true => {\n            d = a\n            e = core.abs(d)\n            yield e\n        }\n        false => yield x\n    }\n    y = core.add(b, m)\n}\n\nlayout {\n    node a at (40, 80)\n    node m at (200, 80)\n    wire d -> b via (24, 40)\n}\n",
        with_selector(surround(StructureKind::Match, &["a", "m"]), "?"),
        "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {\n    a, m = match ? {\n        _ => {\n            a2 = core.abs(x)\n            m2 = match c {\n                true => {\n                    d = a2\n                    e = core.abs(d)\n                    yield e\n                }\n                false => yield x\n            }\n            yield (a2, m2)\n        }\n    }\n    b = core.abs(a)\n    y = core.add(b, m)\n}\n\nlayout {\n    node a at (40, 80)\n    node a2 at (0, 0)\n    node m2 at (160, 0)\n}\n",
    );
}

/// Commands.md 9.6 and spec 11: what a structure reads is judged apart from what its neighbours read, in all its arms. `l` and `o`, on each
/// side of `n`, read the value `a` by its name, `o` in its second arm, and their routes stay; `n` reads it as `b`, of the line `b = a`, and
/// the route of `a -> n` goes. `k -> o` ends at the `yield` of that second arm, which holds `k`: it stays too.
#[test]
fn a_route_to_a_structure_inside_is_not_judged_by_its_neighbours() {
    gives_with(
        &typed(&[]),
        "use core\n\nfn f(x: f64, v: [f64], c: bool) -> (y: [f64]) {\n    m = match c {\n        true => {\n            a = core.abs(x)\n            b = a\n            l = for item in v {\n                collect a\n            }\n            n = for item in v {\n                collect b\n            }\n            o = match c {\n                true => yield v\n                false => {\n                    k = g(a)\n                    yield k\n                }\n            }\n            yield n\n        }\n        false => yield v\n    }\n    y = g(m)\n}\n\nlayout {\n    node m at (200, 80)\n    wire a -> l via (24, 40)\n    wire a -> n via (24, 104)\n    wire a -> o.a via (24, 168)\n    wire k -> o via (96, 24)\n}\n",
        with_selector(surround(StructureKind::Match, &["m"]), "?"),
        "use core\n\nfn f(x: f64, v: [f64], c: bool) -> (y: [f64]) {\n    m = match ? {\n        _ => {\n            m2 = match c {\n                true => {\n                    a = core.abs(x)\n                    b = a\n                    l = for item in v {\n                        collect a\n                    }\n                    n = for item in v {\n                        collect b\n                    }\n                    o = match c {\n                        true => yield v\n                        false => {\n                            k = g(a)\n                            yield k\n                        }\n                    }\n                    yield n\n                }\n                false => yield v\n            }\n            yield m2\n        }\n    }\n    y = g(m)\n}\n\nlayout {\n    node m at (200, 80)\n    node m2 at (0, 0)\n    wire a -> l via (24, 40)\n    wire a -> o.a via (24, 168)\n    wire k -> o via (96, 24)\n}\n",
    );
}

/// Spec 11 and 6.5: the notifier of an arm is an input of its `events`, by its name, `quit -> h.quit`, though no operand reads it. Its
/// route, in the arm of `m`, stays.
#[test]
fn a_route_from_the_notifier_of_an_events_inside_stays() {
    gives_with(
        &typed(&[]),
        "use notifier\n\nfn f(c: bool) -> (y: bool) {\n    quit = notifier.new(initial: false)\n    m = match c {\n        true => {\n            h = events {\n                quit(q) => yield q\n            }\n            yield h\n        }\n        false => yield c\n    }\n    y = m\n}\n\nlayout {\n    node m at (200, 80)\n    wire quit -> h.quit via (24, 40)\n}\n",
        with_selector(surround(StructureKind::Match, &["m"]), "?"),
        "use notifier\n\nfn f(c: bool) -> (y: bool) {\n    quit = notifier.new(initial: false)\n    m = match ? {\n        _ => {\n            m2 = match c {\n                true => {\n                    h = events {\n                        quit(q) => yield q\n                    }\n                    yield h\n                }\n                false => yield c\n            }\n            yield m2\n        }\n    }\n    y = m\n}\n\nlayout {\n    node m at (200, 80)\n    node m2 at (0, 0)\n    wire quit -> h.quit via (24, 40)\n}\n",
    );
}

/// Commands.md 9.6 and spec 11: `wire a -> b`, where two arms have a node `b`, does not say which one its wire reaches. `a` takes another
/// name inside, and the entry goes. The same around nodes of the function and of an arm, and when one of the nodes `b` is outside, where
/// the wire of `a` crosses the edge.
#[test]
fn a_route_to_a_node_of_a_name_of_two_arms_goes() {
    let judge = typed(&[]);
    let before = "    node a at (40, 80)\n    node m at (200, 80)\n    wire a -> b via (8, 40)\n}\n";
    let after = "    node a at (40, 80)\n    node a2 at (0, 0)\n    node m2 at (160, 0)\n}\n";
    let function = |lines: &str, entries: &str| {
        format!(
            "use core\n\nfn f(x: f64, c: bool) -> (y: f64, z: f64) {{\n{lines}    y = core.abs(m)\n    z = core.abs(a)\n}}\n\nlayout {{\n{entries}"
        )
    };
    gives_with(
        &judge,
        &function(
            "    a = core.abs(x)\n    m = match c {\n        true => {\n            b = core.add(a, 1)\n            yield b\n        }\n        false => {\n            b = core.abs(x)\n            yield b\n        }\n    }\n",
            before,
        ),
        with_selector(surround(StructureKind::Match, &["a", "m"]), "?"),
        &function(
            "    a, m = match ? {\n        _ => {\n            a2 = core.abs(x)\n            m2 = match c {\n                true => {\n                    b = core.add(a2, 1)\n                    yield b\n                }\n                false => {\n                    b = core.abs(x)\n                    yield b\n                }\n            }\n            yield (a2, m2)\n        }\n    }\n",
            after,
        ),
    );
    let arm = |lines: &str, entries: &str| {
        format!(
            "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {{\n    p = match c {{\n        true => {{\n{lines}            z = core.add(a, m)\n            yield z\n        }}\n        false => yield x\n    }}\n    y = core.abs(p)\n}}\n\nlayout {{\n{entries}"
        )
    };
    gives_with(
        &judge,
        &arm(
            "            a = core.abs(x)\n            m = match c {\n                true => {\n                    b = core.add(a, 1)\n                    yield b\n                }\n                false => {\n                    b = core.abs(x)\n                    yield b\n                }\n            }\n",
            before,
        ),
        with_selector(surround(StructureKind::Match, &["a", "m"]), "?"),
        &arm(
            "            a, m = match ? {\n                _ => {\n                    a2 = core.abs(x)\n                    m2 = match c {\n                        true => {\n                            b = core.add(a2, 1)\n                            yield b\n                        }\n                        false => {\n                            b = core.abs(x)\n                            yield b\n                        }\n                    }\n                    yield (a2, m2)\n                }\n            }\n",
            after,
        ),
    );
    gives_with(
        &judge,
        &arm(
            "            a = core.abs(x)\n            b = core.mul(a, 2)\n            m = match c {\n                true => {\n                    b = core.add(x, 1)\n                    yield x\n                }\n                false => yield x\n            }\n",
            before,
        ),
        with_selector(surround(StructureKind::Match, &["a", "m"]), "?"),
        &arm(
            "            a, m = match ? {\n                _ => {\n                    a2 = core.abs(x)\n                    m2 = match c {\n                        true => {\n                            b = core.add(x, 1)\n                            yield x\n                        }\n                        false => yield x\n                    }\n                    yield (a2, m2)\n                }\n            }\n            b = core.mul(a, 2)\n",
            after,
        ),
    );
}

/// Commands.md 9.6 and spec 11: the node `d` of the function and that of an arm have one name, and each entry ends at the one that reads its
/// value. The first is surrounded and gets a label. The wire of `x`, from outside, crosses the edge and loses its route, the one of `a`,
/// surrounded too, keeps it, counted from the corner (40, 80), and the one into the node of the arm stays.
#[test]
fn a_route_to_one_of_two_nodes_goes_with_the_node_surrounded() {
    let judge = Drawn(typed(&[]));
    let program = |lines: &str, around: &str, entries: &str| {
        format!(
            "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {{\n{lines}    m = match c {{\n        true => {{\n            \
             k = core.abs(1.0)\n            d = core.mul(k, 2)\n            yield d\n        }}\n        false => yield x\n    }}\n{around}    \
             y = m\n}}\n\nlayout {{\n{entries}}}\n"
        )
    };
    let around = |lines: &str| format!("    #match_node: _ = match ? {{\n        _ => {{\n{lines}        }}\n    }}\n");
    let stays = "    wire k -> d.a via (24, 40)\n";
    for (lines, nodes, entries, lines_after, entries_after) in [
        (
            "    d = core.add(x, 1)\n",
            &["@6"][..],
            format!("{stays}    wire x -> d.a via (8, 88)\n"),
            "            #d: d = core.add(x, 1)\n",
            format!("    node #d at (0, 0)\n    node #match_node at (40, 80)\n{stays}"),
        ),
        (
            "    a = core.abs(x)\n    d = core.add(a, 1)\n",
            &["a", "@7"],
            format!("    wire a -> d.a via (120, 96)\n{stays}"),
            "            a = core.abs(x)\n            d = core.add(a, 1)\n",
            format!("    node #match_node at (40, 80)\n    node a at (0, 0)\n    wire a -> d.a via (80, 16)\n{stays}"),
        ),
    ] {
        let op = with_selector(surround(StructureKind::Match, nodes), "?");
        gives_with(&judge, &program(lines, "", &entries), op, &program("", &around(lines_after), &entries_after));
    }
}

/// Spec 11: an input of a structure bears the name of the value that crosses its edge, `n.a`, and so the name that the value takes
/// inside, also when a line of another arm, `n = v`, has the name of the structure. `a -> n` is the part inside, to the `collect`, or
/// to the `yield` of a `match`. The input of a carry bears the name of the carry, `a` in `carry a = a`, which stays.
#[test]
fn a_route_into_a_structure_inside_names_its_input_by_the_name_inside() {
    gives_with(
        &typed(&[]),
        "use core\n\nfn f(x: f64, v: [f64], c: bool) -> (y: [f64], z: f64) {\n    a = core.abs(x)\n    m = match c {\n        true => {\n            n = for item in v {\n                collect a\n            }\n            yield n\n        }\n        false => {\n            n = v\n            yield n\n        }\n    }\n    y = g(m)\n    z = core.abs(a)\n}\n\nlayout {\n    node a at (40, 80)\n    node m at (200, 80)\n    wire a -> n via (24, 60)\n    wire a -> n.a via (8, 40)\n}\n",
        with_selector(surround(StructureKind::Match, &["a", "m"]), "?"),
        "use core\n\nfn f(x: f64, v: [f64], c: bool) -> (y: [f64], z: f64) {\n    a, m = match ? {\n        _ => {\n            a2 = core.abs(x)\n            m2 = match c {\n                true => {\n                    n = for item in v {\n                        collect a2\n                    }\n                    yield n\n                }\n                false => {\n                    n = v\n                    yield n\n                }\n            }\n            yield (a2, m2)\n        }\n    }\n    y = g(m)\n    z = core.abs(a)\n}\n\nlayout {\n    node a at (40, 80)\n    node a2 at (0, 0)\n    node m2 at (160, 0)\n    wire a2 -> n via (24, 60)\n    wire a2 -> n.a2 via (8, 40)\n}\n",
    );
    gives_with(
        &typed(&[]),
        "use core\n\nfn f(x: f64, c: bool) -> (y: f64, z: f64) {\n    a = core.abs(x)\n    m = match c {\n        true => {\n            n = loop carry a = a {\n                b = core.add(a, 1)\n                next a = b\n                until true\n            }\n            yield n\n        }\n        false => yield x\n    }\n    y = core.abs(m)\n    z = core.abs(a)\n}\n\nlayout {\n    node a at (40, 80)\n    node m at (200, 80)\n    wire a -> n.a via (8, 40)\n}\n",
        with_selector(surround(StructureKind::Match, &["a", "m"]), "?"),
        "use core\n\nfn f(x: f64, c: bool) -> (y: f64, z: f64) {\n    a, m = match ? {\n        _ => {\n            a2 = core.abs(x)\n            m2 = match c {\n                true => {\n                    n = loop carry a = a2 {\n                        b = core.add(a, 1)\n                        next a = b\n                        until true\n                    }\n                    yield n\n                }\n                false => yield x\n            }\n            yield (a2, m2)\n        }\n    }\n    y = core.abs(m)\n    z = core.abs(a)\n}\n\nlayout {\n    node a at (40, 80)\n    node a2 at (0, 0)\n    node m2 at (160, 0)\n    wire a2 -> n.a via (8, 40)\n}\n",
    );
    gives_with(
        &typed(&[]),
        "use core\n\nfn f(x: f64, c: bool) -> (y: f64, z: f64) {\n    a = core.abs(x)\n    m = match c {\n        true => {\n            n = match c {\n                true => yield a\n                false => yield x\n            }\n            yield n\n        }\n        false => yield x\n    }\n    y = core.abs(m)\n    z = core.abs(a)\n}\n\nlayout {\n    node a at (40, 80)\n    node m at (200, 80)\n    wire a -> n via (24, 60)\n    wire a -> n.a via (8, 40)\n}\n",
        with_selector(surround(StructureKind::Match, &["a", "m"]), "?"),
        "use core\n\nfn f(x: f64, c: bool) -> (y: f64, z: f64) {\n    a, m = match ? {\n        _ => {\n            a2 = core.abs(x)\n            m2 = match c {\n                true => {\n                    n = match c {\n                        true => yield a2\n                        false => yield x\n                    }\n                    yield n\n                }\n                false => yield x\n            }\n            yield (a2, m2)\n        }\n    }\n    y = core.abs(m)\n    z = core.abs(a)\n}\n\nlayout {\n    node a at (40, 80)\n    node a2 at (0, 0)\n    node m2 at (160, 0)\n    wire a2 -> n via (24, 60)\n    wire a2 -> n.a2 via (8, 40)\n}\n",
    );
}

/// [`Typed`], which records the calls that it is asked for.
struct AskedOfTyped(Typed, RefCell<Vec<String>>);

impl Judge for AskedOfTyped {
    fn callable(&self, file: &str, call: &str) -> Lookup {
        self.1.borrow_mut().push(call.to_owned());
        self.0.callable(file, call)
    }
    fn errors(&self, file: &str, text: &str) -> Vec<Diagnostic> {
        self.0.errors(file, text)
    }
    fn value_type(&self, file: &str, text: &str, line: u32, name: &str) -> ValueType {
        self.0.value_type(file, text, line, name)
    }
}

/// A callee that the check does not know can cost a check of the project: the command asks for `visa.close`, which reads what it
/// renames, and not for `g`, a call outside that reads nothing of the nodes, though it rewrites two entries.
#[test]
fn a_call_outside_that_reads_nothing_of_the_nodes_surrounded_is_not_asked_for() {
    let kinds = ["e1", "e2", "e3"].map(|name| (name, TypeKind::Error));
    let judge = AskedOfTyped(typed(&kinds), RefCell::default());
    let before = "use visa\n\nfn f(r: string, x: f64, ok: bool) -> (w: f64, err: error) {\n    s, e1 = visa.open(r)\n    e2 = match ok {\n        true => {\n            e3 = visa.close(s, err: e1)\n            yield e3\n        }\n        false => yield e1\n    }\n    w = g(x)\n    err = e2\n}\n\nlayout {\n    node e2 at (240, 80)\n    wire e1 -> e2 via (100, 150)\n    wire e1 -> e3 via (24, 40)\n}\n";
    let edited = run_with(&judge, before, surround(StructureKind::Loop, &["e2"])).unwrap_or_else(|error| panic!("{error:?}"));
    let after = edited.texts.get(FILE).map(String::as_str).unwrap_or_default();
    assert!(after.contains("    wire err2 -> e2_2 via (100, 150)\n    wire err2 -> e3 via (24, 40)\n"), "{after}");
    let asked = judge.1.into_inner();
    assert!(asked.contains(&"visa.close".to_owned()) && !asked.contains(&"g".to_owned()), "{asked:?}");
}

/// Spec 11: from inside a loop, a wire to its `next` or its `until` ends at the loop, `next s` at its input `s`, and its points are in
/// the frame of the loop: they stay. `stop -> n` is the part inside, from the notch to `until`, and `stop -> n.stop` the part outside,
/// counted from the corner (40, 80) as the wires to the first values of the carries are.
#[test]
fn a_route_to_a_part_of_a_loop_surrounded_stays_in_the_frame_of_the_loop() {
    let function = |lines: &str, entries: &str| {
        format!("use core\n\nfn f(x: f64) -> (y: f64) {{\n{lines}    y = core.add(n, u)\n}}\n\nlayout {{\n{entries}}}\n")
    };
    let n = "    n, u = loop carry r = k, carry s = k {\n        t = core.add(r, s)\n        #inc: next r = core.abs(t)\n        next s = t\n        until stop\n    }\n";
    let n2 = "            n2, u2 = loop carry r = k, carry s = k {\n                t = core.add(r, s)\n                #inc: next r = core.abs(t)\n                next s = t\n                until stop\n            }\n";
    let before = function(
        &format!("    k = core.abs(x)\n    stop = core.lt(k, 1)\n{n}"),
        "    node k at (40, 80)\n    node n at (280, 80)\n    node stop at (160, 120)\n    node t at (64, 24)\n    wire #inc -> n.r via (200, 40)\n    wire k -> n.r via (240, 100)\n    wire k -> n.s via (240, 116)\n    wire stop -> n via (16, 160)\n    wire stop -> n.stop via (260, 130)\n    wire t -> n.s via (180, 72)\n",
    );
    let all = function(
        &format!(
            "    n, u = match ? {{\n        _ => {{\n            k = core.abs(x)\n            stop = core.lt(k, 1)\n{n2}            yield (n2, u2)\n        }}\n    }}\n"
        ),
        "    node k at (0, 0)\n    node n at (40, 80)\n    node n2 at (240, 0)\n    node stop at (120, 40)\n    node t at (64, 24)\n    wire #inc -> n2.r via (200, 40)\n    wire k -> n2.r via (200, 20)\n    wire k -> n2.s via (200, 36)\n    wire stop -> n2 via (16, 160)\n    wire stop -> n2.stop via (220, 50)\n    wire t -> n2.s via (180, 72)\n",
    );
    gives_with(&typed(&[]), &before, with_selector(surround(StructureKind::Match, &["k", "n", "stop"]), "?"), &all);
}

/// Spec 6 (R-3) and 11: a value or a node of an arm that has the name of one renamed inside is another one, so the entries of its wires
/// keep the name `a` or `b`, in the frame of the arm, also when `m` stays outside. `x -> b` goes when both nodes `b` are
/// surrounded. A wire outside, `a -> z`, stays when the nodes surrounded hold another `a`.
#[test]
fn a_route_from_a_value_that_shares_a_name_renamed_keeps_the_name() {
    let judge = typed(&[]);
    let m = "    m = match c {\n        true => {\n            a = core.add(x, 1)\n            b = core.abs(a)\n            yield b\n        }\n        false => yield x\n    }\n";
    let m2 = "            m2 = match c {\n                true => {\n                    a = core.add(x, 1)\n                    b = core.abs(a)\n                    yield b\n                }\n                false => yield x\n            }\n";
    let function = |lines: &str, read: &str, entries: &str| {
        format!(
            "use core\n\nfn f(x: f64, c: bool) -> (y: f64, z: f64) {{\n{lines}    y = core.abs(m)\n    z = core.abs({read})\n}}\n\nlayout {{\n{entries}}}\n"
        )
    };
    for (before, nodes, after) in [
        (
            function(&format!("    a = core.abs(x)\n{m}"), "a", "    node b at (120, 24)\n    node m at (200, 80)\n    wire a -> b via (80, 48)\n"),
            &["@6", "m"][..],
            function(
                &format!(
                    "    #a: a, m = match ? {{\n        _ => {{\n            a2 = core.abs(x)\n{m2}            yield (a2, m2)\n        }}\n    }}\n"
                ),
                "a",
                "    node #a at (200, 80)\n    node b at (120, 24)\n    node m2 at (0, 0)\n    wire a -> b via (80, 48)\n",
            ),
        ),
        (
            function(
                &format!("    #k: b = core.abs(x)\n{m}"),
                "b",
                "    node #k at (40, 80)\n    node b at (120, 24)\n    node m at (200, 80)\n    wire a -> b via (80, 48)\n    wire b -> m via (160, 32)\n",
            ),
            &["#k", "m"],
            function(
                &format!(
                    "    #b: b, m = match ? {{\n        _ => {{\n            #k: b2 = core.abs(x)\n{m2}            yield (b2, m2)\n        }}\n    }}\n"
                ),
                "b",
                "    node #b at (40, 80)\n    node #k at (0, 0)\n    node b at (120, 24)\n    node m2 at (160, 0)\n    wire a -> b via (80, 48)\n    wire b -> m2 via (160, 32)\n",
            ),
        ),
        (
            function(
                &format!("    #k: b = core.abs(x)\n{m}"),
                "b",
                "    node #k at (40, 80)\n    node b at (120, 24)\n    node m at (200, 80)\n    wire a -> b via (80, 48)\n    wire b -> m via (160, 32)\n",
            ),
            &["#k"],
            function(
                &format!("    #b: b = match ? {{\n        _ => {{\n            #k: b2 = core.abs(x)\n            yield b2\n        }}\n    }}\n{m}"),
                "b",
                "    node #b at (40, 80)\n    node #k at (0, 0)\n    node b at (120, 24)\n    node m at (200, 80)\n    wire a -> b via (80, 48)\n    wire b -> m via (160, 32)\n",
            ),
        ),
        (
            function(&format!("    b = core.abs(x)\n{m}"), "b", "    node m at (200, 80)\n    wire x -> b via (24, 96)\n"),
            &["@6", "m"],
            function(
                &format!(
                    "    #b: b, m = match ? {{\n        _ => {{\n            b2 = core.abs(x)\n{m2}            yield (b2, m2)\n        }}\n    }}\n"
                ),
                "b",
                "    node #b at (200, 80)\n    node m2 at (0, 0)\n",
            ),
        ),
        (
            function(&format!("    a = core.abs(x)\n{m}"), "a", "    node m at (200, 80)\n    wire a -> z via (300, 200)\n"),
            &["m"],
            function(
                &format!("    a = core.abs(x)\n    m = match ? {{\n        _ => {{\n{m2}            yield m2\n        }}\n    }}\n"),
                "a",
                "    node m at (200, 80)\n    node m2 at (0, 0)\n    wire a -> z via (300, 200)\n",
            ),
        ),
    ] {
        gives_with(&judge, &before, with_selector(surround(StructureKind::Match, nodes), "?"), &after);
    }
}

/// `line` before a `match` where the line `d = x` of an arm gives a wire a second name, and the other arm yields `read`.
pub(super) fn beside_a_second_name(line: &str, read: &str, entries: &str) -> String {
    format!(
        "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {{\n{line}    m = match c {{\n        true => {{\n            d = x\n            \
         yield d\n        }}\n        false => yield {read}\n    }}\n    y = m\n}}\n\nlayout {{\n{entries}}}\n"
    )
}

/// [`beside_a_second_name`] with `a` on line 6 and `d`, which reads it, on line 7, and an entry for each of them and for their wire.
pub(super) fn two_beside_a_second_name(read: &str) -> String {
    beside_a_second_name(
        "    a = core.abs(x)\n    d = core.add(a, 1)\n",
        read,
        "    node a at (40, 80)\n    node d at (160, 80) view compact\n    wire a -> d.a via (120, 96)\n",
    )
}

/// The frame of the `for` on line 11 has a size. The line `ys = v` of an arm gives a wire the name of that `for`.
pub(super) const SIZED: &str = "fn f(v: [f64], c: bool) -> (y: [f64]) {\n    m = match c {\n        true => {\n            ys = v\n            yield ys\n        }\n        false => yield v\n    }\n    ys = for item in [1.0, 2.0] {\n        collect item\n    }\n    y = m\n}\n\nlayout {\n    frame ys size (320, 200)\n    node ys at (40, 80)\n}\n";

/// `line`, on line 8, gives `y` in an arm. The line `y = m` gives the output of that name, where `wire m -> y` ends (spec 11).
fn beside_an_output(line: &str, entries: &str) -> String {
    format!(
        "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {{\n    m = match c {{\n        true => {{\n{line}            yield y\n        \
         }}\n        false => yield x\n    }}\n    y = m\n}}\n\nlayout {{\n{entries}    wire m -> y via (200, 40)\n}}\n"
    )
}

/// [`beside_an_output`] with a node, its entry and that of the wire into it.
pub(super) fn node_beside_an_output() -> String {
    beside_an_output("            y = core.abs(x)\n", "    node y at (16, 24) view compact\n    wire x -> y via (8, 32)\n")
}

/// `text`, where the wire that ends at the output `y` has its entry by the second name that `z = m` gives it (spec 11).
pub(super) fn by_a_second_name(text: &str) -> String {
    text.replace("    y = m\n", "    z = m\n    y = m\n").replace("    wire m -> y via (200, 40)\n", "    wire z -> y via (300, 40)\n")
}

/// The line `NODE = core.abs(k)`, with `node` for `NODE`, on line 10 in an arm, reads by the name `k` the value that `y = m` gives to
/// the output `y` (spec 11): `wire k -> y` ends at the node `y` and `wire m -> y` at the output.
pub(super) fn node_that_reads_beside_an_output(node: &str) -> String {
    reads_beside_an_output(&format!("            {node} = core.abs(k)\n"), "    node y at (16, 24) view compact\n    wire k -> y via (8, 32)\n")
}

/// `line`, on line 10, gives `y` in an arm that binds `k = m`, beside the line `y = m` of the output.
fn reads_beside_an_output(line: &str, entries: &str) -> String {
    format!(
        "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {{\n    m = core.abs(x)\n    n = match c {{\n        true => {{\n            k = m\n{line}            \
         yield y\n        }}\n        false => yield x\n    }}\n    y = m\n}}\n\nlayout {{\n{entries}    wire m -> y via (200, 40)\n}}\n"
    )
}

/// `line`, on line 10, gives `y` in an arm and reads `z`, a second name of the value that `y = m` gives to the output `y`.
pub(super) fn reads_the_value_of_an_output(line: &str, entries: &str) -> String {
    format!(
        "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {{\n    m = core.abs(x)\n    z = m\n    n = match c {{\n        true => {{\n{line}            \
         yield y\n        }}\n        false => yield x\n    }}\n    y = m\n}}\n\nlayout {{\n{entries}}}\n"
    )
}

/// Commands.md 9.6: a node surrounded, whose name `d = x` has too, gives that name to the structure, or keeps it where nothing
/// outside reads it. The structure in the first case, the node in the second, gets a label for that name. The structure and the
/// node have one entry each (`LC5007`), and the wire that crosses the edge loses its route.
#[test]
fn a_node_surrounded_beside_a_line_of_its_name_has_one_entry() {
    let judge = Drawn(typed(&[]));
    let node = "    d = core.add(x, 1)\n";
    let before = "    node d at (40, 80)\n    wire x -> d.a via (8, 88)\n";
    let op = || with_selector(surround(StructureKind::Match, &["@6"]), "?");
    let read = "    #d: d = match ? {\n        _ => {\n            d2 = core.add(x, 1)\n            yield d2\n        }\n    }\n";
    gives_with(
        &judge,
        &beside_a_second_name(node, "d", before),
        op(),
        &beside_a_second_name(read, "d", "    node #d at (40, 80)\n    node d2 at (0, 0)\n"),
    );
    let unread = "    #match_node: _ = match ? {\n        _ => {\n            #d: d = core.add(x, 1)\n        }\n    }\n    y = m\n";
    let after = beside_a_second_name("", "x", "    node #d at (0, 0)\n    node #match_node at (40, 80)\n").replace("    y = m\n", unread);
    gives_with(&judge, &beside_a_second_name(node, "x", before), op(), &after);
}

/// Commands.md 9.6 and spec 11: beside a line that only gives a wire the name of a node, or that has a label, the entries of that
/// name are those of the node. Surrounded, the node keeps its view, the size of its frame and the wire from the other node, counted
/// from the corner (40, 80), under its new name or label. The wire to the output `y` stays as it is, and the one into the node `y`,
/// which crosses the edge, loses its route.
#[test]
fn a_node_surrounded_beside_a_line_of_its_name_keeps_its_entries() {
    let judge = typed(&[]);
    let read = beside_a_second_name(
        "    #d: d = match ? {\n        _ => {\n            a = core.abs(x)\n            d2 = core.add(a, 1)\n            yield d2\n        }\n    }\n",
        "d",
        "    node #d at (40, 80)\n    node a at (0, 0)\n    node d2 at (120, 0) view compact\n    wire a -> d2.a via (80, 16)\n",
    );
    let unread = beside_a_second_name(
        "",
        "x",
        "    node #d at (120, 0) view compact\n    node #match_node at (40, 80)\n    node a at (0, 0)\n    wire a -> #d.a via (80, 16)\n",
    )
    .replace(
        "    y = m\n",
        "    #match_node: _ = match ? {\n        _ => {\n            a = core.abs(x)\n            #d: d = core.add(a, 1)\n        }\n    }\n    y = m\n",
    );
    // Another node of the name, which its label alone designates: the structure takes the next label.
    let labelled = |text: &str| text.replace("            d = x\n", "            #d: d = core.abs(x)\n");
    let sized = "fn f(v: [f64], c: bool) -> (y: [f64]) {\n    m = match c {\n        true => {\n            ys = v\n            yield ys\n        }\n        false => yield v\n    }\n    #match_node: _ = match ? {\n        _ => {\n            #ys: ys = for item in [1.0, 2.0] {\n                collect item\n            }\n        }\n    }\n    y = m\n}\n\nlayout {\n    frame #ys size (320, 200)\n    node #match_node at (40, 80)\n    node #ys at (0, 0)\n}\n";
    let in_the_arm = beside_an_output(
        "            #y: y = match ? {\n                _ => {\n                    y2 = core.abs(x)\n                    yield y2\n                }\n            }\n",
        "    node #y at (16, 24)\n    node y2 at (0, 0) view compact\n",
    );
    for (before, nodes, after) in [
        (two_beside_a_second_name("d"), &["a", "@7"][..], read.clone()),
        (two_beside_a_second_name("x"), &["a", "@7"], unread),
        (labelled(&two_beside_a_second_name("d")), &["a", "@7"], labelled(&read.replace("#d", "#d2"))),
        (SIZED.to_owned(), &["@11"], sized.to_owned()),
        (node_beside_an_output(), &["@8"], in_the_arm),
    ] {
        gives_with(&judge, &before, with_selector(surround(StructureKind::Match, nodes), "?"), &after);
    }
}

/// Spec 11: `z = m` gives the wire of `m` a second name, and `y = m` takes that wire to the output, so `wire z -> y` ends there. The
/// node `y` of an arm, surrounded or extracted, leaves that entry where it is.
#[test]
fn a_node_that_goes_leaves_the_wire_to_the_output_of_its_name() {
    let judge = Drawn(typed(&[("x", TypeKind::Other), ("y", TypeKind::Other)]));
    let before = by_a_second_name(&node_beside_an_output());
    let surrounded = beside_an_output(
        "            #y: y = match ? {\n                _ => {\n                    y2 = core.abs(x)\n                    yield y2\n                }\n            }\n",
        "    node #y at (16, 24)\n    node y2 at (0, 0) view compact\n",
    );
    gives_with(&judge, &before, with_selector(surround(StructureKind::Match, &["@8"]), "?"), &by_a_second_name(&surrounded));
    let edited = extracted(&judge, &before, &["@8"], "take", "take.lcf");
    let called = beside_an_output("            #y: y = take(x)\n", "    node #y at (16, 24)\n");
    assert_eq!(edited.texts.get(FILE), Some(&text(&by_a_second_name(&called))));
}

/// Spec 11: `wire k -> y` ends at the node `y` of the arm, a call or an array that reads `k`, though the value goes to the output `y` too,
/// as `m`. The node surrounded or extracted, that wire crosses the edge and loses its route (commands.md 9.6 and 9.8); the wire to the
/// output keeps its own.
#[test]
fn a_node_that_goes_takes_the_wire_that_it_reads_by_a_second_name() {
    let judge = Drawn(typed(&[("k", TypeKind::Other), ("y", TypeKind::Other)]));
    for node in ["core.abs(k)", "[k, 1.0]"] {
        let before =
            reads_beside_an_output(&format!("            y = {node}\n"), "    node y at (16, 24) view compact\n    wire k -> y via (8, 32)\n");
        let surrounded = reads_beside_an_output(
            &format!(
                "            #y: y = match ? {{\n                _ => {{\n                    y2 = {node}\n                    yield y2\n                \
                 }}\n            }}\n"
            ),
            "    node #y at (16, 24)\n    node y2 at (0, 0) view compact\n",
        );
        gives_with(&judge, &before, with_selector(surround(StructureKind::Match, &["@10"]), "?"), &surrounded);
        let edited = extracted(&judge, &before, &["@10"], "take", "take.lcf");
        let called = reads_beside_an_output("            #y: y = take(k)\n", "    node #y at (16, 24)\n");
        assert_eq!(edited.texts.get(FILE), Some(&text(&called)), "{node}");
    }
}

/// Spec 11: `wire z -> y.x` names the wire into the node `y` by its input, so `wire z -> y` is that of the output. The node surrounded or
/// extracted, the first goes and the second stays.
#[test]
fn a_node_that_goes_takes_only_the_entry_that_names_its_input() {
    let judge = Drawn(typed(&[("y", TypeKind::Other), ("z", TypeKind::Other)]));
    let node = "    node y at (16, 24) view compact\n    wire z -> y via (16, 16)\n    wire z -> y.x via (8, 8)\n";
    let before = reads_the_value_of_an_output("            y = core.neg(z)\n", node);
    let surrounded = reads_the_value_of_an_output(
        "            #y: y = match ? {\n                _ => {\n                    y2 = core.neg(z)\n                    yield y2\n                }\n            }\n",
        "    node #y at (16, 24)\n    node y2 at (0, 0) view compact\n    wire z -> y via (16, 16)\n",
    );
    gives_with(&judge, &before, with_selector(surround(StructureKind::Match, &["@10"]), "?"), &surrounded);
    let edited = extracted(&judge, &before, &["@10"], "take", "take.lcf");
    let called = reads_the_value_of_an_output("            #y: y = take(z)\n", "    node #y at (16, 24)\n    wire z -> y via (16, 16)\n");
    assert_eq!(edited.texts.get(FILE), Some(&text(&called)));
}

/// Spec 11: `wire k -> y.1` ends at the array of the arm, which reads the value at place 1, and `wire m -> y.0` at the array of the output, which
/// reads it at place 0. The array of the arm surrounded or extracted, the first wire crosses the edge and its route goes (commands.md 9.6 and
/// 9.8), and that of the second stays.
#[test]
fn an_array_that_goes_takes_the_entry_of_its_own_element() {
    let judge = Drawn(typed(&[("k", TypeKind::Other), ("y", TypeKind::Other)]));
    let before = "use core\n\nfn f(x: f64, c: bool) -> (y: [f64], z: f64) {\n    m = core.abs(x)\n    n = match c {\n        true => {\n            k = m\n            y = [1.0, k]\n            yield 1.0\n        }\n        false => yield 2.0\n    }\n    y = [m, 2.0]\n    z = n\n}\n\nlayout {\n    wire k -> y.1 via (16, 16)\n    wire m -> y.0 via (200, 40)\n}\n";
    let surrounded =
        run_with(&judge, before, with_selector(surround(StructureKind::Match, &["@10"]), "?")).unwrap_or_else(|error| panic!("{error:?}"));
    for edited in [surrounded, extracted(&judge, before, &["@10"], "take", "take.lcf")] {
        let after = edited.texts.get(FILE).map(String::as_str).unwrap_or_default();
        let routes: Vec<&str> = after.lines().filter(|line| line.starts_with("    wire ")).collect();
        assert_eq!(routes, ["    wire m -> y.0 via (200, 40)"], "{after}");
    }
}

/// Commands.md 9.6 and spec 11: `wire y -> y` goes from the node `y` to the output that it gives, and `wire m -> y` beside `y = m` to that output
/// too. The line that gives the output surrounded, that wire crosses the edge, and the route goes. The route between `m` and an array, a node
/// in the structure (spec 5.1), stays with both, and names the array by its name there.
#[test]
fn the_route_to_an_output_goes_when_the_line_that_gives_it_is_surrounded() {
    let program = |y: &str, lines: &str, entries: &str| {
        let layout = if entries.is_empty() { String::new() } else { format!("\nlayout {{\n{entries}}}\n") };
        format!("use core\n\nfn f(x: f64) -> (y: {y}) {{\n    m = core.add(x, 1)\n{lines}}}\n{layout}")
    };
    gives_with(
        &typed(&[]),
        &program("f64", "    y = core.abs(m)\n", "    wire m -> y via (120, 40)\n    wire y -> y via (300, 40)\n"),
        with_selector(surround(StructureKind::Match, &["y"]), "?"),
        &program("f64", "    y = match ? {\n        _ => {\n            abs = core.abs(m)\n            yield abs\n        }\n    }\n", ""),
    );
    for (y, line, entry, nodes, kept) in [
        ("f64", "    y = m\n", "    wire m -> y via (120, 40)\n", &["m", "y"][..], 0),
        ("f64", "    y = m\n", "    wire m -> y via (120, 40)\n", &["y"], 0),
        // A node of a loop has the name of the output.
        (
            "f64",
            "    n = for i in [1.0] {\n        y = core.abs(i)\n        collect y\n    }\n    y = m\n",
            "    wire m -> y via (120, 40)\n",
            &["@11"],
            0,
        ),
        ("[f64]", "    y = [m, 1.0]\n", "    wire m -> y.0 via (120, 40)\n", &["m", "y"], 1),
    ] {
        let edited = run_with(&typed(&[]), &program(y, line, entry), with_selector(surround(StructureKind::Match, nodes), "?"));
        let edited = edited.unwrap_or_else(|error| panic!("{error:?}"));
        let after = edited.texts.get(FILE).map(String::as_str).unwrap_or_default();
        let routes: Vec<&str> = after.lines().filter(|line| line.starts_with("    wire ")).collect();
        let is_right = |route: &&str| route.starts_with("    wire m -> ") && route.ends_with(".0 via (120, 40)") && !route.contains("-> y.0");
        assert!(routes.len() == kept && routes.iter().all(is_right), "{after}");
    }
}

/// Commands.md 9.6: `k = m` surrounded, `k` comes out of the structure and `w`, of `w = k`, is a name of its wire, no longer of that of `m`.
/// The route of a wire that its entry names by the other one of the two goes, to an output, to an element of one and to a node; that of an
/// entry whose name and end stay on one wire stays (spec 11).
#[test]
fn a_route_goes_when_the_line_between_two_names_of_its_wire_is_surrounded() {
    let single = "    n = core.abs(m)\n    q = core.abs(w)\n    z = w\n    y = m\n";
    let array = "    z = w\n    y = [m, 1.0]\n";
    for (ty, lines, entry, stays) in [
        ("f64", single, "w -> y", false),
        ("f64", single, "m -> y", true),
        ("f64", single, "m -> z", false),
        ("f64", single, "w -> z", true),
        ("f64", single, "w -> n", false),
        ("f64", single, "m -> n", true),
        ("f64", single, "m -> q.x", false),
        ("f64", single, "w -> q.x", true),
        ("[f64]", array, "w -> y.0", false),
        ("[f64]", array, "m -> y.0", true),
    ] {
        let before = format!(
            "use core\n\nfn f(x: f64) -> (y: {ty}, z: f64) {{\n    m = core.abs(x)\n    k = m\n    w = k\n{lines}}}\n\nlayout {{\n    wire {entry} via (120, 40)\n}}\n"
        );
        let edited = run_with(&typed(&[("k", TypeKind::Other)]), &before, with_selector(surround(StructureKind::Match, &["k"]), "?"));
        let edited = edited.unwrap_or_else(|error| panic!("{entry}: {error:?}"));
        let after = edited.texts.get(FILE).map(String::as_str).unwrap_or_default();
        let routes: Vec<&str> = after.lines().filter(|line| line.starts_with("    wire ")).collect();
        let expected: Vec<String> = stays.then(|| format!("    wire {entry} via (120, 40)")).into_iter().collect();
        assert_eq!(routes, expected, "{entry}: {after}");
    }
}

/// The judge of the table, which records each callee that it is asked about.
struct Asked(RefCell<Vec<String>>);

impl Judge for Asked {
    fn callable(&self, file: &str, call: &str) -> Lookup {
        self.0.borrow_mut().push(call.to_owned());
        Table.callable(file, call)
    }
    fn errors(&self, file: &str, text: &str) -> Vec<Diagnostic> {
        Table.errors(file, text)
    }
}

/// A callee that the judge does not know can cost a check of the project. Each arm has a node `y` with such a callee of its own, and
/// `wire z -> y` ends at a node that reads `z`. A label asks about none of these callees when the argument can only be a value: a plain
/// name, or an array of two elements. A node surrounded asks about none of another arm: not when it takes the entry, and not when it does
/// not, though `[z]` in the others can be a unit.
#[test]
fn a_command_on_a_node_asks_about_no_callee_of_another_arm() {
    let program = |first: &str, others: &str| {
        let arm = |pattern: &str, at: usize, read: &str| {
            format!("        {pattern} => {{\n            y = lib.f{at}({read})\n            yield y\n        }}\n")
        };
        let arms = [arm("0", 0, first), arm("1", 1, others), arm("_", 2, others)].concat();
        format!(
            "use core\nuse lib\n\nfn f(x: f64, s: i32) -> (y: f64) {{\n    m = core.abs(x)\n    z = m\n    n = match s {{\n{arms}    }}\n    y = m\n}}\n\n\
             layout {{\n    wire z -> y via (8, 8)\n}}\n"
        )
    };
    let asked = |before: &str, op: Op| {
        let judge = Asked(RefCell::default());
        run_with(&judge, before, op).unwrap_or_else(|error| panic!("{error:?}"));
        judge.0.into_inner()
    };
    for first in ["z", "[z, 1.0]"] {
        let label = Op::NodeSetLabel { file: FILE.to_owned(), line: 11, label: "q".to_owned() };
        assert_eq!(asked(&program(first, "z"), label), Vec::<String>::new(), "{first}");
    }
    for (first, others) in [("z", "z"), ("x", "[z]")] {
        let asked = asked(&program(first, others), with_selector(surround(StructureKind::Match, &["@11"]), "?"));
        assert!(!asked.iter().any(|call| call == "lib.f1" || call == "lib.f2"), "{first}, {others}: {asked:?}");
    }
}

/// Spec 11: each arm has a node `y`, and `wire k -> y` ends at the node that reads `k`. That node surrounded, the wire crosses the edge
/// and its entry goes; the node of the arm without `k` surrounded, the entry stays. When both nodes read `z`, `wire z -> y` can be that of
/// the node that is not surrounded, so it stays.
#[test]
fn a_node_surrounded_takes_the_wire_that_it_reads_beside_another_node_of_its_name() {
    let program = |reader: &str, beside: &str, entry: &str| {
        format!(
            "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {{\n    m = core.abs(x)\n    n = match c {{\n        true => {{\n            k = m\n{reader}            \
             yield y\n        }}\n        false => {{\n{beside}            yield y\n        }}\n    }}\n    y = m\n}}\n\nlayout {{\n{entry}    \
             wire m -> y via (200, 40)\n}}\n"
        )
    };
    let node = |read: &str| format!("            y = core.abs({read})\n");
    let surrounded = |read: &str| {
        format!(
            "            #y: y = match ? {{\n                _ => {{\n                    y2 = core.abs({read})\n                    yield y2\n                \
             }}\n            }}\n"
        )
    };
    let entry = "    wire k -> y via (8, 32)\n";
    let before = program(&node("k"), &node("x"), entry);
    let around = |line: &str| with_selector(surround(StructureKind::Match, &[line]), "?");
    gives_with(&typed(&[]), &before, around("@10"), &program(&surrounded("k"), &node("x"), ""));
    gives_with(&typed(&[]), &before, around("@14"), &program(&node("k"), &surrounded("x"), entry));
    let both_read_z =
        |first: &str| program(first, &node("z"), "").replace("    n = match", "    z = m\n    n = match").replace("wire m -> y", "wire z -> y");
    gives_with(&typed(&[]), &both_read_z(&node("z")), around("@11"), &both_read_z(&surrounded("z")));
}

/// Commands.md 9.6 and spec 11: two arms have a node `y`, and `y = m` gives the output `y`. `wire z -> y`, by the second name of `m`, ends at a
/// node `y` that reads `z`, and at the output beside nodes that do not. The structure of both arms surrounded, the entry of the output
/// stays, though another node reads `z` there, and that of a node inside goes.
#[test]
fn a_route_to_an_output_beside_several_nodes_of_its_name_inside_stays() {
    let function = |structure: &str, entry: &str| {
        format!(
            "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {{\n    m = core.abs(x)\n    z = m\n{structure}    y = m\n}}\n\nlayout {{\n    wire m -> y via (200, 40)\n{entry}}}\n"
        )
    };
    let entry = "    wire z -> y via (8, 32)\n";
    for (first, second, kept) in [("x", "x", entry), ("z", "x", ""), ("x", "z", ""), ("z", "z", "")] {
        let n = |pad: &str| {
            format!(
                "{pad}n = match c {{\n{pad}    true => {{\n{pad}        w = core.neg(z)\n{pad}        y = core.abs({first})\n{pad}        yield y\n{pad}    }}\n{pad}    false => {{\n{pad}        y = core.abs({second})\n{pad}        yield y\n{pad}    }}\n{pad}}}\n"
            )
        };
        let around = format!("    #match_node: _ = match ? {{\n        _ => {{\n{}        }}\n    }}\n", n("            "));
        let op = with_selector(surround(StructureKind::Match, &["n"]), "?");
        gives_with(&typed(&[]), &function(&n("    "), entry), op, &function(&around, kept));
    }
}

/// Commands.md 9.6 and spec 11: of the two nodes `y`, one in each arm, `wire k -> y` ends at the one that reads `k`. The line `k = m`
/// surrounded with that node, the wire is between two of the nodes surrounded, and its route stays, by the name inside. The entry goes
/// when a node `y` deeper inside reads `k` too, since it can end at both. `wire x -> y.x` can end at the node `y` of the other arm, and stays.
#[test]
fn a_route_to_one_of_several_nodes_of_the_name_of_an_output_stays_with_that_node() {
    let function = |arm: &str, entries: &str| {
        format!(
            "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {{\n    m = core.abs(x)\n    n = match c {{\n        true => {{\n{arm}            yield y\n        }}\n        false => {{\n            y = core.abs(x)\n            yield y\n        }}\n    }}\n    y = m\n}}\n\nlayout {{\n{entries}}}\n"
        )
    };
    let around = |lines: &str, read: &str| {
        format!(
            "            #y: y = match ? {{\n                _ => {{\n{lines}                    y2 = core.abs({read})\n                    yield y2\n                }}\n            }}\n"
        )
    };
    let deeper = |pad: &str| {
        format!(
            "{pad}s = match c {{\n{pad}    true => {{\n{pad}        y = core.abs(k)\n{pad}        yield y\n{pad}    }}\n{pad}    false => yield x\n{pad}}}\n"
        )
    };
    let (k, k_inside) = ("            k = m\n", "                    k = m\n");
    let to_output = "    wire m -> y via (200, 40)\n";
    let by_k = |end: &str| format!("    wire k -> {end} via (8, 32)\n{to_output}");
    let by_input = format!("{to_output}    wire x -> y.x via (8, 32)\n");
    for (arm, entries, nodes, arm_after, entries_after) in [
        (format!("{k}            y = core.abs(k)\n"), by_k("y"), &["k", "@10"][..], around(k_inside, "k"), by_k("y2")),
        (
            format!("{k}{}            y = core.abs(k)\n", deeper("            ")),
            by_k("y"),
            &["k", "s", "@17"],
            around(&format!("{k_inside}{}", deeper("                    ")), "k"),
            to_output.to_owned(),
        ),
        (format!("{k}            y = core.abs(x)\n"), by_input.clone(), &["@10"], format!("{k}{}", around("", "x")), by_input),
    ] {
        let op = with_selector(surround(StructureKind::Match, nodes), "?");
        gives_with(&typed(&[]), &function(&arm, &entries), op, &function(&arm_after, &entries_after));
    }
}

/// Commands.md 9.6, spec 11 and R-3: `wire k -> y` ends at the node `y` of the arm, which reads the `k` of the arm. Its line `k = m` surrounded,
/// the wire crosses the edge and the entry goes, though the function binds a `k` too. Another `k`, in a node surrounded, changes nothing.
#[test]
fn a_route_to_a_node_outside_starts_at_the_value_that_the_node_reads() {
    let entry = "    wire k -> y via (8, 32)\n";
    let y = "            y = core.abs(k)\n";
    let outer = |program: String| program.replace("    m = core.abs(x)\n", "    k = core.neg(x)\n    m = core.abs(x)\n");
    let around_k = "            #k: k = match ? {\n                _ => {\n                    k2 = m\n                    yield k2\n                }\n            }\n";
    gives_with(
        &typed(&[]),
        &outer(reads_beside_an_output(y, entry)),
        with_selector(surround(StructureKind::Match, &["@10"]), "?"),
        &outer(reads_beside_an_output(y, "")).replace("            k = m\n", around_k),
    );
    let p = |pad: &str| {
        format!(
            "{pad}p = match c {{\n{pad}    true => {{\n{pad}        k = core.neg(x)\n{pad}        yield k\n{pad}    }}\n{pad}    false => yield x\n{pad}}}\n"
        )
    };
    let around_p = format!(
        "            #match_node: _ = match ? {{\n                _ => {{\n{}                }}\n            }}\n",
        p("                    ")
    );
    gives_with(
        &typed(&[]),
        &reads_beside_an_output(&format!("{}{y}", p("            ")), entry),
        with_selector(surround(StructureKind::Match, &["p"]), "?"),
        &reads_beside_an_output(&format!("{around_p}{y}"), entry),
    );
}

/// Commands.md 9.6: a size given is that of the new structure, its one `frame` entry (`LC5007`), also when the structure takes the
/// name of a `for` that has a size, beside a line of that name.
#[test]
fn a_structure_drawn_around_a_sized_one_has_one_size() {
    let before = "fn f(v: [f64], c: bool) -> (y: [f64]) {\n    ys = for item in [1.0, 2.0] {\n        collect item\n    }\n    m = match c {\n        true => {\n            ys = v\n            yield ys\n        }\n        false => yield ys\n    }\n    y = m\n}\n\nlayout {\n    frame ys size (320, 200)\n    node ys at (40, 80)\n}\n";
    let op = placed(with_selector(surround(StructureKind::Match, &["@4"]), "?"), Some((16, 40)), Some((400, 320)));
    let edited = run_with(&typed(&[]), before, op).unwrap_or_else(|error| panic!("{error:?}"));
    let after = edited.texts.get(FILE).map(String::as_str).unwrap_or_default();
    assert_eq!(after.matches("    frame #ys size (").count(), 1, "{after}");
}

/// Commands.md 9.2: a name that two lines have names no node for a command, even when one of them only gives a wire that name.
#[test]
fn the_name_of_a_node_and_of_another_line_stays_ambiguous() {
    let judge = typed(&[]);
    let before = two_beside_a_second_name("d");
    refused_with(&judge, &before, with_selector(surround(StructureKind::Match, &["d"]), "?"), "edit.ambiguous", "nodes");
    let before = text(&before);
    let mut files = Files::new();
    files.insert(FILE, &before);
    let nodes = ["d".to_owned()];
    let extracted = crate::extract(&files, FILE, &nodes, "take", "take.lcf", &judge, &Limits::default());
    let ambiguous = ("edit.ambiguous", Some("nodes"));
    assert_eq!(extracted.map(|edited| edited.texts).map_err(|error| (error.code, error.parameter)), Err(ambiguous));
    let copied = crate::copy(&files, FILE, &nodes, &judge, &Limits::default());
    assert_eq!(copied.map_err(|error| (error.code, error.parameter)), Err(ambiguous));
}

/// Commands.md 6.7: a wire out of an arm into an arm of a structure beside it gives the value as an output of its own
/// structure, which the other reads as an outer value (spec 6).
#[test]
fn a_wire_from_an_arm_reaches_the_arm_of_a_structure_beside_it() {
    let before = "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    m = match ok {\n        true => {\n            d = core.abs(x)\n            yield d\n        }\n        false => yield x\n    }\n    n = match ok {\n        true => {\n            s = core.add()\n            yield s\n        }\n        false => yield x\n    }\n    y = core.add(m, n)\n}\n";
    gives_with(
        &typed(&[]),
        before,
        connect_arm("d", "s.a", None),
        "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    m, d2 = match ok {\n        true => {\n            d = core.abs(x)\n            yield (d, d)\n        }\n        false => yield (x, ?)\n    }\n    n = match ok {\n        true => {\n            s = core.add(d2)\n            yield s\n        }\n        false => yield x\n    }\n    y = core.add(m, n)\n}\n",
    );
}

/// Spec 5.2: `b` reads `a` and is read by `c`; surrounding `a` and `c` without `b` makes a structure that reads `b`,
/// which reads its output `a`.
#[test]
fn nodes_around_one_left_outside_that_links_them_are_a_cycle() {
    let before = "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    a = core.abs(x)\n    b = core.abs(a)\n    c = core.add(b, 1)\n    y = core.abs(c)\n}\n";
    refused_with(&typed(&[("ok", TypeKind::Bool)]), before, with_selector(surround(StructureKind::Match, &["a", "c"]), "ok"), "wire.cycle", "nodes");
}

/// Commands.md 9.2 (decision of the owner, 2026-12-08): `n` alone names the `collect` or the `last` whose output is `n`, and
/// the `until` of `n` only when none does; `n.until` always names the `until`. The same for a `loop` and a `for`.
#[test]
fn the_name_of_a_loop_alone_names_its_collect_before_its_until() {
    let open = "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    n = loop {\n        w = core.abs(x)\n        collect ?\n        until ?\n    }\n    y = core.abs(x)\n}\n";
    let collected = "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    n = loop {\n        w = core.abs(x)\n        collect w\n        until ?\n    }\n    y = core.abs(x)\n}\n";
    gives_with(&typed(&[]), open, connect_arm("w", "n", None), collected);
    gives_with(
        &typed(&[]),
        collected,
        connect_arm("ok", "n.until", None),
        "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    n = loop {\n        w = core.abs(x)\n        collect w\n        until ok\n    }\n    y = core.abs(x)\n}\n",
    );
    // A loop whose output is a carry: `n` alone names its `until`.
    let carried = "fn f(ok: bool) -> (y: i32) {\n    n = loop carry n = 0 {\n        next n = n\n        until ?\n    }\n    y = n\n}\n";
    gives_with(
        &typed(&[]),
        carried,
        connect_arm("ok", "n", None),
        "fn f(ok: bool) -> (y: i32) {\n    n = loop carry n = 0 {\n        next n = n\n        until ok\n    }\n    y = n\n}\n",
    );
}

/// Commands.md 9.2: a `collect` whose output is also an output of the function is named by it no more, so the loop alone
/// names its `until`, for a `loop` and for a `for`.
#[test]
fn a_collect_named_like_an_output_leaves_the_name_to_the_until() {
    let repeat =
        "use core\n\nfn f(x: f64, ok: bool) -> (n: [f64]) {\n    n = loop {\n        w = core.abs(x)\n        collect w\n        until ?\n    }\n}\n";
    gives_with(
        &typed(&[]),
        repeat,
        connect_arm("ok", "n", None),
        "use core\n\nfn f(x: f64, ok: bool) -> (n: [f64]) {\n    n = loop {\n        w = core.abs(x)\n        collect w\n        until ok\n    }\n}\n",
    );
    let each = "use core\n\nfn f(xs: [f64], ok: bool) -> (n: [f64]) {\n    n = for x in xs {\n        w = core.abs(x)\n        collect w\n        until ?\n    }\n}\n";
    gives_with(
        &typed(&[]),
        each,
        connect_arm("ok", "n", None),
        "use core\n\nfn f(xs: [f64], ok: bool) -> (n: [f64]) {\n    n = for x in xs {\n        w = core.abs(x)\n        collect w\n        until ok\n    }\n}\n",
    );
}

/// Commands.md 9.2 and 9.10: from 0.7.0 the `until` of a `for` is named as that of a `loop`: `k.until`, or `k` alone when no
/// `collect` or `last` gives the output `k`. `kept = for … { collect x; until stop }` keeps a name for its `collect`.
#[test]
fn the_until_of_a_for_is_named_as_that_of_a_loop() {
    let open = "use core\n\nfn f(xs: [f64], ok: bool) -> (y: f64) {\n    kept = for x in xs {\n        w = core.abs(x)\n        collect ?\n        until ?\n    }\n    y = core.abs(1.0)\n}\n";
    let collected = "use core\n\nfn f(xs: [f64], ok: bool) -> (y: f64) {\n    kept = for x in xs {\n        w = core.abs(x)\n        collect w\n        until ?\n    }\n    y = core.abs(1.0)\n}\n";
    let stopped = "use core\n\nfn f(xs: [f64], ok: bool) -> (y: f64) {\n    kept = for x in xs {\n        w = core.abs(x)\n        collect w\n        until ok\n    }\n    y = core.abs(1.0)\n}\n";
    gives_with(&typed(&[]), open, connect_arm("w", "kept", None), collected);
    gives_with(&typed(&[]), collected, connect_arm("ok", "kept.until", None), stopped);
    gives_with(&typed(&[]), stopped, disconnect_arm("ok -> kept.until", None), collected);
    gives_with(
        &typed(&[]),
        stopped,
        disconnect_arm("w -> kept", None),
        "use core\n\nfn f(xs: [f64], ok: bool) -> (y: f64) {\n    kept = for x in xs {\n        w = core.abs(x)\n        collect ?\n        until ok\n    }\n    y = core.abs(1.0)\n}\n",
    );
    // Its output a carry: `k` alone names the `until`.
    let carried =
        "fn f(xs: [f64], ok: bool) -> (y: f64) {\n    k = for x in xs, carry k = 0.0 {\n        next k = x\n        until ?\n    }\n    y = k\n}\n";
    gives_with(
        &typed(&[]),
        carried,
        connect_arm("ok", "k", None),
        "fn f(xs: [f64], ok: bool) -> (y: f64) {\n    k = for x in xs, carry k = 0.0 {\n        next k = x\n        until ok\n    }\n    y = k\n}\n",
    );
    let without = "use core\n\nfn f(xs: [f64], ok: bool) -> (y: f64) {\n    k = for x in xs {\n        w = core.abs(x)\n        collect ?\n    }\n    y = core.abs(1.0)\n}\n";
    refused_with(&typed(&[]), without, connect_arm("ok", "k.until", None), "edit.unknown", "to");
}

/// Commands.md 6.7: `wire.disconnect` removes the wire and its entry; spec 11 names a wire to `next n` inside after the
/// loop and its carry.
#[test]
fn a_wire_to_a_next_goes_with_its_entry() {
    let before = format!("{WIRED}\nlayout {{\n    node m at (0, 0)\n    wire z -> t.n via (10, 10)\n}}\n");
    let after = "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    m = match ok {\n        true => yield x\n        false => yield x\n    }\n    t, c = loop carry n = 0.0 {\n        z = core.abs(n)\n        collect z\n        until ok\n    }\n    y = m\n}\n\nlayout {\n    node m at (0, 0)\n}\n";
    gives_with(&typed(&[]), &before, disconnect_arm("z -> t.next.n", None), after);
}

/// Commands.md 9.6: `outputs` lists the outputs of the structure in order; in a loop the error that leaves is its first
/// (the carry comes first, spec 6.2).
#[test]
fn the_outputs_are_listed_in_the_order_of_the_structure() {
    let before = "use core\nuse visa\n\nfn f(x: f64, r: string) -> (y: f64, err: error) {\n    s, e1 = visa.open(r)\n    a = core.abs(x)\n    #close: e2 = visa.close(s, err: e1)\n    y = core.abs(a)\n    err = e2\n}\n";
    let edited = run_with(&errors(), before, surround(StructureKind::Loop, &["a", "#close"])).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(edited.lists.get("outputs"), Some(&vec!["e2".to_owned(), "a".to_owned()]));
}

/// Commands.md 6.7, "Into a structure that gives nothing" (#379): a wire from inside an arm to the `yield` of that arm of a
/// structure that gives nothing adds an output, named after the value (N-14) as a wire out of an arm names it: that arm
/// yields the value, the other arm a hole. Written by hand from commands.md 6.7 and spec 5.2 (an arm that holds only its
/// `yield` is written on one line).
#[test]
fn a_wire_to_the_yield_of_a_structure_that_gives_nothing_adds_an_output() {
    let before = "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    #m: _ = match ok {\n        true => {\n            d = core.abs(x)\n        }\n        false => {\n        }\n    }\n    y = x\n}\n";
    let edited = gives_with(
        &typed(&[]),
        before,
        connect_arm("d", "#m", Some("true")),
        "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    #m: d2 = match ok {\n        true => {\n            d = core.abs(x)\n            yield d\n        }\n        false => yield ?\n    }\n    y = x\n}\n",
    );
    assert_eq!(edited.names.get("output").map(String::as_str), Some("d2"));
    // By its line, the same; an outer value too, which the arm sees.
    gives_with(
        &typed(&[]),
        before,
        connect_arm("x", "@6", Some("false")),
        "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {\n    #m: x2 = match ok {\n        true => {\n            d = core.abs(x)\n            yield ?\n        }\n        false => yield x\n    }\n    y = x\n}\n",
    );
    // A value of the other arm: the structure would read its own output.
    refused_with(&typed(&[]), before, connect_arm("d", "#m", Some("false")), "wire.cycle", "to");
    // A constant names no output to add.
    let constant = Op::InputSetConstant {
        file: FILE.to_owned(),
        to: "#m".to_owned(),
        arm: Some("true".to_owned()),
        value: "1.0".to_owned(),
        replace: false,
        accept_mismatch: false,
        comments_of: None,
    };
    refused_with(&typed(&[]), before, constant, "params.invalid", "to");
}

/// An error category is no value (R-1): inside the structure `power` takes a suffix with its readers, and `power.overload`
/// stays, read by nothing outside either.
#[test]
fn a_value_surrounded_leaves_the_category_of_its_name() {
    let judge = typed(&[("ok", TypeKind::Bool)]);
    gives_with(
        &judge,
        "use core
use errors

fn f(raw: f64, ok: bool) -> (y: f64) {
    power = core.abs(raw)
    e = errors.make(power.overload)
    s = core.abs(power)
    y = core.abs(power)
}
",
        with_selector(surround(StructureKind::Match, &["power", "e", "s"]), "ok"),
        "use core
use errors

fn f(raw: f64, ok: bool) -> (y: f64) {
    power = match ok {
        true => {
            e = errors.make(power.overload)
            power2 = core.abs(raw)
            s = core.abs(power2)
            yield power2
        }
        false => yield ?
    }
    y = core.abs(power)
}
",
    );
}

#[test]
fn a_category_outside_takes_no_value_out_of_the_nodes_surrounded() {
    let judge = typed(&[("ok", TypeKind::Bool)]);
    gives_with(
        &judge,
        "use core
use errors

fn f(raw: f64, ok: bool) -> (made: error, y: f64) {
    power = core.abs(raw)
    made = errors.make(power.overload)
    s = core.abs(power)
    y = core.abs(s)
}
",
        with_selector(surround(StructureKind::Match, &["power", "s"]), "ok"),
        "use core
use errors

fn f(raw: f64, ok: bool) -> (made: error, y: f64) {
    made = errors.make(power.overload)
    s = match ok {
        true => {
            power = core.abs(raw)
            s2 = core.abs(power)
            yield s2
        }
        false => yield ?
    }
    y = core.abs(s)
}
",
    );
}

/// Spec 5.2 orders the lines from the syntax alone: `power.overload` reads `power`, though it is a category (R-1). The
/// structure would give `a`, which `power` reads, and wait for `power`: the body would have no canonical order.
#[test]
fn nodes_surrounded_with_a_category_that_closes_a_cycle_by_its_name_are_refused() {
    let judge = typed(&[("ok", TypeKind::Bool)]);
    refused_with(
        &judge,
        "use core
use errors

fn f(raw: f64, ok: bool) -> (y: f64) {
    a = core.abs(raw)
    power = core.abs(a)
    e = errors.make(power.overload)
    y = core.abs(power)
}
",
        with_selector(surround(StructureKind::Match, &["a", "e"]), "ok"),
        "wire.cycle",
        "nodes",
    );
}

/// The error chain (commands.md 9.6): the category `err.trip` does not bring the error `err` in, so the other arm has none
/// to yield; and where `e1` does come in, the carry takes its readers alone.
#[test]
fn a_category_brings_no_error_into_the_structure() {
    let judge = typed(&[("ok", TypeKind::Bool), ("err", TypeKind::Error), ("e", TypeKind::Error)]);
    gives_with(
        &judge,
        "use errors
use time

fn f(err: error, ok: bool) -> (y: f64) {
    e = time.wait(1 s)
    m = errors.make(err.trip)
    y = g(e)
}
",
        with_selector(surround(StructureKind::Match, &["e", "m"]), "ok"),
        "use errors
use time

fn f(err: error, ok: bool) -> (y: f64) {
    e = match ok {
        true => {
            e2 = time.wait(1 s)
            m = errors.make(err.trip)
            yield e2
        }
        false => yield ?
    }
    y = g(e)
}
",
    );
}

#[test]
fn the_carry_of_an_error_leaves_the_category_of_its_name() {
    let judge = typed(&[("e1", TypeKind::Error), ("e2", TypeKind::Error)]);
    gives_with(
        &judge,
        "use errors
use time

fn f(e1: error) -> (err: error) {
    e2 = time.wait(1 s, err: e1)
    m = errors.make(e1.trip)
    err = e2
}
",
        surround(StructureKind::Loop, &["e2", "m"]),
        "use errors
use time

fn f(e1: error) -> (err: error) {
    e2 = loop carry err2 = e1 {
        e2_2 = time.wait(1 s, err: err2)
        m = errors.make(e1.trip)
        next err2 = e2_2
        until ?
    }
    err = e2
}
",
    );
}

pub(super) fn extracted(judge: &dyn Judge, before: &str, nodes: &[&str], name: &str, new_file: &str) -> Edited {
    let before = text(before);
    let mut files = Files::new();
    files.insert(FILE, &before);
    let nodes: Vec<String> = nodes.iter().map(|node| (*node).to_owned()).collect();
    crate::extract(&files, FILE, &nodes, name, new_file, judge, &Limits::default()).unwrap_or_else(|error| panic!("{error:?}"))
}

/// [`Typed`], with `twice`, whose two parameters both have the name `p`: a signature under repair.
struct WithTwice(Typed);

impl Judge for WithTwice {
    fn callable(&self, file: &str, call: &str) -> Lookup {
        if call != "twice" {
            return self.0.callable(file, call);
        }
        let mut found = self.0.callable(file, "g");
        if let Lookup::Found(callable) = &mut found {
            callable.inputs.iter_mut().for_each(|input| input.name = "p".to_owned());
        }
        found
    }
    fn errors(&self, file: &str, text: &str) -> Vec<Diagnostic> {
        self.0.errors(file, text)
    }
    fn value_type(&self, file: &str, text: &str, line: u32, name: &str) -> ValueType {
        self.0.value_type(file, text, line, name)
    }
}

/// Spec 11 and commands.md 9.8: the entry of a value from outside goes to the new function when it names one wire there. A parameter is one
/// input, whether the call gives it by its name, by its position or, in a call under repair, by both, and so are the values of a variadic
/// parameter, the places of a variant and those of an array, for an entry that numbers none.
#[test]
fn an_entry_reads_the_inputs_of_a_node_of_a_new_function() {
    let judge = WithTwice(typed(&[("ok", TypeKind::Bool), ("x", TypeKind::Other), ("y", TypeKind::Other)]));
    let selector = "match ok {\n                true => yield x\n                false => yield 1.0\n            }";
    let mut wrong = Vec::new();
    // What gives `d`, the entries that go to the new function, and those that name no wire there, or several.
    for (node, kept, gone) in [
        ("core.add(x, a: x)", &["x -> d"][..], &[][..]),
        ("core.add(x, x)", &[], &["x -> d"]),
        ("core.add(x, x)", &["x -> d.a", "x -> d.b"], &["x -> d", "x -> d.c"]),
        ("core.add(x, b: x)", &["x -> d.a", "x -> d.b"], &["x -> d"]),
        ("core.add(x, c: x)", &["x -> d.a", "x -> d.c"], &["x -> d"]),
        // `core.abs` has no second parameter, and no entry names what its second argument fills.
        ("core.abs(x, x)", &["x -> d.x"], &["x -> d"]),
        ("lib.unknown(x, c: x)", &["x -> d.c"], &["x -> d", "x -> d.0", "x -> d.a"]),
        ("twice(x, x)", &["x -> d"], &[]),
        ("string.concat(\"\", x, x)", &["x -> d"], &[]),
        ("string.concat(\"\", x, x)", &["x -> d", "x -> d.parts.0", "x -> d.parts.1"], &["x -> d.first", "x -> d.parts.2"]),
        // The parameter alone names its values; beside `x -> d`, that entry would be a second one of their wire (`LC5007`).
        ("string.concat(\"\", x, x)", &["x -> d.parts"], &[]),
        ("string.concat(\"\", x, parts: x)", &["x -> d", "x -> d.parts.0"], &["x -> d.parts.1"]),
        ("Point { x: x, y: x }", &["x -> d.x", "x -> d.y"], &["x -> d", "x -> d.0"]),
        ("Reading.Value(x, x)", &["x -> d", "x -> d.0", "x -> d.1"], &["x -> d.2", "x -> d.value"]),
        ("[x, x]", &["x -> d", "x -> d.0", "x -> d.1"], &["x -> d.2"]),
        ("core.abs(x, after: x)", &["x -> d.after", "x -> d.x"], &["x -> d"]),
        (selector, &["ok -> d", "ok -> d.0", "x -> d.x"], &["ok -> d.1"]),
    ] {
        let mut entries: Vec<&str> = kept.iter().chain(gone).copied().collect();
        // The order of the entries of a file (spec 5.2): by the value, then by the end.
        entries.sort_unstable();
        let layout: String = entries.iter().map(|entry| format!("    wire {entry} via (8, 8)\n")).collect();
        let before = format!(
            "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {{\n    y = match ok {{\n        true => {{\n            d = {node}\n            yield d\n        }}\n        false => yield 0.0\n    }}\n}}\n\nlayout {{\n{layout}}}\n"
        );
        let edited = extracted(&judge, &before, &["y"], "made", "made.lcf");
        let made = edited.texts.get("made.lcf").map(String::as_str).unwrap_or_default();
        let found: Vec<&str> = made.lines().filter_map(|line| line.strip_prefix("    wire ")?.strip_suffix(" via (8, 8)")).collect();
        if found != kept {
            wrong.push((node, entries, found.into_iter().map(str::to_owned).collect::<Vec<_>>()));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Spec 11: `d = step.low` gives a field of an input a second name, in the new function as in the old one, so `node d` is the call's in both.
#[test]
fn an_extracted_node_keeps_its_entry_beside_a_second_name_of_a_field() {
    let judge = typed(&[("ok", TypeKind::Bool), ("x", TypeKind::Other), ("step", TypeKind::Other), ("m", TypeKind::Other)]);
    let before = "use core\n\nfn f(x: f64, ok: bool, step: Step) -> (y: f64) {\n    m = match ok {\n        true => {\n            d = core.add(x, 1)\n            yield d\n        }\n        false => {\n            d = step.low\n            yield d\n        }\n    }\n    y = core.abs(m)\n}\n\nlayout {\n    node d at (16, 24)\n    node m at (40, 80)\n}\n";
    let edited = extracted(&judge, before, &["m"], "made", "made.lcf");
    let made = edited.texts.get("made.lcf").map(String::as_str).unwrap_or_default();
    assert!(made.contains("            d = step.low\n") && made.contains("    node d at (16, 24)\n"), "{made}");
}

/// Commands.md 9.8: the call takes the name of the node extracted, which `d = x` has too, and so its label; it has one entry
/// (`LC5007`), and the wire into the node loses its route.
#[test]
fn a_call_beside_a_line_of_its_name_has_one_entry() {
    let judge = Drawn(typed(&[("x", TypeKind::Other), ("d", TypeKind::Other)]));
    let before = beside_a_second_name("    d = core.add(x, 1)\n", "d", "    node d at (40, 80)\n    wire x -> d.a via (8, 88)\n");
    let edited = extracted(&judge, &before, &["@6"], "take", "take.lcf");
    let after = beside_a_second_name("    #d: d = take(x)\n", "d", "    node #d at (40, 80)\n");
    assert_eq!(edited.texts.get(FILE), Some(&text(&after)));
}

/// Spec 11: `node y` names nothing (`LC5004`), since the node has a label and `y = m` gives the output. The call that takes the name `y`
/// and its label does not take that entry too: it has one (`LC5007`).
#[test]
fn a_call_leaves_an_entry_that_names_nothing() {
    let judge = typed(&[("x", TypeKind::Other), ("y", TypeKind::Other)]);
    let before = beside_an_output("            #k: y = core.abs(x)\n", "    node #k at (16, 24)\n    node y at (16, 120)\n");
    let edited = extracted(&judge, &before, &["#k"], "take", "take.lcf");
    let after = edited.texts.get(FILE).map(String::as_str).unwrap_or_default();
    assert_eq!(after.matches("    node #y at (").count(), 1, "{after}");
}

/// Commands.md 9.8: the entries of the nodes leave with them, those that spec 11 gives to a node beside another line of its name too.
/// In the new function, the nodes keep their view, their wire and their distances from the corner, (40, 80) as [`Drawn`] says for
/// line 6. The wire to the output `y` stays in the caller, and the one into the node `y`, which crosses the edge, loses its route.
#[test]
fn a_node_extracted_beside_a_line_of_its_name_takes_its_entries_with_it() {
    let judge = Drawn(typed(&[("x", TypeKind::Other), ("d", TypeKind::Other), ("y", TypeKind::Other)]));
    for (before, nodes, caller, made) in [
        (
            two_beside_a_second_name("d"),
            &["a", "@7"][..],
            beside_a_second_name("    #d: d = take(x)\n", "d", "    node #d at (40, 80)\n"),
            "use core\n\nfn take(x: f64) -> (d: f64) {\n    a = core.abs(x)\n    d = core.add(a, 1)\n}\n\nlayout {\n    node a at (40, 80)\n    node d at (160, 80) view compact\n    wire a -> d.a via (120, 96)\n}\n",
        ),
        (
            node_beside_an_output(),
            &["@8"],
            beside_an_output("            #y: y = take(x)\n", "    node #y at (16, 24)\n"),
            "use core\n\nfn take(x: f64) -> (y: f64) {\n    y = core.abs(x)\n}\n\nlayout {\n    node y at (40, 80) view compact\n}\n",
        ),
    ] {
        let edited = extracted(&judge, &before, nodes, "take", "take.lcf");
        assert_eq!(edited.texts, BTreeMap::from([(FILE.to_owned(), text(&caller)), ("take.lcf".to_owned(), text(made))]));
    }
}

/// Commands.md 9.8: the corner is that of the nodes in the frame of the new function. [`Drawn`] draws line 6 alone, `n`, which is in
/// an arm: `m`, which is not drawn, is placed automatically, and `n` keeps its place in the frame of its arm.
#[test]
fn a_node_in_an_arm_is_no_corner_of_the_new_function() {
    let judge = Drawn(typed(&[("c", TypeKind::Bool), ("x", TypeKind::Other), ("m", TypeKind::Other)]));
    let structure = "    m = match c {\n        true => {\n            n = g(x)\n            yield n\n        }\n        false => yield 0.0\n    }\n";
    let before =
        format!("fn f(x: f64, c: bool) -> (y: f64) {{\n{structure}    y = m\n}}\n\nlayout {{\n    node m at (40, 80)\n    node n at (16, 24)\n}}\n");
    let edited = extracted(&judge, &before, &["m"], "take", "take.lcf");
    let made = format!("fn take(c: bool, x: f64) -> (m: f64) {{\n{structure}}}\n\nlayout {{\n    node n at (16, 24)\n}}\n");
    assert_eq!(edited.texts.get("take.lcf"), Some(&text(&made)));
}

/// Spec R-23: the source of an arm is an element of the panel, or an element parameter, even if a value has its name. So the notifier `quit`
/// is no output when it goes without the `events`, and the `events` stays with the element (commands.md 9.8). R-1 refuses to a value the name
/// of an element.
#[test]
fn an_element_that_an_events_waits_on_is_no_value_of_its_name() {
    let judge = typed(&[("quit", TypeKind::Other)]);
    let waits = waiting_on("quit", "#wait: _ = loop", "stop", "", "");
    let made = "    #q: quit = notifier.new(initial: false)\n";
    for (inputs, panel) in [("", "\npanel {\n    control quit: button\n}\n"), ("quit: element bool", "")] {
        let program = |lines: &str| format!("use notifier\n\nfn f({inputs}) -> () {{\n{lines}}}\n{panel}");
        let before = program(&format!("{made}{waits}"));
        let edited = extracted(&judge, &before, &["#q"], "part", "part.lcf");
        assert_eq!(edited.texts.get(FILE), Some(&text(&program(&format!("    #part: part()\n{waits}")))), "{inputs}");
        let before = text(&before);
        let mut files = Files::new();
        files.insert(FILE, &before);
        let stays = crate::extract(&files, FILE, &["#wait".to_owned()], "part", "part.lcf", &judge, &Limits::default());
        assert_eq!(
            stays.map(|edited| edited.texts).map_err(|error| (error.code, error.parameter)),
            Err(("params.invalid", Some("nodes"))),
            "{inputs}"
        );
    }
}

/// The entries of a function made of a `match` of many arms, which all bind the name `k`: the route of each `k` and of the input `m` in its
/// arm goes to the new function, and the caller keeps none. This test guards against a timeout: a walk of the function, or of the values of
/// the name `k`, for each entry takes far longer. It asserts no bound on the cost.
#[test]
fn the_routes_of_many_arms_go_to_a_new_function() {
    let arms = 2_000;
    let judge = typed(&[("m", TypeKind::Other), ("n", TypeKind::Other), ("s", TypeKind::Other)]);
    let lines: String = (0..arms)
        .map(|at| {
            let pattern = if at + 1 == arms { "_".to_owned() } else { at.to_string() };
            format!("        {pattern} => {{\n            k = core.abs(m)\n            d{at:04} = core.add(k, m)\n            yield d{at:04}\n        }}\n")
        })
        .collect();
    let wires: String = (0..arms).flat_map(|at| ["k", "m"].map(|name| format!("    wire {name} -> d{at:04} via (8, 8)\n"))).collect();
    let before = format!("use core\n\nfn f(m: f64, s: i32) -> (n: f64) {{\n    n = match s {{\n{lines}    }}\n}}\n\nlayout {{\n{wires}}}\n");
    let edited = extracted(&judge, &before, &["n"], "take", "take.lcf");
    let routes = |file: &str| edited.texts.get(file).map_or(0, |text| text.lines().filter(|line| line.starts_with("    wire ")).count());
    assert_eq!((routes(FILE), routes("take.lcf")), (0, 2 * arms));
}

/// How many `wire` entries the caller and the new function have once the node `o` of `before` is a function.
fn routes_once_o_is_extracted(before: &str) -> (usize, usize) {
    let judge = typed(&[("c", TypeKind::Bool), ("o", TypeKind::Other), ("r", TypeKind::Other), ("x", TypeKind::Other)]);
    let edited = extracted(&judge, before, &["o"], "take", "take.lcf");
    let routes = |file: &str| edited.texts.get(file).map_or(0, |text| text.lines().filter(|line| line.starts_with("    wire ")).count());
    (routes(FILE), routes("take.lcf"))
}

/// Many loops bind `a`, each a value of its own that goes to an element of the output `z`, and the arm of `o` alone gives the name to the wire of
/// `r`, which goes to many other elements. Once `o` is extracted, no entry of those names a wire (commands.md 9.8). This test guards against a
/// timeout: comparing the wires of the name with those of the whole array for each entry takes far longer. It asserts no bound on the cost.
#[test]
fn the_routes_to_many_elements_go_with_the_only_line_that_names_their_wire() {
    let (loops, reads) = (30_000, 40_000);
    let lines: String = (0..loops).map(|at| format!("    m{at:05} = for a in s {{\n        last a\n    }}\n")).collect();
    let array: Vec<String> = (0..loops).map(|at| format!("m{at:05}")).chain(std::iter::repeat_n("r".to_owned(), reads)).collect();
    let wires: String = (loops..loops + reads).map(|at| format!("    wire a -> z.{at} via (8, 8)\n")).collect();
    let before = format!(
        "fn f(c: bool, r: f64, s: [f64]) -> (o: f64, z: [f64]) {{\n{lines}    o = match c {{\n        true => {{\n            a = r\n            \
         yield a\n        }}\n        false => yield 0.0\n    }}\n    z = [{}]\n}}\n\nlayout {{\n{wires}}}\n",
        array.join(", ")
    );
    assert_eq!(routes_once_o_is_extracted(&before), (0, 0));
}

/// One element of the output `z` is an array of many values, each with a second name and an entry by that name, which all stay when `o` is
/// extracted (commands.md 9.8). This test guards against a timeout: reading the element again for each name takes far longer. It asserts no
/// bound on the cost.
#[test]
fn the_routes_to_one_element_by_many_names_stay() {
    let names = 20_000;
    let lines: String = (0..names).map(|at| format!("    r{at:05} = core.abs(x)\n    a{at:05} = r{at:05}\n")).collect();
    let array: Vec<String> = (0..names).map(|at| format!("r{at:05}")).collect();
    let wires: String = (0..names).map(|at| format!("    wire a{at:05} -> z.0 via (8, 8)\n")).collect();
    let before = format!(
        "use core\n\nfn f(x: f64) -> (o: f64, z: [[f64]]) {{\n    o = core.neg(x)\n{lines}    z = [[{}]]\n}}\n\nlayout {{\n{wires}}}\n",
        array.join(", ")
    );
    assert_eq!(routes_once_o_is_extracted(&before), (names, 0));
}

/// Many lines `a = v` give one wire as many names, and each element of `d` reads that wire (spec 11). The reads of a wire are paid from the
/// budget of the entries for each name, before they are walked: a few names leave enough for `z -> d.0`, which names no wire and goes, and
/// many leave nothing, so that the entry stays. The entry of each other name goes to the new function both times.
#[test]
fn the_names_of_one_wire_are_paid_from_the_budget_of_the_entries() {
    let judge = Drawn(typed(&[("v", TypeKind::Other)]));
    let routes_of = |names: usize| {
        let lines: String = (0..names).map(|at| format!("    a{at:04} = v\n")).collect();
        let wires: String = (0..names).map(|at| format!("    wire a{at:04} -> d.{at} via (8, 8)\n")).collect();
        let array = vec!["v"; names].join(", ");
        let before = format!(
            "use core\n\nfn f(v: f64) -> (y: f64) {{\n{lines}    d = [{array}]\n    y = core.abs(v)\n    z = core.abs(v)\n}}\n\nlayout {{\n    \
             node d at (200, 80)\n    node z at (40, 80)\n{wires}    wire z -> d.0 via (8, 8)\n}}\n"
        );
        let mut nodes: Vec<String> = (0..names).map(|at| format!("a{at:04}")).collect();
        nodes.extend(["d".to_owned(), "z".to_owned()]);
        let nodes: Vec<&str> = nodes.iter().map(String::as_str).collect();
        let edited = extracted(&judge, &before, &nodes, "take", "take.lcf");
        let made = edited.texts.get("take.lcf").map(String::as_str).unwrap_or_default();
        let count = |start: &str| made.lines().filter(|line| line.starts_with(start)).count();
        (count("    wire a"), count("    wire z"))
    };
    assert_eq!([routes_of(8), routes_of(800)], [(8, 0), (800, 1)]);
}

/// The value `x` crosses each of many loops, one in the other, to the calls of the innermost: past the budget of the entries, each route
/// inside the outermost loop still goes to the new function. This test guards against a timeout, and asserts no bound on the cost.
#[test]
fn the_routes_across_deep_loops_go_to_a_new_function() {
    let (loops, calls) = (200, 500);
    let mut text = String::from("use core\n\nfn f(x: f64, xs: [f64]) -> (s0: f64) {\n");
    text.extend((0..loops).map(|depth| format!("s{depth} = for i{depth} in xs {{\n")));
    text.extend((0..calls).map(|call| format!("a{call} = core.add(x, 1)\n")));
    text.push_str("last a0\n}\n");
    text.extend((1..loops).rev().map(|depth| format!("last s{depth}\n}}\n")));
    text.push_str("}\n\nlayout {\n    wire x -> a0 via (8, 8)\n");
    text.extend((0..loops).map(|depth| format!("    wire x -> s{depth}.x via (8, 8)\n")));
    text.push_str("}\n");
    let extracted = move || {
        let judge = typed(&[("s0", TypeKind::Other), ("x", TypeKind::Other), ("xs", TypeKind::Other)]);
        let edited = extracted(&judge, &text, &["s0"], "take", "take.lcf");
        let routes = |file: &str| edited.texts.get(file).map_or(0, |text| text.lines().filter(|line| line.starts_with("    wire x -> ")).count());
        assert_eq!((routes(FILE), routes("take.lcf")), (0, loops));
    };
    std::thread::Builder::new().stack_size(labcraft_format::STACK_SIZE).spawn(extracted).unwrap().join().unwrap();
}

/// Commands.md 9.8: the wires between the nodes keep their routes. The notifier `e2` of the loop, which hides the error `e2` that leaves
/// (R-3), keeps its name, and so does the route from it to the arm that waits on it.
#[test]
fn a_notifier_that_has_the_name_of_the_error_that_leaves_keeps_its_route() {
    let judge = typed(&[("e1", TypeKind::Error), ("e2", TypeKind::Error)]);
    let waits = waiting_on("e2", "#wait: _ = loop", "stop", "        e2 = notifier.new(initial: false)\n", "");
    let before = format!(
        "use notifier\nuse time\n\nfn f(e1: error) -> (done: error) {{\n    #first: e2 = time.wait(1 s, err: e1)\n    done = time.wait(1 s, err: e2)\n{waits}}}\n\nlayout {{\n    wire e2 -> stop.e2 via (24, 40)\n}}\n"
    );
    let edited = extracted(&judge, &before, &["#first", "#wait"], "part", "part.lcf");
    let made = edited.texts.get("part.lcf").map(String::as_str).unwrap_or_default();
    assert!(made.contains("    wire e2 -> stop.e2 via (24, 40)\n"), "{made}");
}

/// An error category is no value (R-1): the nodes extracted read `raw` alone, which is the one input.
#[test]
fn a_category_extracted_makes_no_input() {
    let judge = typed(&[("raw", TypeKind::Other), ("power", TypeKind::Other), ("s", TypeKind::Other), ("made", TypeKind::Error)]);
    let edited = extracted(
        &judge,
        "use core
use errors

fn f(raw: f64) -> (made: error, s: f64, y: f64) {
    power = core.abs(raw)
    made = errors.make(power.overload)
    s = core.abs(raw)
    y = core.abs(power)
}
",
        &["made", "s"],
        "both",
        "both.lcf",
    );
    let after = text(
        "use core
use errors

fn both(raw: f64) -> (made: error, s: f64) {
    made = errors.make(power.overload)
    s = core.abs(raw)
}
",
    );
    assert_eq!(edited.texts.get("both.lcf"), Some(&after));
}

/// Nor does a category outside read what the nodes extracted make: `s` alone leaves them.
#[test]
fn a_category_beside_the_nodes_extracted_makes_no_output() {
    let judge = typed(&[("raw", TypeKind::Other), ("power", TypeKind::Other), ("s", TypeKind::Other)]);
    let edited = extracted(
        &judge,
        "use core
use errors

fn f(raw: f64) -> (made: error, y: f64) {
    power = core.abs(raw)
    made = errors.make(power.overload)
    s = core.abs(power)
    y = core.abs(s)
}
",
        &["power", "s"],
        "twice",
        "twice.lcf",
    );
    let after = text(
        "use core
use errors

fn f(raw: f64) -> (made: error, y: f64) {
    made = errors.make(power.overload)
    s = twice(raw)
    y = core.abs(s)
}
",
    );
    assert_eq!(edited.texts.get(FILE), Some(&after));
    let made = text(
        "use core

fn twice(raw: f64) -> (s: f64) {
    power = core.abs(raw)
    s = core.abs(power)
}
",
    );
    assert_eq!(edited.texts.get("twice.lcf"), Some(&made));
}

/// Commands.md 9.8: beside the input `err`, the error that leaves with an open wire takes a name of its own, `err2` (N-14),
/// which `err = err2` gives. The error category `err.trip` is no value (R-1), and stays.
#[test]
fn an_extracted_error_leaves_the_category_of_its_name() {
    let before = text(
        "use errors\nuse time\n\nfn f(e1: error) -> (err: error) {\n    err = time.wait(1 s, err: e1)\n    made = errors.make(err.trip)\n}\n\nlayout {\n    wire err -> ? at (220, 96)\n}\n",
    );
    let mut files = Files::new();
    files.insert(FILE, &before);
    let judge = typed(&[("e1", TypeKind::Error), ("err", TypeKind::Error)]);
    let nodes = ["err".to_owned(), "made".to_owned()];
    let edited = crate::extract(&files, FILE, &nodes, "waits", "waits.lcf", &judge, &Limits::default()).unwrap_or_else(|error| panic!("{error:?}"));
    let after = text(
        "use errors\nuse time\n\nfn waits(err: error = none) -> (err: error) {\n    err2 = time.wait(1 s, err: err)\n    made = errors.make(err.trip)\n    err = err2\n}\n",
    );
    assert_eq!(edited.texts.get("waits.lcf"), Some(&after));
}

/// `V` in the loop hides the outer `V` from the unit `[V]` (R-3), and the outer one waits for the loop. `OUTER` is its name.
const HIDDEN_BY_A_VALUE: &str = "use core

fn f(xs: [f64], ok: bool) -> (w: f64) {
    y = for x in xs {
        V = core.abs(x)
        s = core.abs(V)
        u = core.with_unit(x, [V])
        t = core.unitless(u, [V])
        r = core.add(s, t)
        last r
    }
    OUTER = core.abs(y)
    w = core.abs(OUTER)
}
";

/// Once the inner `V` is in another body, `[V]` names the outer line (spec 5.2): the loop and that line would wait for one
/// another.
#[test]
fn a_value_taken_out_of_the_body_of_a_unit_of_its_name_can_close_a_cycle() {
    let judge = typed(&[("ok", TypeKind::Bool), ("s", TypeKind::Other), ("x", TypeKind::Other)]);
    let before = HIDDEN_BY_A_VALUE.replace("OUTER", "V");
    // The inner `V`, by its line: `labcraft 1`, a blank line, `use core`, a blank line, `fn f`, the loop, then it.
    let nodes = ["@7", "s"];
    let cycle = Err(("wire.cycle", None));
    let surrounded = run_with(&judge, &before, with_selector(surround(StructureKind::Match, &nodes), "ok"));
    assert_eq!(surrounded.map(|edited| edited.texts).map_err(|error| (error.code, error.parameter)), cycle);
    let whole = text(&before);
    let mut files = Files::new();
    files.insert(FILE, &whole);
    let extracted = crate::extract(&files, FILE, &nodes.map(str::to_owned), "part", "part.lcf", &judge, &Limits::default());
    assert_eq!(extracted.map(|edited| edited.texts).map_err(|error| (error.code, error.parameter)), cycle);
}

/// In `f`, `[V]` reads the input `V` (R-2). The new function has no such input, so its lines `b` and `V` would wait for one
/// another: the cycle is in the new file alone, as `f` keeps one line.
#[test]
fn an_output_extracted_without_the_input_of_its_name_can_close_a_cycle() {
    let judge = typed(&[("V", TypeKind::Other), ("raw", TypeKind::Other)]);
    let before = text("use core\n\nfn f(V: f64, raw: f64) -> (V: f64[V]) {\n    b = core.with_unit(raw, [V])\n    V = core.abs(b)\n}\n");
    let mut files = Files::new();
    files.insert(FILE, &before);
    let nodes = ["b".to_owned(), "V".to_owned()];
    let error = crate::extract(&files, FILE, &nodes, "part", "part.lcf", &judge, &Limits::default()).unwrap_err();
    assert_eq!((error.code, error.parameter), ("wire.cycle", None), "{error:?}");
    // Only the new file has a line `b`.
    assert!(error.message.starts_with("`b` "), "{}", error.message);
}

/// With the inner `V` deleted, `[V]` names the outer line (spec 5.2): the loop and that line would wait for one another.
#[test]
fn a_value_deleted_from_the_body_of_a_unit_of_its_name_can_close_a_cycle() {
    let before = HIDDEN_BY_A_VALUE.replace("OUTER", "V");
    assert_eq!(refused(&before, delete(&["@7"]), "wire.cycle").parameter, None);
}

/// With no outer `V`, the unit names nothing, and the inner `V` still goes with `s`: it is no output, as `[V]` reads no value.
#[test]
fn a_value_beside_a_unit_of_its_name_is_extracted_and_makes_no_output() {
    let judge = typed(&[("s", TypeKind::Other), ("x", TypeKind::Other)]);
    let edited = extracted(&judge, &HIDDEN_BY_A_VALUE.replace("OUTER", "W"), &["V", "s"], "part", "part.lcf");
    let after = text(
        "use core

fn f(xs: [f64], ok: bool) -> (w: f64) {
    y = for x in xs {
        s = part(x)
        u = core.with_unit(x, [V])
        t = core.unitless(u, [V])
        r = core.add(s, t)
        last r
    }
    W = core.abs(y)
    w = core.abs(W)
}
",
    );
    let made = text(
        "use core

fn part(x: f64) -> (s: f64) {
    V = core.abs(x)
    s = core.abs(V)
}
",
    );
    assert_eq!(edited.texts, BTreeMap::from([(FILE.to_owned(), after), ("part.lcf".to_owned(), made)]));
}

// An element parameter (spec 10.1).

#[test]
fn a_call_that_passes_an_element_is_not_extracted() {
    let before = text("fn f(x: i32) -> (reads: i32) {\n    reads = wait_for(stop: halt, n: x)\n}\n\npanel {\n    control halt: button\n}\n");
    let mut files = Files::new();
    files.insert(FILE, &before);
    let error = crate::extract(&files, FILE, &["reads".to_owned()], "waits", "waits.lcf", &Table, &Limits::default()).unwrap_err();
    assert_eq!((error.code, error.parameter), ("params.invalid", Some("nodes")), "{error:?}");
    assert!(error.message.contains("passes an element"), "{error:?}");
}

#[test]
fn the_values_of_a_function_leave_out_its_element_parameters() {
    let source = text("use ui\n\nfn f(stop: element bool, n: i32) -> (x: bool) {\n    x = ui.get(stop)\n}\n");
    let edit = crate::model::Edit::read(FILE, &source, &Limits::default()).unwrap();
    let values = crate::scope::values(edit.body_function().unwrap());
    let names: Vec<&str> = values.iter().map(|value| edit.text(value.name)).collect();
    assert!(names.contains(&"n") && names.contains(&"x") && !names.contains(&"stop"), "{names:?}");
}

/// Spec R-3: the input `k` is read by `r1` and `r4` alone. A line hides it from `r2`, and from `r3` in a body inside that one; a clause hides it
/// from `r5`, a carry from `r6` and a pattern from `r7`. [`Sight`] says of each value what `sees` does, whichever body is asked about first.
#[test]
fn a_value_is_seen_up_to_the_bodies_that_hide_it() {
    let source = text(
        "use core\n\nfn f(k: f64, xs: [f64], c: bool, e: error) -> () {\n    r1 = core.abs(k)\n    a = match c {\n        true => {\n            k = core.abs(1.0)\n            r2 = core.abs(k)\n            b = match c {\n                true => {\n                    r3 = core.abs(k)\n                    yield r3\n                }\n                false => yield r2\n            }\n            yield b\n        }\n        false => {\n            r4 = core.abs(k)\n            yield r4\n        }\n    }\n    d = for k in xs {\n        r5 = core.abs(k)\n        collect r5\n    }\n    g = loop carry k = k {\n        r6 = core.abs(k)\n        next k = r6\n        until true\n    }\n    h = handle e {\n        ok => yield none\n        _(k) => {\n            r7 = core.abs(1.0)\n            yield k\n        }\n    }\n}\n",
    );
    let edit = Edit::read(FILE, &source, &Limits::default()).unwrap();
    let function = edit.body_function().unwrap();
    let (values, all) = (scope::values(function), scope::all(function));
    for value in &values {
        let (first, last) = (Sight::of(function, value), Sight::of(function, value));
        for loc in all.iter().rev() {
            last.sees(&loc.body);
        }
        for loc in &all {
            let seen = scope::sees(function, value, &loc.body);
            assert_eq!((first.sees(&loc.body), last.sees(&loc.body)), (seen, seen), "{value:?} at {loc:?}");
        }
    }
    let input = Sight::of(function, &values[0]);
    let seen = all.iter().filter(|loc| input.sees(&loc.body)).filter_map(|loc| scope::statement(function, loc).and_then(scope::line_name));
    let readers: Vec<&str> = seen.map(|name| edit.text(name)).filter(|name| name.starts_with('r')).collect();
    assert_eq!(readers, ["r1", "r4"]);
}

/// A judge that types a value by the text of its line: `time.wait` gives an `error`, anything else a float. Its lines are
/// those of the text it is given, so a name bound twice gets the type of its own line.
struct ByLine;

impl Judge for ByLine {
    fn callable(&self, file: &str, call: &str) -> Lookup {
        Table.callable(file, call)
    }
    fn errors(&self, file: &str, text: &str) -> Vec<Diagnostic> {
        Table.errors(file, text)
    }
    fn value_type(&self, _: &str, text: &str, line: u32, name: &str) -> ValueType {
        if name == "errs" {
            return ValueType { kind: TypeKind::Array, shown: "[f64]".to_owned(), private: None };
        }
        if line == 0 {
            return if name == "e" { ValueType { kind: TypeKind::Error, shown: "error".to_owned(), private: None } } else { ValueType::default() };
        }
        let waits = text.lines().nth(line as usize - 1).is_some_and(|text| text.contains("time.wait"));
        let kind = if waits { TypeKind::Error } else { TypeKind::Other };
        ValueType { kind, shown: if waits { "error".to_owned() } else { "f64".to_owned() }, private: None }
    }
}

/// A name bound twice, in two arms, is typed by its own line whatever the order of the lines of the function (its canonical
/// form gives the same text), and the order of the lines does not change what the `for` writes.
#[test]
fn a_name_bound_twice_is_typed_by_its_own_line() {
    let before = "use core\nuse time\n\nfn f(errs: [f64], b: bool, e: error) -> (y: f64, z: [f64], done: error) {\n    y = 1.0\n    done, z = match b {\n        true => {\n            r = time.wait(1 s, err: e)\n            yield (r, errs)\n        }\n        false => {\n            #r2: r = core.add(1.0, 2.0)\n            w = time.wait(1 s, err: e)\n            yield (e, r)\n        }\n    }\n}\n";
    let canonical = Edit::read(FILE, &text(before), &Limits::default()).and_then(|edit| edit.render()).unwrap_or_else(|error| panic!("{error:?}"));
    let canonical = canonical.trim_start_matches("labcraft 1\n\n");
    let op = || with_over(surround(StructureKind::For, &["#r2", "w"]), "errs");
    let unordered = run_with(&ByLine, before, op()).unwrap_or_else(|error| panic!("{error:?}"));
    let ordered = run_with(&ByLine, canonical, op()).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(unordered.texts.get(FILE), ordered.texts.get(FILE));
    assert!(ordered.texts.get(FILE).is_some_and(|text| text.contains("collect")), "{:?}", ordered.texts.get(FILE));
}

/// The same `loop` over the names of [`a_name_bound_twice_is_typed_by_its_own_line`] gives the same text in both orders.
#[test]
fn a_loop_over_a_name_bound_twice_is_the_same_in_both_orders() {
    let before = "use core\nuse time\n\nfn f(errs: [f64], b: bool, e: error) -> (y: f64, z: [f64], done: error) {\n    y = 1.0\n    done, z = match b {\n        true => {\n            r = time.wait(1 s, err: e)\n            yield (r, errs)\n        }\n        false => {\n            #r2: r = core.add(1.0, 2.0)\n            w = time.wait(1 s, err: e)\n            yield (e, r)\n        }\n    }\n}\n";
    let canonical = Edit::read(FILE, &text(before), &Limits::default()).and_then(|edit| edit.render()).unwrap_or_else(|error| panic!("{error:?}"));
    let canonical = canonical.trim_start_matches("labcraft 1\n\n");
    let op = || surround(StructureKind::Loop, &["#r2", "w"]);
    let unordered = run_with(&ByLine, before, op()).unwrap_or_else(|error| panic!("{error:?}"));
    let ordered = run_with(&ByLine, canonical, op()).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(unordered.texts.get(FILE), ordered.texts.get(FILE));
}
