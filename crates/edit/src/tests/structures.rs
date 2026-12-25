//! Structures of M1 step 5a (commands.md 6.7 and 9.6, visual notation 2.6). Each expected text is written by hand from
//! commands.md 9.6 and 9.2, spec 6 and 5.2 (the order of lines: by name among those ready, `collect` and `until` last in a
//! loop body), and notation 2.4 (a value bound to an output takes the name of its node when it leaves it).

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

use labcraft_types::{Diagnostic, Limits};

use super::{FILE, Table, delete, refused, text};
use crate::model::Edit;
use crate::{EditError, Edited, Files, Judge, Lookup, Op, Point, StructureKind, TypeKind, ValueType, VariantShape, Within, apply};

/// The judge of the table, with the types of some values by their name.
struct Typed(BTreeMap<&'static str, TypeKind>);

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
        ValueType { kind, shown }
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

fn typed(pairs: &[(&'static str, TypeKind)]) -> Typed {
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

/// Spec 11: `wire k -> y` ends at the node `y` of the arm, which reads `k`, though the value goes to the output `y` too, as `m`.
/// The node surrounded or extracted, that wire crosses the edge and loses its route; the wire to the output keeps its own.
#[test]
fn a_node_that_goes_takes_the_wire_that_it_reads_by_a_second_name() {
    let judge = Drawn(typed(&[("k", TypeKind::Other), ("y", TypeKind::Other)]));
    let before = node_that_reads_beside_an_output("y");
    let surrounded = reads_beside_an_output(
        "            #y: y = match ? {\n                _ => {\n                    y2 = core.abs(k)\n                    yield y2\n                }\n            }\n",
        "    node #y at (16, 24)\n    node y2 at (0, 0) view compact\n",
    );
    gives_with(&judge, &before, with_selector(surround(StructureKind::Match, &["@10"]), "?"), &surrounded);
    let edited = extracted(&judge, &before, &["@10"], "take", "take.lcf");
    let called = reads_beside_an_output("            #y: y = take(k)\n", "    node #y at (16, 24)\n");
    assert_eq!(edited.texts.get(FILE), Some(&text(&called)));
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

fn extracted(judge: &dyn Judge, before: &str, nodes: &[&str], name: &str, new_file: &str) -> Edited {
    let before = text(before);
    let mut files = Files::new();
    files.insert(FILE, &before);
    let nodes: Vec<String> = nodes.iter().map(|node| (*node).to_owned()).collect();
    crate::extract(&files, FILE, &nodes, name, new_file, judge, &Limits::default()).unwrap_or_else(|error| panic!("{error:?}"))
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
            return ValueType { kind: TypeKind::Array, shown: "[f64]".to_owned() };
        }
        if line == 0 {
            return if name == "e" { ValueType { kind: TypeKind::Error, shown: "error".to_owned() } } else { ValueType::default() };
        }
        let waits = text.lines().nth(line as usize - 1).is_some_and(|text| text.contains("time.wait"));
        let kind = if waits { TypeKind::Error } else { TypeKind::Other };
        ValueType { kind, shown: if waits { "error".to_owned() } else { "f64".to_owned() } }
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
