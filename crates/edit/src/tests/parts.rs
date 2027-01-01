//! The parts of a structure and the wires out of a loop, M1 step 5b (commands.md 6.7, decision of the owner 2026-11-18 on
//! `through`). Each expected text is written by hand from commands.md 6.7, spec 6.1 to 6.3 (outputs of a loop: the carries,
//! then the `collect` lines; the type of a carry on its line) and 5.2 (`next`, `collect` and `until` last in a loop body),
//! and N-14 (`w2`, and `w2_2` after a digit).

use std::collections::BTreeMap;

use labcraft_types::{Diagnostic, Limits};

use super::{FILE, Table, text};
use crate::{EditError, Edited, Files, Judge, Lookup, Op, Passage, StructureOption, Through, TypeKind, ValueType, apply};

/// The judge of the table, with the type of some values by their name, written as the check writes it.
struct Typed(BTreeMap<&'static str, (TypeKind, &'static str)>);

impl Judge for Typed {
    fn callable(&self, file: &str, call: &str) -> Lookup {
        Table.callable(file, call)
    }
    fn errors(&self, file: &str, text: &str) -> Vec<Diagnostic> {
        Table.errors(file, text)
    }
    fn library_of_path(&self, file: &str, path: &str, of_a_value: bool) -> Option<String> {
        Table.library_of_path(file, path, of_a_value)
    }
    fn value_type(&self, _: &str, _: &str, _: u32, name: &str) -> ValueType {
        match self.0.get(name) {
            Some((kind, shown)) => ValueType { kind: kind.clone(), shown: (*shown).to_owned(), private: None },
            None => ValueType::default(),
        }
    }
}

fn judge() -> Typed {
    Typed(
        [
            ("w", (TypeKind::Other, "f64")),
            ("codes", (TypeKind::Array, "[i32]")),
            ("xs", (TypeKind::Array, "[f64]")),
            ("x", (TypeKind::Other, "f64")),
            ("peak", (TypeKind::Other, "f64")),
            ("peaks", (TypeKind::Array, "[f64]")),
            ("fault", (TypeKind::Other, "error")),
        ]
        .into_iter()
        .collect(),
    )
}

fn run(before: &str, op: Op) -> Result<Edited, EditError> {
    let before = text(before);
    let mut files = Files::new();
    files.insert(FILE, &before);
    apply(&files, &op, &judge(), &Limits::default())
}

#[track_caller]
fn gives(before: &str, op: Op, after: &str) -> Edited {
    let edited = run(before, op).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(edited.texts.get(FILE).map(String::as_str), Some(text(after).as_str()));
    edited
}

#[track_caller]
fn refused(before: &str, op: Op, code: &str, parameter: &str) -> EditError {
    match run(before, op) {
        Ok(edited) => panic!("{code} expected, got {edited:?}"),
        Err(error) => {
            assert_eq!((error.code, error.parameter), (code, Some(parameter)), "{error:?}");
            error
        }
    }
}

fn through(from: &str, to: &str, through: Option<Through>) -> Op {
    Op::WireConnect { file: FILE.to_owned(), from: from.to_owned(), to: to.to_owned(), arm: None, replace: false, accept_mismatch: false, through }
}

fn owned(text: &str) -> String {
    text.to_owned()
}

const FOR: &str = "use core\n\nfn f(xs: [f64]) -> (y: [f64]) {\n    n = for v in xs {\n        w = core.abs(v)\n        collect w\n    }\n    s = core.add()\n    y = n\n}\n";

#[test]
fn a_wire_out_of_a_loop_needs_through() {
    let error = refused(FOR, through("w", "s.a", None), "wire.out_of_scope", "from");
    assert!(error.message.contains("through"), "{}", error.message);
}

#[test]
fn a_carry_takes_the_last_value_out_of_a_loop() {
    // The carry comes before the `collect` among the outputs, its type on its line, its initial value a hole.
    let edited = gives(
        FOR,
        through("w", "s.a", Some(Through::All(Passage::Carry))),
        "use core\n\nfn f(xs: [f64]) -> (y: [f64]) {\n    w2, n = for v in xs, carry w2: f64 = ? {\n        w = core.abs(v)\n        next w2 = w\n        collect w\n    }\n    s = core.add(w2)\n    y = n\n}\n",
    );
    assert_eq!(edited.names.get("output").map(String::as_str), Some("w2"));
}

#[test]
fn a_collect_takes_the_values_out_of_a_loop() {
    // Wired to an output of the function, the output of the loop takes its name (notation 2.4).
    gives(
        "use core\n\nfn f(xs: [f64]) -> (y: [f64], z: [f64]) {\n    n = for v in xs {\n        w = core.abs(v)\n        collect w\n    }\n    y = n\n}\n",
        through("w", "output z", Some(Through::All(Passage::Collect))),
        "use core\n\nfn f(xs: [f64]) -> (y: [f64], z: [f64]) {\n    n, z = for v in xs {\n        w = core.abs(v)\n        collect w\n        collect w\n    }\n    y = n\n}\n",
    );
}

const NESTED: &str = "use core\n\nfn f(xs: [f64]) -> (y: f64) {\n    _ = for v in xs {\n        _ = loop {\n            w = core.abs(v)\n            until ?\n        }\n    }\n    s = core.add()\n    y = s\n}\n";

#[test]
fn each_loop_that_a_wire_leaves_takes_the_value_out() {
    gives(
        NESTED,
        through("w", "s.a", Some(Through::All(Passage::Carry))),
        "use core\n\nfn f(xs: [f64]) -> (y: f64) {\n    w2_2 = for v in xs, carry w2_2: f64 = ? {\n        w2 = loop carry w2: f64 = ? {\n            w = core.abs(v)\n            next w2 = w\n            until ?\n        }\n        next w2_2 = w2\n    }\n    s = core.add(w2_2)\n    y = s\n}\n",
    );
    // One passage per loop, from the inside out: the last value of the inner loop, collected by the outer one.
    gives(
        "use core\n\nfn f(xs: [f64]) -> (y: f64, z: [f64]) {\n    _ = for v in xs {\n        _ = loop {\n            w = core.abs(v)\n            until ?\n        }\n    }\n    y = 0.0\n}\n",
        through("w", "output z", Some(Through::Each(vec![Passage::Carry, Passage::Collect]))),
        "use core\n\nfn f(xs: [f64]) -> (y: f64, z: [f64]) {\n    z = for v in xs {\n        w2 = loop carry w2: f64 = ? {\n            w = core.abs(v)\n            next w2 = w\n            until ?\n        }\n        collect w2\n    }\n    y = 0.0\n}\n",
    );
    refused(NESTED, through("w", "s.a", Some(Through::Each(vec![Passage::Carry]))), "params.invalid", "through");
}

#[test]
fn through_is_refused_where_it_cannot_be() {
    // A wire that leaves no loop.
    refused(FOR, through("xs", "s.a", Some(Through::All(Passage::Carry))), "params.invalid", "through");
    // A `for parallel` takes no carry (spec 6.2).
    let parallel = "use core\n\nfn f(xs: [f64]) -> (y: f64) {\n    _ = for parallel v in xs {\n        w = core.abs(v)\n    }\n    s = core.add()\n    y = s\n}\n";
    refused(parallel, through("w", "s.a", Some(Through::All(Passage::Carry))), "params.invalid", "through");
}

fn add_arm(patterns: &str) -> Op {
    Op::StructureAddArm { file: FILE.to_owned(), structure: owned("y"), patterns: owned(patterns) }
}

const MATCH: &str = "fn f(n: i32) -> (y: f64) {\n    y = match n {\n        1 => yield 1.0\n        _ => yield 2.0\n    }\n}\n";

#[test]
fn an_arm_goes_before_a_last_wildcard_and_yields_holes() {
    let edited = gives(
        MATCH,
        add_arm("2,3..=5"),
        "fn f(n: i32) -> (y: f64) {\n    y = match n {\n        1 => yield 1.0\n        2, 3..=5 => yield ?\n        _ => yield 2.0\n    }\n}\n",
    );
    assert_eq!(edited.names.get("arm").map(String::as_str), Some("2, 3..=5"));
    // Without a last `_`, at the end; in a structure that gives nothing, no `yield`.
    gives(
        "fn f(n: i32) -> () {\n    _ = match n {\n        1 => {\n        }\n    }\n}\n",
        Op::StructureAddArm { file: FILE.to_owned(), structure: owned("@4"), patterns: owned("2") },
        "fn f(n: i32) -> () {\n    _ = match n {\n        1 => {\n        }\n        2 => {\n        }\n    }\n}\n",
    );
}

#[test]
fn an_arm_is_one_arm_of_new_patterns() {
    refused(MATCH, add_arm("1"), "params.invalid", "patterns");
    refused(MATCH, add_arm("2 => { } 3"), "params.invalid", "patterns");
    refused(MATCH, add_arm("2\n3"), "params.invalid", "patterns");
    refused(MATCH, add_arm(""), "params.invalid", "patterns");
    refused(MATCH, Op::StructureAddArm { file: FILE.to_owned(), structure: owned("n"), patterns: owned("2") }, "edit.unknown", "structure");
}

/// An `events` whose one arm hears the control `level` (spec 6.5).
const EVENTS: &str =
    "fn f(d: duration) -> (y: f64) {\n    y = events {\n        level(l) => yield l\n    }\n}\n\npanel {\n    control level: numeric\n}\n";

/// The arms of an `events`, by their sources (commands.md 6.7 and 9.10, spec 6.5): an arm added yields a hole, at the end;
/// a source has one arm, and a `timeout` one at most; an arm is named by its source as the text writes it, or by the name
/// of its source alone (9.2).
#[test]
fn the_arms_of_an_events_are_named_by_their_sources() {
    let panel = "\npanel {\n    control level: numeric\n}\n";
    let edited = gives(
        EVENTS,
        add_arm("stop"),
        &format!("fn f(d: duration) -> (y: f64) {{\n    y = events {{\n        level(l) => yield l\n        stop => yield ?\n    }}\n}}\n{panel}"),
    );
    assert_eq!(edited.names.get("arm").map(String::as_str), Some("stop"));
    gives(
        EVENTS,
        add_arm("timeout ?"),
        &format!(
            "fn f(d: duration) -> (y: f64) {{\n    y = events {{\n        level(l) => yield l\n        timeout ? => yield ?\n    }}\n}}\n{panel}"
        ),
    );
    gives(
        EVENTS,
        add_arm("quit( asked )"),
        &format!(
            "fn f(d: duration) -> (y: f64) {{\n    y = events {{\n        level(l) => yield l\n        quit(asked) => yield ?\n    }}\n}}\n{panel}"
        ),
    );
    // The same source again, with another value or none.
    let error = refused(EVENTS, add_arm("level(m)"), "params.invalid", "patterns");
    assert!(error.message.contains("`level`"), "{}", error.message);
    refused(EVENTS, add_arm("level"), "params.invalid", "patterns");
    // Patterns of a `match` are no source.
    refused(EVENTS, add_arm("1, 2"), "params.invalid", "patterns");
    refused(EVENTS, add_arm("_"), "params.invalid", "patterns");

    // A second `timeout`.
    let two = format!(
        "fn f(d: duration) -> (y: f64) {{\n    y = events {{\n        level(l) => yield l\n        timeout 1 s => yield 0.0\n    }}\n}}\n{panel}"
    );
    refused(&two, add_arm("timeout 2 s"), "params.invalid", "patterns");

    // Its source changes, by the arm named with its source alone, or as written.
    let set = |arm: &str, patterns: &str| Op::StructureSetPatterns {
        file: FILE.to_owned(),
        structure: owned("y"),
        arm: owned(arm),
        patterns: owned(patterns),
    };
    gives(
        &two,
        set("level", "volume(l)"),
        &format!(
            "fn f(d: duration) -> (y: f64) {{\n    y = events {{\n        volume(l) => yield l\n        timeout 1 s => yield 0.0\n    }}\n}}\n{panel}"
        ),
    );
    gives(
        &two,
        set("timeout 1s", "timeout ?"),
        &format!(
            "fn f(d: duration) -> (y: f64) {{\n    y = events {{\n        level(l) => yield l\n        timeout ? => yield 0.0\n    }}\n}}\n{panel}"
        ),
    );
    refused(&two, set("level", "timeout ?"), "params.invalid", "patterns");
    refused(&two, set("volume", "stop"), "edit.unknown", "arm");

    // An arm goes with what it holds; the last one stays.
    gives(
        &two,
        remove("y", "timeout"),
        &format!("fn f(d: duration) -> (y: f64) {{\n    y = events {{\n        level(l) => yield l\n    }}\n}}\n{panel}"),
    );
    gives(
        &two,
        remove("y", "level(l)"),
        &format!("fn f(d: duration) -> (y: f64) {{\n    y = events {{\n        timeout 1 s => yield 0.0\n    }}\n}}\n{panel}"),
    );
    refused(EVENTS, remove("y", "level"), "params.invalid", "part");
}

/// A source named `timeout` is not the `timeout` arm (commands.md 9.2, spec 6.5): both can be there, and `timeout` alone
/// names the `timeout` arm.
#[test]
fn a_source_named_timeout_is_not_the_timeout_arm() {
    let panel = "\npanel {\n    control timeout: numeric\n}\n";
    let heard = format!("fn f(d: duration) -> (y: f64) {{\n    y = events {{\n        timeout(v) => yield v\n    }}\n}}\n{panel}");
    let both = format!(
        "fn f(d: duration) -> (y: f64) {{\n    y = events {{\n        timeout(v) => yield v\n        timeout 1 s => yield ?\n    }}\n}}\n{panel}"
    );
    gives(&heard, add_arm("timeout 1 s"), &both);
    gives(&both, remove("y", "timeout"), &heard);
    gives(
        &both,
        remove("y", "timeout(v)"),
        &format!("fn f(d: duration) -> (y: f64) {{\n    y = events {{\n        timeout 1 s => yield ?\n    }}\n}}\n{panel}"),
    );
    refused(&both, add_arm("timeout ?"), "params.invalid", "patterns");
}

/// The duration of a `timeout` written in an arm is judged as a wire to `y.timeout` (9.2): a value that the frame sees,
/// and not one that the structure makes.
#[test]
fn the_duration_written_in_an_arm_is_judged_as_its_wire() {
    gives(
        EVENTS,
        add_arm("timeout d"),
        "fn f(d: duration) -> (y: f64) {\n    y = events {\n        level(l) => yield l\n        timeout d => yield ?\n    }\n}\n\npanel {\n    control level: numeric\n}\n",
    );
    refused(EVENTS, add_arm("timeout y"), "wire.cycle", "patterns");
    refused(EVENTS, add_arm("timeout nowhere"), "params.invalid", "patterns");
}

/// `structure.set_patterns` and what the patterns bind (9.1, R-3): a value that goes leaves its readers a hole, and a new
/// name that the arm reads from outside is refused, since the pattern would take its place.
#[test]
fn the_values_that_patterns_bind_follow_them() {
    let panel = "\npanel {\n    control level: numeric\n}\n";
    let set = |arm: &str, patterns: &str| Op::StructureSetPatterns {
        file: FILE.to_owned(),
        structure: owned("y"),
        arm: owned(arm),
        patterns: owned(patterns),
    };
    gives(
        EVENTS,
        set("level", "stop"),
        &format!("fn f(d: duration) -> (y: f64) {{\n    y = events {{\n        stop => yield ?\n    }}\n}}\n{panel}"),
    );
    gives(
        EVENTS,
        set("level", "level(m)"),
        &format!("fn f(d: duration) -> (y: f64) {{\n    y = events {{\n        level(m) => yield ?\n    }}\n}}\n{panel}"),
    );
    // The same patterns: nothing to write.
    let same = run(EVENTS, set("level", "level(l)")).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(same.texts.get(FILE), None);
    // `d` is read in the arm, from outside.
    let reading = format!("fn f(d: duration) -> (y: f64) {{\n    y = events {{\n        level(l) => yield d\n    }}\n}}\n{panel}");
    refused(&reading, set("level", "level(d)"), "name.taken", "patterns");
    // An input that the arm does not read may be hidden (R-3).
    gives(
        EVENTS,
        set("level", "level(d)"),
        &format!("fn f(d: duration) -> (y: f64) {{\n    y = events {{\n        level(d) => yield ?\n    }}\n}}\n{panel}"),
    );
}

/// An error category is no value (R-1): `power`, which the pattern binds no more, leaves a hole in the `yield` alone.
#[test]
fn a_pattern_changed_leaves_the_category_of_the_name_it_bound() {
    gives(
        "use errors

fn f() -> (made: error, y: f64) {
    made, y = events {
        level(power) => {
            e = errors.make(power.overload)
            yield (e, power)
        }
    }
}

panel {
    control level: numeric(default: 0.5)
}
",
        Op::StructureSetPatterns { file: FILE.to_owned(), structure: owned("made"), arm: owned("level"), patterns: owned("level(v)") },
        "use errors

fn f() -> (made: error, y: f64) {
    made, y = events {
        level(v) => {
            e = errors.make(power.overload)
            yield (e, ?)
        }
    }
}

panel {
    control level: numeric(default: 0.5)
}
",
    );
}

/// The duration of the `timeout` arm of an `events` `y` is the input `y.timeout` (commands.md 9.2): wired, it fills the
/// hole; unwired, it is a hole again (9.1).
#[test]
fn the_duration_of_a_timeout_is_wired() {
    let panel = "\npanel {\n    control level: numeric\n}\n";
    let open = format!(
        "fn f(d: duration) -> (y: f64) {{\n    y = events {{\n        level(l) => yield l\n        timeout ? => yield 0.0\n    }}\n}}\n{panel}"
    );
    let wired = format!(
        "fn f(d: duration) -> (y: f64) {{\n    y = events {{\n        level(l) => yield l\n        timeout d => yield 0.0\n    }}\n}}\n{panel}"
    );
    gives(&open, through("d", "y.timeout", None), &wired);
    gives(&wired, Op::WireDisconnect { file: FILE.to_owned(), wire: "d -> y.timeout".to_owned(), arm: None, at: None }, &open);
    // Without a `timeout` arm, and a source, which is no input.
    refused(EVENTS, through("d", "y.timeout", None), "edit.unknown", "to");
    refused(&open, through("d", "y.level", None), "edit.unknown", "to");
    // The notifier of an arm is the source it names: no wire to change.
    refused(&open, through("d", "y.source.level", None), "params.invalid", "to");
    refused(
        &open,
        Op::WireDisconnect { file: FILE.to_owned(), wire: "level -> y.source.level".to_owned(), arm: None, at: None },
        "params.invalid",
        "wire",
    );
}

#[test]
fn the_patterns_of_an_arm_change_and_its_nodes_stay() {
    let set = |arm: &str, patterns: &str| Op::StructureSetPatterns {
        file: FILE.to_owned(),
        structure: owned("y"),
        arm: owned(arm),
        patterns: owned(patterns),
    };
    gives(MATCH, set("1", "7..=9"), "fn f(n: i32) -> (y: f64) {\n    y = match n {\n        7..=9 => yield 1.0\n        _ => yield 2.0\n    }\n}\n");
    refused(MATCH, set("1", "_"), "params.invalid", "patterns");
    refused(MATCH, set("3", "4"), "edit.unknown", "arm");
}

fn add_carry(name: &str, initial: Option<&str>, ty: Option<&str>) -> Op {
    Op::StructureAddCarry { file: FILE.to_owned(), structure: owned("#l"), name: owned(name), initial: initial.map(owned), ty: ty.map(owned) }
}

const LOOP: &str = "fn f(x: f64) -> () {\n    #l: _ = loop {\n        until ?\n    }\n}\n";

#[test]
fn a_carry_is_added_with_its_output() {
    gives(LOOP, add_carry("acc", Some("0.0"), None), "fn f(x: f64) -> () {\n    #l: acc = loop carry acc = 0.0 {\n        until ?\n    }\n}\n");
    gives(
        LOOP,
        add_carry("acc", Some("x"), Some("f64")),
        "fn f(x: f64) -> () {\n    #l: acc = loop carry acc: f64 = x {\n        until ?\n    }\n}\n",
    );
    gives(LOOP, add_carry("acc", None, Some("i32")), "fn f(x: f64) -> () {\n    #l: acc = loop carry acc: i32 = ? {\n        until ?\n    }\n}\n");
    // After the other carries, before the `collect` lines among the outputs.
    gives(
        "fn f(x: f64) -> () {\n    #l: a, c = loop carry a = 0 {\n        collect x\n        until ?\n    }\n}\n",
        add_carry("b", Some("1"), None),
        "fn f(x: f64) -> () {\n    #l: a, b, c = loop carry a = 0, carry b = 1 {\n        collect x\n        until ?\n    }\n}\n",
    );
}

#[test]
fn a_carry_of_a_type_of_a_library_renames_a_value_named_after_it_but_not_its_own_name() {
    // #317: the type brings `use visa`, and the value `visa` takes a suffix (N-14, commands.md 9.2). The line of the loop
    // is named `dmm`, its first output, so it comes before `visa2` (spec 5.2).
    let before = "fn f(x: f64) -> () {\n    visa = x\n    #l: _ = loop {\n        until ?\n    }\n}\n";
    gives(
        before,
        add_carry("dmm", None, Some("visa.Session")),
        "use visa\n\nfn f(x: f64) -> () {\n    #l: dmm = loop carry dmm: visa.Session = ? {\n        until ?\n    }\n    visa2 = x\n}\n",
    );
    // A name that the caller gives is not renamed behind their back: it is refused, as `node.add` refuses it.
    refused(LOOP, add_carry("visa", None, Some("visa.Session")), "name.taken", "name");
}

/// The carry keeps the name asked for, which hides that of the frame around in the body (R-3); its output, seen in that
/// frame, takes the first free one (N-14).
#[test]
fn a_carry_hides_an_outer_name_and_its_output_is_numbered() {
    let hidden = "fn f(x: f64) -> () {\n    #l: x2 = loop carry x = 0 {\n        until ?\n    }\n}\n";
    let edited = gives(LOOP, add_carry("x", Some("0"), None), hidden);
    assert_eq!(edited.names.get("output").map(String::as_str), Some("x2"));
    let edited = gives(LOOP, add_carry("acc", Some("0"), None), &hidden.replace("x2", "acc").replace("carry x", "carry acc"));
    assert_eq!(edited.names.get("output").map(String::as_str), Some("acc"));
    // The case of the owner: `e` is the carry of another loop, its output and the output of the function; this body reads none.
    gives(
        "fn f(e0: error) -> (e: error) {\n    #a: e = loop carry e = e0 {\n        next e = e\n        until true\n    }\n    #l: _ = loop {\n        until ?\n    }\n}\n",
        add_carry("e", Some("none"), None),
        "fn f(e0: error) -> (e: error) {\n    #a: e = loop carry e = e0 {\n        next e = e\n        until true\n    }\n    #l: e2 = loop carry e = none {\n        until ?\n    }\n}\n",
    );
    // A body inside that binds the name for itself still reads its own.
    gives(
        "fn f(x: f64) -> () {\n    #l: _ = loop {\n        c = loop carry x = 1 {\n            next x = x\n            until true\n        }\n        until ?\n    }\n}\n",
        add_carry("x", Some("0"), None),
        "fn f(x: f64) -> () {\n    #l: x2 = loop carry x = 0 {\n        c = loop carry x = 1 {\n            next x = x\n            until true\n        }\n        until ?\n    }\n}\n",
    );
}

/// An error category does not read the outer value of its name (R-1): a carry of that name takes nothing from it.
#[test]
fn a_carry_hides_an_outer_name_beside_the_category_of_that_name() {
    gives(
        "use errors

fn f(power: f64, xs: [f64]) -> (y: f64) {
    y = for x in xs {
        e = errors.make(power.overload)
        last x
    }
}
",
        add_carry_to("y", "power", Some("0.0")),
        "use errors

fn f(power: f64, xs: [f64]) -> (y: f64) {
    power2, y = for x in xs, carry power = 0.0 {
        e = errors.make(power.overload)
        last x
    }
}
",
    );
}

/// Names are compared normalized (R-20): `μ` (U+03BC) is the `µ` (U+00B5) of the file.
#[test]
fn the_name_of_a_carry_is_compared_normalized() {
    let before = "use core\n\nfn f(\u{b5}: f64) -> () {\n    #l: _ = loop {\n        t = core.abs(\u{b5})\n        until ?\n    }\n}\n";
    let after = "use core\n\nfn f(\u{b5}: f64) -> () {\n    #l: \u{b5}2 = loop carry \u{b5} = \u{b5} {\n        t = core.abs(\u{b5})\n        until ?\n    }\n}\n";
    gives(before, add_carry("\u{3bc}", Some("\u{3bc}"), None), after);
}

/// #785: a carry that starts from the outer value of its name takes its readers in the body, those of the structures it
/// holds too; what reads the value outside, a clause of the loop included, keeps it.
#[test]
fn a_carry_that_starts_from_the_value_of_its_name_takes_its_readers() {
    let to_y = |initial: &str, name: &str| add_carry_to("y", name, Some(initial));
    let edited = gives(
        "use core\n\nfn f(xs: [f64], k: f64) -> (y: f64) {\n    y = for x in xs {\n        t = core.add(x, k)\n        last t\n    }\n}\n",
        to_y("k", "k"),
        "use core\n\nfn f(xs: [f64], k: f64) -> (y: f64) {\n    k2, y = for x in xs, carry k = k {\n        t = core.add(x, k)\n        last t\n    }\n}\n",
    );
    assert_eq!(edited.names.get("output").map(String::as_str), Some("k2"));
    // Two readers, one in a `match` of the body, and a clause that reads `k` from outside (spec 6.2).
    gives(
        "use core\n\nfn f(k: i32) -> (y: i32) {\n    y = for i in 0..k {\n        t = core.add(i, k)\n        m = match t {\n            0 => yield k\n            _ => yield t\n        }\n        last m\n    }\n}\n",
        to_y("k", "k"),
        "use core\n\nfn f(k: i32) -> (y: i32) {\n    k2, y = for i in 0..k, carry k = k {\n        t = core.add(i, k)\n        m = match t {\n            0 => yield k\n            _ => yield t\n        }\n        last m\n    }\n}\n",
    );
    // The value is a carry of the loop around.
    gives(
        "use core\n\nfn f(xs: [f64]) -> (z: f64) {\n    z = for x in xs, carry acc = 0.0 {\n        y = for w in xs {\n            t = core.add(w, acc)\n            last t\n        }\n        next acc = y\n    }\n}\n",
        to_y("acc", "acc"),
        "use core\n\nfn f(xs: [f64]) -> (z: f64) {\n    z = for x in xs, carry acc = 0.0 {\n        acc2, y = for w in xs, carry acc = acc {\n            t = core.add(w, acc)\n            last t\n        }\n        next acc = y\n    }\n}\n",
    );
}

/// What the body reads from outside never becomes a read of the carry without a word: a carry of that name that starts
/// from something else is refused, as are the names that the body binds and those that R-1 refuses.
#[test]
fn a_carry_takes_no_name_that_the_body_reads_or_binds() {
    let taken = |before: &str, name: &str, initial: Option<&str>, says: &str| {
        let ty = initial.is_none().then_some("f64");
        let error = run(before, add_carry(name, initial, ty)).err().unwrap_or_else(|| panic!("`{name}` is taken in {before}"));
        assert_eq!((error.code, error.parameter), ("name.taken", Some("name")));
        assert!(error.message.contains(says), "{}", error.message);
    };
    let reads = |body: &str| format!("use core\n\nfn f(k: f64, j: f64) -> () {{\n    #l: _ = loop {{\n{body}        until ?\n    }}\n}}\n");
    let direct = reads("        t = core.abs(k)\n");
    let nested = reads("        m = match 1 {\n            _ => yield k\n        }\n");
    for before in [&direct, &nested, &reads("        t = core.abs(1.0, after: k)\n")] {
        for initial in [Some("0.0"), Some("j"), None] {
            taken(before, "k", initial, "reads the `k` from outside");
        }
        run(before, add_carry("k", Some("k"), None)).unwrap_or_else(|error| panic!("{error:?}"));
    }
    // An output of the function that no line gives yet, read back in the body (R-2).
    let output = "use core\n\nfn f() -> (k: f64) {\n    #l: _ = loop {\n        t = core.abs(k)\n        until ?\n    }\n}\n";
    taken(output, "k", Some("0.0"), "reads the `k` from outside");
    // A line of the body, a clause, another carry.
    taken(&direct, "t", Some("0.0"), "a name of the body");
    let each = "fn f(k: f64, xs: [f64]) -> () {\n    #l: c = for x in xs, carry c = 0.0 {\n        next c = c\n    }\n}\n";
    taken(each, "x", Some("0.0"), "a name of the body");
    taken(each, "c", Some("0.0"), "a name of the body");
    // R-1: a library of the file, an element parameter.
    taken(&direct, "core", Some("0.0"), "already a name");
    let element = "fn f(dial: element f64) -> () {\n    #l: _ = loop {\n        until ?\n    }\n}\n";
    taken(element, "dial", Some("0.0"), "already a name");
}

#[test]
fn a_carry_needs_a_type_a_new_name_and_a_loop_that_takes_it() {
    refused(LOOP, add_carry("acc", None, None), "params.invalid", "type");
    refused(LOOP, add_carry("acc", Some("nothing"), None), "edit.unknown", "initial");
    refused(LOOP, add_carry("acc", Some("0"), Some("f64 {")), "params.invalid", "type");
    let parallel = "fn f(xs: [f64]) -> () {\n    #l: _ = for parallel v in xs {}\n}\n";
    refused(parallel, add_carry("acc", Some("0"), None), "params.invalid", "structure");
}

#[test]
fn a_clause_is_named_from_its_value() {
    let add = |over: &str, name: Option<&str>| Op::StructureAddClause {
        file: FILE.to_owned(),
        structure: owned("#l"),
        over: owned(over),
        name: name.map(owned),
    };
    let before = "fn f(xs: [f64], codes: [i32], x: f64) -> () {\n    #l: a = for v in xs, carry a = 0 {}\n}\n";
    let edited = gives(
        before,
        add("codes", None),
        "fn f(xs: [f64], codes: [i32], x: f64) -> () {\n    #l: a = for v in xs, code in codes, carry a = 0 {}\n}\n",
    );
    assert_eq!(edited.names.get("clause").map(String::as_str), Some("code"));
    gives(before, add("0..3", Some("k")), "fn f(xs: [f64], codes: [i32], x: f64) -> () {\n    #l: a = for v in xs, k in 0..3, carry a = 0 {}\n}\n");
    refused(before, add("x", None), "wire.type_mismatch", "over");
    refused(before, add("codes", Some("v")), "name.taken", "name");
    refused(LOOP, add("x", None), "params.invalid", "structure");
}

#[test]
fn a_collect_goes_last_with_its_output() {
    let add = |value: &str, name: Option<&str>| Op::StructureAddCollect {
        file: FILE.to_owned(),
        structure: owned("#l"),
        value: owned(value),
        name: name.map(owned),
        y: None,
    };
    let before = "fn f(xs: [f64]) -> () {\n    #l: a = for v in xs, carry a = 0 {}\n}\n";
    let edited = gives(before, add("v", None), "fn f(xs: [f64]) -> () {\n    #l: a, v2 = for v in xs, carry a = 0 {\n        collect v\n    }\n}\n");
    assert_eq!(edited.names.get("output").map(String::as_str), Some("v2"));
    gives(before, add("1.5", Some("ones")), "fn f(xs: [f64]) -> () {\n    #l: a, ones = for v in xs, carry a = 0 {\n        collect 1.5\n    }\n}\n");
    refused(before, add("nothing", None), "edit.unknown", "value");
}

#[test]
fn a_last_goes_last_with_its_output() {
    let add = |value: &str, name: Option<&str>| Op::StructureAddLast {
        file: FILE.to_owned(),
        structure: owned("#l"),
        value: owned(value),
        name: name.map(owned),
        y: None,
    };
    let before = "fn f(xs: [f64]) -> () {\n    #l: a, b = for v in xs, carry a = 0 {\n        collect v\n    }\n}\n";
    let edited = gives(
        before,
        add("v", None),
        "fn f(xs: [f64]) -> () {\n    #l: a, b, v2 = for v in xs, carry a = 0 {\n        collect v\n        last v\n    }\n}\n",
    );
    assert_eq!(edited.names.get("output").map(String::as_str), Some("v2"));
    let after = "fn f(xs: [f64]) -> () {\n    #l: a, b, v2 = for v in xs, carry a = 0 {\n        collect v\n        last v\n    }\n}\n";
    // `remove_part` names it by its kind and its output: a `collect` is not a `last`.
    gives(after, remove("#l", "last v2"), before);
    gives(after, remove("#l", "collect b"), "fn f(xs: [f64]) -> () {\n    #l: a, v2 = for v in xs, carry a = 0 {\n        last v\n    }\n}\n");
    refused(after, remove("#l", "last b"), "edit.unknown", "part");
    refused(after, remove("#l", "collect v2"), "edit.unknown", "part");
    refused(before, add("nothing", None), "edit.unknown", "value");
}

fn remove(structure: &str, part: &str) -> Op {
    Op::StructureRemovePart { file: FILE.to_owned(), structure: owned(structure), part: owned(part) }
}

/// The `in` clause of a notifier that an arm of the body waits on: its source has no hole, so the clause stays (#665).
#[test]
fn a_clause_that_an_arm_waits_on_is_not_removed() {
    let before = "fn f(ns: [notifier<bool>], xs: [f64]) -> (y: [bool]) {
    y = for n in ns, x in xs {
        got = events {
            n(v) => yield v
            stop => yield true
        }
        collect got
    }
}

panel {
    control stop: button
}
";
    let error = refused(before, remove("y", "in n"), "params.invalid", "part");
    assert!(error.message.contains("source of the arm `n(v)`"), "{}", error.message);
}

#[test]
fn a_part_goes_with_what_it_holds() {
    let before = "use core\n\nfn f(xs: [f64], codes: [i32]) -> (y: f64) {\n    a, b = for v in xs, c in codes, carry a = 0.0 {\n        s = core.add(a, v)\n        next a = s\n        collect c\n    }\n    t = core.abs(b)\n    y = a\n}\n";
    // The carry, its `next` and its output: what read them gets a hole. Canonical form puts `t` before `y`, both ready
    // after the loop, by name (spec 5.2).
    gives(
        before,
        remove("a", "carry a"),
        "use core\n\nfn f(xs: [f64], codes: [i32]) -> (y: f64) {\n    b = for v in xs, c in codes {\n        s = core.add(?, v)\n        collect c\n    }\n    t = core.abs(b)\n    y = ?\n}\n",
    );
    // A clause, and what read it.
    gives(
        before,
        remove("a", "in c"),
        "use core\n\nfn f(xs: [f64], codes: [i32]) -> (y: f64) {\n    a, b = for v in xs, carry a = 0.0 {\n        s = core.add(a, v)\n        next a = s\n        collect ?\n    }\n    t = core.abs(b)\n    y = a\n}\n",
    );
    // A `collect` and its output.
    gives(
        before,
        remove("a", "collect b"),
        "use core\n\nfn f(xs: [f64], codes: [i32]) -> (y: f64) {\n    a = for v in xs, c in codes, carry a = 0.0 {\n        s = core.add(a, v)\n        next a = s\n    }\n    t = core.abs()\n    y = a\n}\n",
    );
    refused(before, remove("a", "in v2"), "edit.unknown", "part");
    refused("fn f(xs: [f64]) -> () {\n    #l: _ = for v in xs {}\n}\n", remove("#l", "in v"), "params.invalid", "part");
}

/// The `after:` that names the removed output goes, and so does the argument that reads the output. The argument that does not
/// read the output stays (commands.md 9.1).
#[test]
fn a_part_removed_leaves_the_argument_that_does_not_read_it() {
    gives(
        "use core\n\nfn f(xs: [f64], x: f64) -> (n: [f64], y: f64) {\n    n, top = for v in xs {\n        w = core.abs(v)\n        collect w\n        last w\n    }\n    s = core.add(after: top, b: top, a: x)\n    y = s\n}\n",
        remove("n", "last top"),
        "use core\n\nfn f(xs: [f64], x: f64) -> (n: [f64], y: f64) {\n    n = for v in xs {\n        w = core.abs(v)\n        collect w\n    }\n    s = core.add(a: x)\n    y = s\n}\n",
    );
}

/// An error category is no value (R-1): the output `power` goes with its `collect`, and `power.overload` stays. Nothing binds
/// `power` any more, so `made` waits for no line (spec 5.2).
#[test]
fn a_part_removed_leaves_the_category_of_its_name() {
    gives(
        "use core
use errors

fn f(xs: [f64]) -> (made: error, n: [f64], y: [f64]) {
    n, power = for v in xs {
        w = core.abs(v)
        collect v
        collect w
    }
    made = errors.make(power.overload)
    y = power
}
",
        remove("n", "collect power"),
        "use core
use errors

fn f(xs: [f64]) -> (made: error, n: [f64], y: [f64]) {
    made = errors.make(power.overload)
    n = for v in xs {
        w = core.abs(v)
        collect v
    }
    y = ?
}
",
    );
}

/// The carry `V` hides the outer `V` from the unit `[V]` (R-3). Without it, the loop would wait for the outer line by that name
/// (spec 5.2), and that line waits for the loop.
#[test]
fn a_carry_removed_that_hides_an_outer_value_from_a_unit_is_a_cycle() {
    let before = "use core

fn f(xs: [f64]) -> (w: f64) {
    acc, y = for x in xs, carry V = 0.0 {
        u = core.with_unit(x, [V])
        t = core.unitless(u, [V])
        next V = t
        last t
    }
    V = core.abs(y)
    w = core.abs(V)
}
";
    let refused = run(before, remove("acc", "carry V")).map(|edited| edited.texts).map_err(|error| (error.code, error.parameter));
    assert_eq!(refused, Err(("wire.cycle", None)));
}

/// `V` and `y`, given by a loop, beside the unit `[V]` (R-5) and the element `y` of the panel (R-1), with a real read of
/// each.
const GIVEN_BESIDE_NAMESAKES: &str = "use core
use ui

fn f(raw: f64, xs: [f64]) -> (seen: f64, v: f64[V], z: f64) {
    V, y = for x in xs {
        collect x
        collect x
    }
    seen = ui.get(y)
    v = core.with_unit(raw, [V])
    z = g(V, y)
}

panel {
    control y: numeric
}
";

#[test]
fn a_part_removed_leaves_the_unit_of_its_name() {
    gives(
        GIVEN_BESIDE_NAMESAKES,
        remove("V", "collect V"),
        "use core
use ui

fn f(raw: f64, xs: [f64]) -> (seen: f64, v: f64[V], z: f64) {
    v = core.with_unit(raw, [V])
    y = for x in xs {
        collect x
    }
    seen = ui.get(y)
    z = g(?, y)
}

panel {
    control y: numeric
}
",
    );
}

/// This test guards against a timeout: with this many, a quadratic cost takes minutes instead of seconds. It asserts no
/// bound on the cost.
#[test]
fn a_part_removed_beside_many_units_of_its_name_is_linear() {
    let many = 100_000;
    let units: String = (0..many).map(|at| format!("    u{at:06} = core.with_unit(raw, [V])\n")).collect();
    let before = format!(
        "use core\n\nfn f(raw: f64, xs: [f64]) -> (z: f64) {{\n    V, y = for x in xs {{\n        collect x\n        collect x\n    }}\n{units}    z = g(V, y)\n}}\n"
    );
    let edited = run(&before, remove("V", "collect V")).unwrap_or_else(|error| panic!("{error:?}"));
    let after = edited.texts.get(FILE).cloned().unwrap_or_default();
    assert_eq!(after.matches("[V]").count(), many);
    assert!(after.contains("    y = for x in xs {\n        collect x\n    }\n") && after.contains("    z = g(?, y)\n"));
}

#[test]
fn a_part_removed_leaves_the_element_of_its_name() {
    gives(
        GIVEN_BESIDE_NAMESAKES,
        remove("V", "collect y"),
        "use core
use ui

fn f(raw: f64, xs: [f64]) -> (seen: f64, v: f64[V], z: f64) {
    V = for x in xs {
        collect x
    }
    seen = ui.get(y)
    v = core.with_unit(raw, [V])
    z = g(V)
}

panel {
    control y: numeric
}
",
    );
}

/// `structure.add_until` and `until` of `structure.remove_part` (commands.md 9.10, spec 6.2): the line goes at the end of
/// the body, where the canonical form puts it (5.2), a hole without a value; a `loop`, a `for parallel` and a `for` that has
/// one are `params.invalid`. Each text written by hand.
#[test]
fn a_for_takes_one_until() {
    let add =
        |structure: &str, value: Option<&str>| Op::StructureAddUntil { file: FILE.to_owned(), structure: owned(structure), value: value.map(owned) };
    let each = "fn f(xs: [bool]) -> () {\n    #l: _ = for v in xs {}\n}\n";
    let holed = "fn f(xs: [bool]) -> () {\n    #l: _ = for v in xs {\n        until ?\n    }\n}\n";
    gives(each, add("#l", None), holed);
    let stops = "fn f(xs: [bool]) -> () {\n    #l: _ = for v in xs {\n        until v\n    }\n}\n";
    gives(each, add("#l", Some("v")), stops);
    let gathers = "fn f(xs: [bool]) -> () {\n    #l: a = for v in xs {\n        collect v\n    }\n}\n";
    gives(gathers, add("#l", Some("v")), "fn f(xs: [bool]) -> () {\n    #l: a = for v in xs {\n        collect v\n        until v\n    }\n}\n");
    refused(each, add("#l", Some("nothing")), "edit.unknown", "value");
    refused(gathers, add("#l", Some("a")), "wire.cycle", "value");
    refused(stops, add("#l", Some("v")), "params.invalid", "structure");
    refused(LOOP, add("#l", None), "params.invalid", "structure");
    refused("fn f(xs: [bool]) -> () {\n    #l: _ = for parallel v in xs {}\n}\n", add("#l", None), "params.invalid", "structure");
    // `remove_part` takes it away again; a `loop` keeps its own.
    gives(stops, remove("#l", "until"), each);
    gives(holed, remove("#l", "until"), each);
    refused(each, remove("#l", "until"), "edit.unknown", "part");
    refused(LOOP, remove("#l", "until"), "params.invalid", "part");
    // Its wire goes with its routes (spec 11): the part inside, `stop -> k`, and, read nowhere else in the body, the part
    // outside, `stop -> k.stop`.
    let routed = "fn g(xs: [f64], stop: bool) -> (k: [f64]) {\n    k = for x in xs {\n        collect x\n        until stop\n    }\n}\n\nlayout {\n    wire stop -> k via (100, 200)\n    wire stop -> k.stop via (50, 60)\n}\n";
    gives(routed, remove("k", "until"), "fn g(xs: [f64], stop: bool) -> (k: [f64]) {\n    k = for x in xs {\n        collect x\n    }\n}\n");
    // A `collect` of the same value keeps them: the entry without a terminal may be its route, and the value still crosses.
    let kept = "fn g(stop: bool) -> (k: [bool]) {\n    k = for i in 0..3 {\n        collect stop\n        until stop\n    }\n}\n\nlayout {\n    wire stop -> k via (100, 200)\n    wire stop -> k.stop via (50, 60)\n}\n";
    gives(
        kept,
        remove("k", "until"),
        "fn g(stop: bool) -> (k: [bool]) {\n    k = for i in 0..3 {\n        collect stop\n    }\n}\n\nlayout {\n    wire stop -> k via (100, 200)\n    wire stop -> k.stop via (50, 60)\n}\n",
    );
    // A `for` with an `until` does not become parallel (commands.md 6.7, `structure.set_option`).
    let set = Op::StructureSetOption { file: FILE.to_owned(), structure: owned("#l"), option: StructureOption::Parallel, on: true };
    refused(stops, set, "params.invalid", "on");
}

#[test]
fn an_arm_goes_with_its_nodes() {
    let before = "use core\n\nfn f(n: i32, x: f64) -> (y: f64) {\n    y = match n {\n        1 => {\n            d = core.abs(x)\n            yield d\n        }\n        _ => yield x\n    }\n}\n\nlayout {\n    node d at (10, 10)\n}\n";
    gives(before, remove("y", "1"), "use core\n\nfn f(n: i32, x: f64) -> (y: f64) {\n    y = match n {\n        _ => yield x\n    }\n}\n");
    refused("fn f(n: i32) -> () {\n    #m: _ = match n {\n        _ => {\n        }\n    }\n}\n", remove("#m", "_"), "params.invalid", "part");
}

#[test]
fn an_option_is_one_of_its_kind_of_loop() {
    let set = |structure: &str, option: StructureOption, on: bool| Op::StructureSetOption {
        file: FILE.to_owned(),
        structure: owned(structure),
        option,
        on,
    };
    gives(
        LOOP,
        set("#l", StructureOption::ContinueOnError, true),
        "fn f(x: f64) -> () {\n    #l: _ = loop continue_on_error {\n        until ?\n    }\n}\n",
    );
    let each = "fn f(xs: [f64]) -> () {\n    #l: _ = for v in xs {}\n}\n";
    gives(each, set("#l", StructureOption::Parallel, true), "fn f(xs: [f64]) -> () {\n    #l: _ = for parallel v in xs {}\n}\n");
    refused(each, set("#l", StructureOption::ContinueOnError, true), "params.invalid", "option");
    refused(LOOP, set("#l", StructureOption::Parallel, true), "params.invalid", "option");
    refused(
        "fn f(xs: [f64]) -> () {\n    #l: a = for v in xs, carry a = 0 {}\n}\n",
        set("#l", StructureOption::Parallel, true),
        "params.invalid",
        "on",
    );
}

#[test]
fn a_loop_keeps_its_place_when_its_first_output_changes() {
    // Spec 11: a node is named by the name of its line; a carry before the `collect` gives the line another name, and
    // its entry follows it. A wire entry from the value `n` names the value, which stays.
    let before = "use core\n\nfn f(xs: [f64]) -> (y: [f64]) {\n    n = for v in xs {\n        w = core.abs(v)\n        collect w\n    }\n    s = core.add()\n    y = n\n}\n\nlayout {\n    node n at (40, 80)\n}\n";
    gives(
        before,
        through("w", "s.a", Some(Through::All(Passage::Carry))),
        "use core\n\nfn f(xs: [f64]) -> (y: [f64]) {\n    w2, n = for v in xs, carry w2: f64 = ? {\n        w = core.abs(v)\n        next w2 = w\n        collect w\n    }\n    s = core.add(w2)\n    y = n\n}\n\nlayout {\n    node w2 at (40, 80)\n}\n",
    );
    // Removing the first output: the entry follows the next one.
    let two = "fn f(xs: [f64]) -> () {\n    a, b = for v in xs, carry a = 0 {\n        collect v\n    }\n}\n\nlayout {\n    node a at (40, 80)\n}\n";
    gives(
        two,
        remove("a", "carry a"),
        "fn f(xs: [f64]) -> () {\n    b = for v in xs {\n        collect v\n    }\n}\n\nlayout {\n    node b at (40, 80)\n}\n",
    );
}

#[test]
fn through_takes_out_the_value_that_its_wire_names() {
    // R-3: a line of the loop body hides the input `w`; without `through` the reader sees the input, with it the value
    // inside the loop is meant.
    let hidden = "use core\n\nfn f(xs: [f64], w: f64) -> (y: f64) {\n    _ = for v in xs {\n        w = core.abs(v)\n    }\n    s = core.add()\n    y = s\n}\n";
    gives(
        hidden,
        through("w", "s.a", Some(Through::All(Passage::Carry))),
        "use core\n\nfn f(xs: [f64], w: f64) -> (y: f64) {\n    w2 = for v in xs, carry w2: f64 = ? {\n        w = core.abs(v)\n        next w2 = w\n    }\n    s = core.add(w2)\n    y = s\n}\n",
    );
    // `node.output` by a label: the output gets its name where it is (N-14, `sum` for `core.add`), then the loop takes
    // it out, a carry without a type when the check does not know it.
    let labelled = "use core\n\nfn f(xs: [f64]) -> (y: f64) {\n    _ = for v in xs {\n        #a: _ = core.add(v, 1.0)\n    }\n    s = core.add()\n    y = s\n}\n";
    gives(
        labelled,
        through("#a.result", "s.a", Some(Through::All(Passage::Carry))),
        "use core\n\nfn f(xs: [f64]) -> (y: f64) {\n    sum2 = for v in xs, carry sum2 = ? {\n        #a: sum = core.add(v, 1.0)\n        next sum2 = sum\n    }\n    s = core.add(sum2)\n    y = s\n}\n",
    );
    // An order wire does not leave a structure (R-17).
    refused(FOR, through("w", "s.after", Some(Through::All(Passage::Carry))), "wire.out_of_scope", "through");
}

#[test]
fn a_part_that_reads_what_its_loop_makes_is_a_cycle() {
    let before = "fn f(xs: [f64]) -> () {\n    #l: a, b = for v in xs, carry a = 0 {\n        collect v\n    }\n}\n";
    refused(before, Op::StructureAddClause { file: FILE.to_owned(), structure: owned("#l"), over: owned("b"), name: None }, "wire.cycle", "over");
    refused(before, add_carry_to("#l", "c", Some("a")), "wire.cycle", "initial");
    refused(
        before,
        Op::StructureAddCollect { file: FILE.to_owned(), structure: owned("#l"), value: owned("b"), name: None, y: None },
        "wire.cycle",
        "value",
    );
}

fn add_carry_to(structure: &str, name: &str, initial: Option<&str>) -> Op {
    Op::StructureAddCarry { file: FILE.to_owned(), structure: owned(structure), name: owned(name), initial: initial.map(owned), ty: None }
}

#[test]
fn a_handle_takes_and_loses_arms_as_a_match_does() {
    let before = "fn f(e: error) -> () {\n    #h: _ = handle e {\n        ok => {\n        }\n        _ => {\n        }\n    }\n}\n";
    let edited = gives(
        before,
        Op::StructureAddArm { file: FILE.to_owned(), structure: owned("#h"), patterns: owned("io.timeout(err)") },
        "fn f(e: error) -> () {\n    #h: _ = handle e {\n        ok => {\n        }\n        io.timeout(err) => {\n        }\n        _ => {\n        }\n    }\n}\n",
    );
    assert_eq!(edited.names.get("arm").map(String::as_str), Some("io.timeout(err)"));
    gives(before, remove("#h", "ok"), "fn f(e: error) -> () {\n    #h: _ = handle e {\n        _ => {\n        }\n    }\n}\n");
}

#[test]
fn a_carry_of_a_type_of_a_library_uses_that_library() {
    let judge = Typed([("d", (TypeKind::Other, "visa.Session"))].into_iter().collect());
    let before =
        text("use core\n\nfn f(xs: [f64]) -> (y: f64) {\n    _ = for v in xs {\n        d = core.abs(v)\n    }\n    s = core.add()\n    y = s\n}\n");
    let mut files = Files::new();
    files.insert(FILE, &before);
    let op = through("d", "s.a", Some(Through::All(Passage::Carry)));
    let edited = apply(&files, &op, &judge, &Limits::default()).unwrap_or_else(|error| panic!("{error:?}"));
    let after = edited.texts.get(FILE).cloned().unwrap_or_default();
    assert!(after.contains("use core\nuse visa\n") && after.contains("carry d2: visa.Session = ?"), "{after}");
}

#[test]
fn node_output_names_a_structure_or_a_constant_and_the_value_it_names() {
    // A structure gives its outputs by their names, a constant its `value` (9.2, the ports of the canvas).
    let before = "use core\n\nfn f(xs: [f64]) -> (y: f64) {\n    k = 1.0\n    n = for v in xs {\n        #r: _ = core.add(v, 1.0)\n        collect v\n    }\n    s = core.add()\n    y = s\n}\n";
    gives(
        before,
        through("k.value", "s.a", None),
        "use core\n\nfn f(xs: [f64]) -> (y: f64) {\n    k = 1.0\n    n = for v in xs {\n        #r: _ = core.add(v, 1.0)\n        collect v\n    }\n    s = core.add(k)\n    y = s\n}\n",
    );
    refused(before, through("n.nothing", "s.a", None), "edit.unknown", "from");
    // Inside the loop, without `through`: out of scope, never another value of its name.
    refused(before, through("#r.result", "s.a", None), "wire.out_of_scope", "from");
}

// `structure.set_passage` (#215, decision of the owner of 2026-11-18): each expected text is written by hand from
// commands.md 6.7 (the part keeps its output and its place: `next x = v` becomes `collect v` where it was, and back),
// spec 6.2 (outputs: the carries, then the `collect` and `last` lines in their written order) and 5.2 (canonical form:
// ordinary lines by name, then `next`, then `collect` and `last`, then `until`). The types come from the judge above:
// `peak` is an `f64`, `peaks` an `[f64]`, `fault` an `error`.

fn set_passage(structure: &str, part: &str, to: Passage) -> Op {
    Op::StructureSetPassage { file: FILE.to_owned(), structure: owned(structure), part: owned(part), to }
}

#[test]
fn a_carry_becomes_a_collect_or_a_last_in_the_place_of_its_next() {
    let before = "use core\n\nfn f(xs: [f64]) -> (y: [f64]) {\n    #l: a, b = for v in xs, carry a = 0.0 {\n        s = core.abs(v)\n        next a = s\n        collect v\n    }\n    y = a\n}\n";
    let edited = gives(
        before,
        set_passage("#l", "carry a", Passage::Collect),
        "use core\n\nfn f(xs: [f64]) -> (y: [f64]) {\n    #l: a, b = for v in xs {\n        s = core.abs(v)\n        collect s\n        collect v\n    }\n    y = a\n}\n",
    );
    assert_eq!(edited.names.get("output").map(String::as_str), Some("a"));
    gives(
        before,
        set_passage("#l", "carry a", Passage::Last),
        "use core\n\nfn f(xs: [f64]) -> (y: [f64]) {\n    #l: a, b = for v in xs {\n        s = core.abs(v)\n        last s\n        collect v\n    }\n    y = a\n}\n",
    );
    // A node that binds `next a`: its value is named after the carry (N-14), and the new line reads it.
    gives(
        "use core\n\nfn f(xs: [f64]) -> () {\n    #l: a, b = for v in xs, carry a = 0.0 {\n        next a = core.abs(v)\n        collect v\n    }\n}\n",
        set_passage("#l", "carry a", Passage::Last),
        "use core\n\nfn f(xs: [f64]) -> () {\n    #l: a, b = for v in xs {\n        a2 = core.abs(v)\n        last a2\n        collect v\n    }\n}\n",
    );
    // No `next` yet: a hole, before the `until`.
    gives(
        "fn f(x: f64) -> () {\n    #l: a = loop carry a = 0.0 {\n        until ?\n    }\n}\n",
        set_passage("#l", "carry a", Passage::Collect),
        "fn f(x: f64) -> () {\n    #l: a = loop {\n        collect ?\n        until ?\n    }\n}\n",
    );
}

#[test]
fn a_carry_that_its_body_reads_stays_a_carry() {
    let before = "use core\n\nfn f(xs: [f64]) -> () {\n    #l: a = for v in xs, carry a = 0.0 {\n        next a = core.add(a, v)\n    }\n}\n";
    let error = refused(before, set_passage("#l", "carry a", Passage::Collect), "params.invalid", "part");
    assert!(error.message.contains("`a`"), "{error:?}");
    let until = "fn f(x: f64) -> () {\n    #l: a = loop carry a = false {\n        next a = true\n        until a\n    }\n}\n";
    refused(until, set_passage("#l", "carry a", Passage::Last), "params.invalid", "part");
}

/// An error category does not read the carry of its name (R-1), so the body does not hold it back.
#[test]
fn a_carry_beside_the_category_of_its_name_becomes_a_collect() {
    gives(
        "use core
use errors

fn f(xs: [f64]) -> (y: [f64]) {
    #l: power = for v in xs, carry power = 0.0 {
        e = errors.make(power.overload)
        s = core.abs(v)
        next power = s
    }
    y = power
}
",
        set_passage("#l", "carry power", Passage::Collect),
        "use core
use errors

fn f(xs: [f64]) -> (y: [f64]) {
    #l: power = for v in xs {
        e = errors.make(power.overload)
        s = core.abs(v)
        collect s
    }
    y = power
}
",
    );
}

#[test]
fn a_collect_and_a_last_change_their_word() {
    let before = "fn f(xs: [f64]) -> () {\n    #l: a, b = for v in xs, carry a = 0 {\n        collect v\n    }\n}\n";
    let after = "fn f(xs: [f64]) -> () {\n    #l: a, b = for v in xs, carry a = 0 {\n        last v\n    }\n}\n";
    gives(before, set_passage("#l", "collect b", Passage::Last), after);
    gives(after, set_passage("#l", "last b", Passage::Collect), before);
    // In a `for parallel` too.
    let parallel = "fn f(xs: [f64]) -> () {\n    #l: b = for parallel v in xs {\n        collect v\n    }\n}\n";
    gives(
        parallel,
        set_passage("#l", "collect b", Passage::Last),
        "fn f(xs: [f64]) -> () {\n    #l: b = for parallel v in xs {\n        last v\n    }\n}\n",
    );
}

#[test]
fn a_collect_or_a_last_becomes_a_carry_of_the_type_of_its_value() {
    // A `last` of an `f64`: `carry peak: f64 = ?`, its line `next peak = v`.
    gives(
        "fn f(xs: [f64]) -> (y: f64) {\n    #l: peak = for v in xs {\n        last v\n    }\n    y = peak\n}\n",
        set_passage("#l", "last peak", Passage::Carry),
        "fn f(xs: [f64]) -> (y: f64) {\n    #l: peak = for v in xs, carry peak: f64 = ? {\n        next peak = v\n    }\n    y = peak\n}\n",
    );
    // A `collect` gives an `[f64]`: the carry holds one `f64`.
    gives(
        "fn f(xs: [f64]) -> () {\n    #l: a, peaks = for v in xs, carry a = 0 {\n        collect v\n    }\n}\n",
        set_passage("#l", "collect peaks", Passage::Carry),
        "fn f(xs: [f64]) -> () {\n    #l: a, peaks = for v in xs, carry a = 0, carry peaks: f64 = ? {\n        next peaks = v\n    }\n}\n",
    );
    // An `error` starts from `none`.
    gives(
        "fn f(e: error) -> () {\n    #l: fault = loop {\n        last e\n        until ?\n    }\n}\n",
        set_passage("#l", "last fault", Passage::Carry),
        "fn f(e: error) -> () {\n    #l: fault = loop carry fault = none {\n        next fault = e\n        until ?\n    }\n}\n",
    );
    // A type that the check does not know: none on the line. The output moves after the other carries, before the
    // `collect` lines (spec 6.2).
    gives(
        "fn f(xs: [f64]) -> () {\n    #l: a, b, c = for v in xs, carry a = 0 {\n        collect v\n        last v\n    }\n}\n",
        set_passage("#l", "last c", Passage::Carry),
        "fn f(xs: [f64]) -> () {\n    #l: a, c, b = for v in xs, carry a = 0, carry c = ? {\n        next c = v\n        collect v\n    }\n}\n",
    );
}

#[test]
fn set_passage_refuses_what_it_cannot_change() {
    let parallel = "fn f(xs: [f64]) -> () {\n    #l: b = for parallel v in xs {\n        collect v\n    }\n}\n";
    refused(parallel, set_passage("#l", "collect b", Passage::Carry), "params.invalid", "to");
    let before = "fn f(xs: [f64]) -> () {\n    #l: a, b = for v in xs, carry a = 0 {\n        collect v\n    }\n}\n";
    refused(before, set_passage("#l", "collect b", Passage::Collect), "params.invalid", "to");
    refused(before, set_passage("#l", "carry a", Passage::Carry), "params.invalid", "to");
    refused(before, set_passage("#l", "in v", Passage::Collect), "params.invalid", "part");
    refused(before, set_passage("#l", "carry b", Passage::Collect), "edit.unknown", "part");
    refused(before, set_passage("#l", "last b", Passage::Carry), "edit.unknown", "part");
}

#[test]
fn set_passage_forgets_the_route_of_the_input_that_goes() {
    // `wire s -> #l.a` is the wire to `next a` (spec 11): it goes with the carry; the node keeps its place.
    let before = "use core\n\nfn f(xs: [f64]) -> (y: [f64]) {\n    #l: a = for v in xs, carry a = 0.0 {\n        s = core.abs(v)\n        next a = s\n    }\n    y = a\n}\n\nlayout {\n    node #l at (40, 80)\n    wire s -> #l.a via (60, 10)\n}\n";
    let after = "use core\n\nfn f(xs: [f64]) -> (y: [f64]) {\n    #l: a = for v in xs {\n        s = core.abs(v)\n        collect s\n    }\n    y = a\n}\n\nlayout {\n    node #l at (40, 80)\n}\n";
    gives(before, set_passage("#l", "carry a", Passage::Collect), after);
    // And back: `wire s -> #l`, to the `collect`, goes; the carry starts from a hole, without a type here.
    let collected = "use core\n\nfn f(xs: [f64]) -> (y: [f64]) {\n    #l: a = for v in xs {\n        s = core.abs(v)\n        collect s\n    }\n    y = a\n}\n\nlayout {\n    node #l at (40, 80)\n    wire s -> #l via (60, 10)\n}\n";
    gives(
        collected,
        set_passage("#l", "collect a", Passage::Carry),
        "use core\n\nfn f(xs: [f64]) -> (y: [f64]) {\n    #l: a = for v in xs, carry a = ? {\n        s = core.abs(v)\n        next a = s\n    }\n    y = a\n}\n\nlayout {\n    node #l at (40, 80)\n}\n",
    );
}

#[test]
fn set_passage_after_the_review() {
    // A labelled `next` line: a `collect` takes no label (spec 5.1), so the label goes, from `layout` too.
    gives(
        "use core\n\nfn f(xs: [f64]) -> () {\n    #l: a = for v in xs, carry a = 0.0 {\n        s = core.abs(v)\n        #n: next a = s\n    }\n}\n\nlayout {\n    node #n at (10, 10)\n}\n",
        set_passage("#l", "carry a", Passage::Collect),
        "use core\n\nfn f(xs: [f64]) -> () {\n    #l: a = for v in xs {\n        s = core.abs(v)\n        collect s\n    }\n}\n",
    );
    // A carry named as a value of the body, or as a clause, would be defined twice there.
    let twice = "use core\n\nfn f(xs: [f64]) -> () {\n    #l: w = for v in xs {\n        w = core.abs(v)\n        last w\n    }\n}\n";
    refused(twice, set_passage("#l", "last w", Passage::Carry), "params.invalid", "part");
    let clause = "fn f(xs: [f64]) -> () {\n    #l: v = for v in xs {\n        last v\n    }\n}\n";
    refused(clause, set_passage("#l", "last v", Passage::Carry), "params.invalid", "part");
    // The route of the wire from an `in` clause to the `collect` goes too.
    gives(
        "fn f(xs: [f64]) -> () {\n    #l: b = for v in xs {\n        collect v\n    }\n}\n\nlayout {\n    node #l at (40, 80)\n    wire v -> #l via (61, 11)\n}\n",
        set_passage("#l", "collect b", Passage::Carry),
        "fn f(xs: [f64]) -> () {\n    #l: b = for v in xs, carry b = ? {\n        next b = v\n    }\n}\n\nlayout {\n    node #l at (40, 80)\n}\n",
    );
    // The part is found before `to` is judged.
    let parallel = "fn f(xs: [f64]) -> () {\n    #l: b = for parallel v in xs {\n        collect v\n    }\n}\n";
    refused(parallel, set_passage("#l", "collect zzz", Passage::Carry), "edit.unknown", "part");
    refused(parallel, set_passage("#l", "carry zzz", Passage::Carry), "edit.unknown", "part");
}

#[test]
fn set_passage_after_the_code_review() {
    // A carry and its output may have two names (spec 6.2): the output keeps its own, and `names.output` gives it.
    let edited = gives(
        "use core\n\nfn f(xs: [f64]) -> () {\n    #l: t = for v in xs, carry a = 0.0 {\n        next a = core.abs(v)\n    }\n}\n",
        set_passage("#l", "carry a", Passage::Collect),
        "use core\n\nfn f(xs: [f64]) -> () {\n    #l: t = for v in xs {\n        a2 = core.abs(v)\n        collect a2\n    }\n}\n",
    );
    assert_eq!(edited.names.get("output").map(String::as_str), Some("t"));
    // Two `next` lines for one carry, which `check` refuses (R-6): one first.
    let twice = "fn f(xs: [f64]) -> () {\n    #l: a = for v in xs, carry a = 0.0 {\n        next a = v\n        next a = 1.0\n    }\n}\n";
    refused(twice, set_passage("#l", "carry a", Passage::Collect), "params.invalid", "part");
    // `v` reaches the loop by a `last` too: the entry without a terminal may be its route, and stays.
    gives(
        "fn f(xs: [f64]) -> () {\n    #l: b, c = for v in xs {\n        collect v\n        last v\n    }\n}\n\nlayout {\n    node #l at (40, 80)\n    wire v -> #l via (61, 11)\n}\n",
        set_passage("#l", "collect b", Passage::Carry),
        "fn f(xs: [f64]) -> () {\n    #l: b, c = for v in xs, carry b = ? {\n        next b = v\n        last v\n    }\n}\n\nlayout {\n    node #l at (40, 80)\n    wire v -> #l via (61, 11)\n}\n",
    );
}

// structure.add_yield (#380). Each expected text is written by hand from commands.md 6.7 (`structure.add_yield`, "Out of
// an arm", "Into a structure that gives nothing"), 9.1 (a hole for each other arm), spec 6.1 (a `yield` of several values
// in parentheses, one value bare; an arm that holds only its `yield` on one line, as the test of #379 writes it) and N-14
// (`d2`, `x2`; `value` for a constant).

fn add_yield(structure: &str, arm: &str, value: &str, name: Option<&str>) -> Op {
    Op::StructureAddYield { file: FILE.to_owned(), structure: owned(structure), arm: owned(arm), value: owned(value), name: name.map(owned), y: None }
}

const GIVES: &str = "use core\n\nfn f(n: i32, x: f64) -> (y: f64) {\n    #m: y = match n {\n        1 => {\n            d = core.abs(x)\n            yield d\n        }\n        _ => yield x\n    }\n}\n";

#[test]
fn a_yield_adds_an_output_after_the_others() {
    let edited = gives(
        GIVES,
        add_yield("#m", "1", "d", None),
        "use core\n\nfn f(n: i32, x: f64) -> (y: f64) {\n    #m: y, d2 = match n {\n        1 => {\n            d = core.abs(x)\n            yield (d, d)\n        }\n        _ => yield (x, ?)\n    }\n}\n",
    );
    assert_eq!(edited.names.get("output").map(String::as_str), Some("d2"));
    // `name` names it; a value from outside that the arm sees, the input `x`; the arm `_` by its pattern.
    let edited = gives(
        GIVES,
        add_yield("#m", "_", "x", Some("level")),
        "use core\n\nfn f(n: i32, x: f64) -> (y: f64) {\n    #m: y, level = match n {\n        1 => {\n            d = core.abs(x)\n            yield (d, ?)\n        }\n        _ => yield (x, x)\n    }\n}\n",
    );
    assert_eq!(edited.names.get("output").map(String::as_str), Some("level"));
    // A constant, named `value`.
    gives(
        GIVES,
        add_yield("#m", "1", "2.5 V", None),
        "use core\n\nfn f(n: i32, x: f64) -> (y: f64) {\n    #m: y, value = match n {\n        1 => {\n            d = core.abs(x)\n            yield (d, 2.5 V)\n        }\n        _ => yield (x, ?)\n    }\n}\n",
    );
}

#[test]
fn a_yield_is_the_first_output_of_a_structure_that_gives_nothing() {
    let before = "fn f(ok: bool, x: f64) -> () {\n    #m: _ = match ok {\n        true => {\n        }\n        false => {\n        }\n    }\n}\n\nlayout {\n    node #m at (10, 10)\n}\n";
    let edited = gives(
        before,
        add_yield("#m", "false", "x", None),
        "fn f(ok: bool, x: f64) -> () {\n    #m: x2 = match ok {\n        true => yield ?\n        false => yield x\n    }\n}\n\nlayout {\n    node #m at (10, 10)\n}\n",
    );
    assert_eq!(edited.names.get("output").map(String::as_str), Some("x2"));
    // A `handle`, its arm `_`, a constant.
    gives(
        "fn f(e: error) -> () {\n    #h: _ = handle e {\n        ok => {\n        }\n        _ => {\n        }\n    }\n}\n",
        add_yield("#h", "_", "1.5", None),
        "fn f(e: error) -> () {\n    #h: value = handle e {\n        ok => yield ?\n        _ => yield 1.5\n    }\n}\n",
    );
}

#[test]
fn a_yield_refuses_what_the_arm_cannot_give() {
    // A name taken in the function, as `structure.add_collect` judges it.
    refused(GIVES, add_yield("#m", "1", "d", Some("x")), "name.taken", "name");
    refused(GIVES, add_yield("#m", "1", "d", Some("2x")), "name.invalid", "name");
    // A value of the other arm: the structure would read its own output, as `wire.connect` says it.
    refused(GIVES, add_yield("#m", "_", "d", None), "wire.cycle", "value");
    // The output of the structure, and a value that depends on it.
    refused(GIVES, add_yield("#m", "_", "y", None), "wire.cycle", "value");
    let after = "use core\n\nfn f(n: i32, x: f64) -> (y: f64) {\n    #m: y = match n {\n        1 => yield 1.0\n        _ => yield x\n    }\n    z = core.abs(y)\n}\n";
    refused(after, add_yield("#m", "1", "z", None), "wire.cycle", "value");
    refused(GIVES, add_yield("#m", "1", "nothing", None), "edit.unknown", "value");
    // A path that reads a value is no constant (commands.md 6.7, `structure.add_yield`).
    refused(GIVES, add_yield("#m", "1", "x.volts", None), "params.invalid", "value");
    // `d` is a node: `d.volts` names an output it does not have.
    refused(GIVES, add_yield("#m", "1", "d.volts", None), "edit.unknown", "value");
    refused(GIVES, add_yield("#m", "2", "x", None), "edit.unknown", "arm");
    refused(LOOP, add_yield("#l", "_", "x", None), "params.invalid", "structure");
    refused(GIVES, add_yield("#nothing", "_", "x", None), "edit.unknown", "structure");
}

/// R-3: the line `a` of the arm hides the outer `a`, which `@6.result` names (line 6 is the first of the body): the arm
/// cannot see it.
#[test]
fn a_yield_refuses_a_value_that_a_name_of_the_arm_hides() {
    let before = "use core\n\nfn f(n: i32, x: f64) -> (y: f64) {\n    a = core.abs(x)\n    #m: y = match n {\n        1 => {\n            a = core.abs(x)\n            yield a\n        }\n        _ => yield a\n    }\n}\n";
    refused(before, add_yield("#m", "1", "@6.result", None), "wire.out_of_scope", "value");
    // The other arm sees it.
    gives(
        before,
        add_yield("#m", "_", "@6.result", None),
        "use core\n\nfn f(n: i32, x: f64) -> (y: f64) {\n    a = core.abs(x)\n    #m: y, a2 = match n {\n        1 => {\n            a = core.abs(x)\n            yield (a, ?)\n        }\n        _ => yield (a, a)\n    }\n}\n",
    );
}

/// `value.rename` of a notifier that an arm of an `events` names renames the source of that arm (spec 6.5): no operand
/// holds it, and it would name nothing.
#[test]
fn a_notifier_renamed_is_renamed_in_the_source_of_its_arm() {
    super::gives(
        "use notifier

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
",
        Op::ValueRename { file: FILE.to_owned(), value: "quit".to_owned(), name: "done".to_owned() },
        "use notifier

fn f() -> (y: bool) {
    done = notifier.new(initial: false)
    y = events {
        done(q) => yield q
        stop => yield true
    }
}

panel {
    control stop: button
}
",
    );
}

/// The variants of an enumeration of another library come with its `use`, and a value named after the library takes another
/// name (commands.md 9.2 and 9.11, R-1), as a constant of that enumeration does.
#[test]
fn a_pattern_of_an_enumeration_of_a_library_brings_its_use() {
    let before = "fn f(bits: serial.StopBits) -> () {\n    #m: _ = match bits {\n        _ => {\n        }\n    }\n    serial = 2\n}\n";
    let first = Op::StructureSetPatterns { file: FILE.to_owned(), structure: owned("#m"), arm: owned("_"), patterns: owned("serial.StopBits.One") };
    let edited = super::run(&text(before), first).unwrap_or_else(|error| panic!("{error:?}"));
    let after = "use serial\n\nfn f(bits: serial.StopBits) -> () {\n    #m: _ = match bits {\n        serial.StopBits.One => {\n        }\n    }\n    serial2 = 2\n}\n";
    assert_eq!(edited.texts.get(FILE), Some(&text(after)));
    assert_eq!(edited.renamed.iter().map(|renamed| (renamed.from.as_str(), renamed.to.as_str())).collect::<Vec<_>>(), [("serial", "serial2")]);
    let second = Op::StructureAddArm { file: FILE.to_owned(), structure: owned("#m"), patterns: owned("serial.StopBits.Two") };
    // The import is there: nothing else changes.
    let edited = super::run(&text(after), second.clone()).unwrap_or_else(|error| panic!("{error:?}"));
    let both = after.replace("    }\n    serial2", "        serial.StopBits.Two => {\n        }\n    }\n    serial2");
    assert_eq!(edited.texts.get(FILE), Some(&text(&both)));
    // `structure.add_arm` alone brings it too, before the `_` that takes the rest.
    let edited = super::run(&text(before), second).unwrap_or_else(|error| panic!("{error:?}"));
    let added = "use serial\n\nfn f(bits: serial.StopBits) -> () {\n    #m: _ = match bits {\n        serial.StopBits.Two => {\n        }\n        _ => {\n        }\n    }\n    serial2 = 2\n}\n";
    assert_eq!(edited.texts.get(FILE), Some(&text(added)));
}

/// The names that a pattern binds come before those of the values renamed for its library (commands.md 9.2, R-1, R-3).
#[test]
fn what_a_pattern_binds_is_not_the_name_of_its_library_nor_hidden_by_it() {
    let before =
        "fn f(x: file.Frame) -> () {\n    #m: _ = match x {\n        _ => {\n            a = core.abs(serial)\n        }\n    }\n    serial = 2\n}\n";
    let set = |patterns: &str| Op::StructureSetPatterns { file: FILE.to_owned(), structure: owned("#m"), arm: owned("_"), patterns: owned(patterns) };
    // Read outside as `serial`, the value becomes `serial3`: the pattern takes `serial2`.
    let edited = super::run(&text(before), set("serial.StopBits.One(serial2)")).unwrap_or_else(|error| panic!("{error:?}"));
    let after = "use serial\n\nfn f(x: file.Frame) -> () {\n    serial3 = 2\n    #m: _ = match x {\n        serial.StopBits.One(serial2) => {\n            a = core.abs(serial3)\n        }\n    }\n}\n";
    assert_eq!(edited.texts.get(FILE), Some(&text(after)));
    // Bound by the pattern itself, the name of the library is refused, and nothing is written.
    let add = Op::StructureAddArm { file: FILE.to_owned(), structure: owned("#m"), patterns: owned("serial.StopBits.One(serial)") };
    for op in [set("serial.StopBits.One(serial)"), add] {
        let error = super::run(&text(&before.replace("core.abs(serial)", "core.abs(1)")), op).map(|edited| edited.texts);
        assert_eq!(error.map_err(|error| (error.code, error.parameter)), Err(("name.taken", Some("patterns"))));
    }
}

fn inline_carry(structure: &str, carry: &str) -> Op {
    Op::StructureInlineCarry { file: FILE.to_owned(), structure: owned(structure), carry: owned(carry) }
}

/// #808, the example of the issue: what read the carry reads its initial value, the carry, its `next` and its output go.
/// Written by hand from spec 6.2 (a carry, its `next`, its output first among those of the loop) and R-3; the inverse of
/// `structure.add_carry` with the value of its name (#785), which gives the first text back.
#[test]
fn a_carry_inlined_reads_its_initial_value() {
    let plain = "use core\n\nfn f(xs: [f64], k: f64) -> (y: f64) {\n    y = for x in xs {\n        t = core.add(x, k)\n        last t\n    }\n}\n";
    let carried = "use core\n\nfn f(xs: [f64], k: f64) -> (y: f64) {\n    k2, y = for x in xs, carry k = k {\n        t = core.add(x, k)\n        next k = t\n        last t\n    }\n}\n";
    gives(carried, inline_carry("k2", "k"), plain);
    // "Make it a carry", then this command: the first file, byte for byte.
    let made = gives(plain, add_carry_to("y", "k", Some("k")), &carried.replace("        next k = t\n", ""));
    let made = made.texts.get(FILE).cloned().unwrap_or_default();
    let back = super::run(&made, inline_carry("k2", "k")).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(back.texts.get(FILE), Some(&text(plain)));
}

/// Two readers, one in a `match` of the body, and a carry whose name is not that of its initial value: both read `k`. The
/// clause of the loop reads `k` from outside already (spec 6.2), and keeps it.
#[test]
fn every_reader_of_the_carry_reads_its_initial_value() {
    gives(
        "use core\n\nfn f(k: i32) -> (y: i32) {\n    acc, y = for i in 0..k, carry acc = k {\n        t = core.add(i, acc)\n        m = match t {\n            0 => yield acc\n            _ => yield t\n        }\n        next acc = t\n        last m\n    }\n}\n",
        inline_carry("acc", "acc"),
        "use core\n\nfn f(k: i32) -> (y: i32) {\n    y = for i in 0..k {\n        t = core.add(i, k)\n        m = match t {\n            0 => yield k\n            _ => yield t\n        }\n        last m\n    }\n}\n",
    );
    // A field of a value (decision of the owner, 2026-12-20): its readers read the path, and a field of the carry a field of it.
    gives(
        "use core\n\nfn f(xs: [f64], step: Step) -> (y: f64) {\n    lo, y = for x in xs, carry lo = step.low {\n        t = core.add(x, lo)\n        u = core.add(t, lo.margin)\n        next lo = t\n        last u\n    }\n}\n",
        inline_carry("lo", "lo"),
        "use core\n\nfn f(xs: [f64], step: Step) -> (y: f64) {\n    y = for x in xs {\n        t = core.add(x, step.low)\n        u = core.add(t, step.low.margin)\n        last u\n    }\n}\n",
    );
}

/// An error category is no value (R-1): what read the carry `power` reads `k`, and `power.overload` stays.
#[test]
fn a_carry_inlined_leaves_the_category_of_its_name() {
    gives(
        "use core
use errors

fn f(xs: [f64], k: f64) -> (made: error, y: f64) {
    acc, made, y = for x in xs, carry power = k {
        e = errors.make(power.overload)
        t = core.add(x, power)
        next power = t
        last e
        last t
    }
}
",
        inline_carry("acc", "power"),
        "use core
use errors

fn f(xs: [f64], k: f64) -> (made: error, y: f64) {
    made, y = for x in xs {
        e = errors.make(power.overload)
        t = core.add(x, k)
        last e
        last t
    }
}
",
    );
}

/// The unit `[V]` does not read the carry `V` (R-5): a path takes the place of the carry where it is read, and none is asked to
/// stand in the brackets.
#[test]
fn a_carry_that_starts_from_a_field_leaves_the_unit_of_its_name() {
    gives(
        "use core

fn f(xs: [f64], step: Step, raw: f64) -> (v: f64[V], y: f64) {
    V2, v, y = for x in xs, carry V = step.low {
        t = core.add(x, V)
        u = core.with_unit(raw, [V])
        next V = t
        last u
        last t
    }
}
",
        inline_carry("V2", "V"),
        "use core

fn f(xs: [f64], step: Step, raw: f64) -> (v: f64[V], y: f64) {
    v, y = for x in xs {
        t = core.add(x, step.low)
        u = core.with_unit(raw, [V])
        last u
        last t
    }
}
",
    );
}

/// A node that binds `next k` itself stays, its value named after the carry (N-14) once the carry and its output are gone;
/// a reader of the output outside is left with a hole, or unwired where the call can leave it out (9.1), never wired to the
/// initial value.
#[test]
fn the_node_of_the_next_stays_and_the_readers_outside_lose_the_output() {
    gives(
        "use core\n\nfn f(xs: [f64], k: f64) -> (z: f64) {\n    k2, y = for x in xs, carry k = k {\n        next k = core.add(x, k)\n        last x\n    }\n    w = core.add(k2, y)\n    z = core.add(y, k2)\n}\n",
        inline_carry("k2", "k"),
        "use core\n\nfn f(xs: [f64], k: f64) -> (z: f64) {\n    y = for x in xs {\n        k2 = core.add(x, k)\n        last x\n    }\n    w = core.add(?, y)\n    z = core.add(y)\n}\n",
    );
}

/// Spec 5.2 orders the lines from the syntax alone, so `[V]` reads `V`, though it is a unit (R-5). The node of the `next` takes
/// a name that the body does not write (N-14): as `V`, it would wait for `u`, which would wait for it.
#[test]
fn the_node_of_the_next_takes_no_name_that_a_unit_or_a_category_of_the_body_has() {
    gives(
        "use core

fn f(xs: [f64], start: f64[V]) -> (y: f64) {
    V, y = for x in xs, carry V = start {
        u = core.with_unit(x, [V])
        t = core.unitless(u, [V])
        next V = core.add(V, u)
        last t
    }
}
",
        inline_carry("V", "V"),
        "use core

fn f(xs: [f64], start: f64[V]) -> (y: f64) {
    y = for x in xs {
        u = core.with_unit(x, [V])
        V2 = core.add(start, u)
        t = core.unitless(u, [V])
        last t
    }
}
",
    );
    // Two categories (R-1), in a structure of the body: `power2`, the next name, is written there too.
    gives(
        "use core
use errors

fn f(xs: [f64], start: f64, on: bool) -> (made: error, y: f64) {
    acc, made, y = for x in xs, carry power = start {
        e, e2 = match on {
            true => {
                a = errors.make(power.overload)
                b = errors.make(power2.overload)
                yield (a, b)
            }
            false => yield (none, none)
        }
        next power = core.add(power, x)
        last e
        last x
    }
}
",
        inline_carry("acc", "power"),
        "use core
use errors

fn f(xs: [f64], start: f64, on: bool) -> (made: error, y: f64) {
    made, y = for x in xs {
        e, e2 = match on {
            true => {
                a = errors.make(power.overload)
                b = errors.make(power2.overload)
                yield (a, b)
            }
            false => yield (none, none)
        }
        power3 = core.add(start, x)
        last e
        last x
    }
}
",
    );
}

/// A carry that starts from a constant (decision of the owner, 2026-12-21): the constant becomes a line before the loop
/// (spec 5.1), named as the carry was, or the first free name when the function has that one (N-14), and its readers read
/// it; a type written on the carry goes, since a named constant takes that of each terminal (spec 5.1).
#[test]
fn a_carry_of_a_constant_becomes_a_named_constant() {
    gives(
        "use core\n\nfn f(xs: [f64]) -> (y: f64) {\n    s, y = for x in xs, carry s = 0.0 {\n        t = core.add(x, s)\n        next s = t\n        last t\n    }\n}\n",
        inline_carry("s", "s"),
        "use core\n\nfn f(xs: [f64]) -> (y: f64) {\n    s = 0.0\n    y = for x in xs {\n        t = core.add(x, s)\n        last t\n    }\n}\n",
    );
    let edited = gives(
        "use core\n\nfn f(xs: [f64], s: f64) -> (y: f64) {\n    s2, y = for x in xs, carry s = 0.0 {\n        t = core.add(x, s)\n        next s = t\n        last t\n    }\n}\n",
        inline_carry("s2", "s"),
        "use core\n\nfn f(xs: [f64], s: f64) -> (y: f64) {\n    s2 = 0.0\n    y = for x in xs {\n        t = core.add(x, s2)\n        last t\n    }\n}\n",
    );
    assert_eq!(edited.names.get("value").map(String::as_str), Some("s2"));
    // A type written on the carry has no place on a named constant (spec 5.1): `core.div` would divide integers, `[]`
    // would have no type (decision of the owner, 2026-12-21).
    for (carry, initial) in [("n: f64", "1"), ("v: [f64]", "[]")] {
        let name = carry.split(':').next().unwrap_or_default();
        let before = format!(
            "use core\n\nfn f(xs: [f64]) -> () {{\n    #l: {name} = for x in xs, carry {carry} = {initial} {{\n        next {name} = {name}\n    }}\n}}\n"
        );
        let error = refused(&before, inline_carry("#l", name), "params.invalid", "carry");
        assert_eq!(
            error.message,
            format!("The carry `{name}` writes its type, which a named constant cannot keep: its readers could read another type")
        );
    }
    // A value of an enumeration is a constant too, not an outer value; the loop, which reads it no more, comes first (spec
    // 5.2: `l` before `v`).
    gives(
        "fn f(n: i32) -> () {\n    #l: v = loop carry v = State.Init {\n        next v = v\n        until true\n    }\n}\n",
        inline_carry("#l", "v"),
        "fn f(n: i32) -> () {\n    #l: _ = loop {\n        until true\n    }\n    v = State.Init\n}\n",
    );
}

/// Greyed in the editor and refused by the command, with the same reason (#808): a carry that starts from a hole, and a
/// reader where a binding of the body hides the name of the initial value (R-3), which it would read instead.
#[test]
fn a_carry_without_an_outer_value_to_read_stays() {
    let hole = "fn f(x: f64) -> () {\n    #l: k = loop carry k: f64 = ? {\n        next k = k\n        until true\n    }\n}\n";
    let error = refused(hole, inline_carry("#l", "k"), "params.invalid", "carry");
    assert_eq!(error.message, "The carry `k` starts from a hole: there is no outer value to read");
    let hidden = |body: &str| {
        format!(
            "use core\n\nfn f(xs: [f64], k: f64) -> (y: f64) {{\n    acc, y = for x in xs, carry acc = k {{\n{body}        next acc = x\n        last x\n    }}\n}}\n"
        )
    };
    let by_a_line = hidden("        k = core.abs(x)\n        t = core.add(acc, k)\n");
    let by_a_clause = hidden("        z = for k in xs {\n            u = core.add(k, acc)\n            last u\n        }\n");
    for before in [&by_a_line, &by_a_clause] {
        let error = refused(before, inline_carry("acc", "acc"), "params.invalid", "carry");
        assert_eq!(error.message, "A reader of the carry `acc` stands where the body binds another `k` (R-3): it would read that one", "{before}");
    }
    // A body that binds `k` where nothing reads the carry hides nothing from it.
    let apart = hidden("        z = for k in xs {\n            last k\n        }\n        t = core.add(acc, z)\n");
    gives(
        &apart,
        inline_carry("acc", "acc"),
        &apart
            .replace("acc, y = for x in xs, carry acc = k {", "y = for x in xs {")
            .replace("        next acc = x\n", "")
            .replace("core.add(acc, z)", "core.add(k, z)"),
    );
    refused(&by_a_line, inline_carry("acc", "sum"), "edit.unknown", "carry");
    refused(MATCH, inline_carry("y", "n"), "params.invalid", "structure");
}

/// After the code review of #808: no comment is lost (spec 5.2), those of a carry that leaves no line included.
#[test]
fn the_comment_of_a_carry_inlined_stays() {
    let before = "use core\n\nfn f(xs: [f64], k: f64) -> (y: f64) {\n    acc, y = for x in xs,\n        // the sum\n        carry acc = k\n    {\n        t = core.add(x, acc)\n        next acc = t\n        last t\n    }\n}\n";
    let edited = run(before, inline_carry("acc", "acc")).unwrap_or_else(|error| panic!("{error:?}"));
    let after = edited.texts.get(FILE).cloned().unwrap_or_default();
    assert!(after.contains("// the sum") && after.contains("t = core.add(x, k)"), "{after}");
}

fn set_carry_type(structure: &str, carry: &str, ty: Option<&str>) -> Op {
    Op::StructureSetCarryType { file: FILE.to_owned(), structure: owned(structure), carry: owned(carry), ty: ty.map(owned) }
}

/// #829: the type on the line of a carry is written, changed and removed (spec 6.2: the type written there, or else that
/// of its initial value). Its `next`, the reader in the body, the output and its reader outside keep their names, so
/// nothing else in the text moves. Written by hand from spec 6.2 and 5.2 (`carry name: type = initial`).
#[test]
fn the_type_of_a_carry_is_written_changed_and_removed() {
    let untyped = "use core\n\nfn f(xs: [f64]) -> (y: f64, s: f64) {\n    acc, y = for x in xs, carry acc = 0 {\n        t = core.add(x, acc)\n        next acc = t\n        last t\n    }\n    s = core.abs(acc)\n}\n";
    let typed = untyped.replace("carry acc = 0", "carry acc: f64 = 0");
    gives(untyped, set_carry_type("acc", "acc", Some("f64")), &typed);
    gives(&typed, set_carry_type("acc", "acc", Some("f64[V]")), &untyped.replace("carry acc = 0", "carry acc: f64[V] = 0"));
    gives(&typed, set_carry_type("acc", "acc", None), untyped);
    // The second carry of a loop, named by its name, not by its output (`total`).
    let two = "fn f(xs: [f64]) -> () {\n    #l: a, total = loop carry a = 0, carry b = 1.0 {\n        until ?\n    }\n}\n";
    gives(two, set_carry_type("#l", "b", Some("f32")), &two.replace("carry b = 1.0", "carry b: f32 = 1.0"));
    // A comment of the clause stays with it (spec 5.2).
    let commented = "fn f(x: f64) -> () {\n    #l: acc = loop\n        // the sum\n        carry acc = x\n    {\n        until ?\n    }\n}\n";
    let edited = run(commented, set_carry_type("#l", "acc", Some("f64"))).unwrap_or_else(|error| panic!("{error:?}"));
    let after = edited.texts.get(FILE).cloned().unwrap_or_default();
    assert!(after.contains("// the sum") && after.contains("carry acc: f64 = x"), "{after}");
}

/// A type of a library brings its `use`, as `structure.add_carry` does, and a value named after that library takes a
/// suffix (N-14, commands.md 9.2), as in `a_carry_of_a_type_of_a_library_renames_a_value_named_after_it_but_not_its_own_name`;
/// a library named inside an array type too.
#[test]
fn a_carry_typed_with_a_type_of_a_library_uses_that_library() {
    let named = "fn f(x: f64) -> () {\n    visa = x\n    #l: acc = loop carry acc: i32 = ? {\n        until ?\n    }\n}\n";
    gives(
        named,
        set_carry_type("#l", "acc", Some("[visa.Session]")),
        "use visa\n\nfn f(x: f64) -> () {\n    #l: acc = loop carry acc: [visa.Session] = ? {\n        until ?\n    }\n    visa2 = x\n}\n",
    );
    let before = "fn f(x: f64) -> () {\n    #l: acc = loop carry acc: i32 = ? {\n        until ?\n    }\n}\n";
    gives(
        before,
        set_carry_type("#l", "acc", Some("visa.Session")),
        &format!("use visa\n\n{}", before.replace("carry acc: i32 = ?", "carry acc: visa.Session = ?")),
    );
}

/// What the command refuses, nothing written: a carry that the loop does not have, a structure that is no loop, a type that
/// does not read, and the type of a carry that starts from a hole, which nothing else gives it (spec 6.2), as
/// `structure.add_carry` refuses it.
#[test]
fn set_carry_type_refuses_what_it_cannot_write() {
    let hole = "fn f(x: f64) -> () {\n    #l: acc = loop carry acc: i32 = ? {\n        until ?\n    }\n}\n";
    let error = refused(hole, set_carry_type("#l", "acc", None), "params.invalid", "type");
    assert!(error.message.contains("gives it no type"), "{error:?}");
    // `[]` needs a written type (spec 6.2), and so does an array of holes.
    for empty in ["[]", "[?, [?]]"] {
        let before = hole.replace("carry acc: i32 = ?", &format!("carry acc: [i32] = {empty}"));
        refused(&before, set_carry_type("#l", "acc", None), "params.invalid", "type");
    }
    refused(hole, set_carry_type("#l", "sum", Some("f64")), "edit.unknown", "carry");
    refused(hole, set_carry_type("#l", "acc", Some("f64 {")), "params.invalid", "type");
    refused(hole, set_carry_type("#l", "acc", Some("element bool")), "params.invalid", "type");
    refused(MATCH, set_carry_type("y", "n", Some("f64")), "params.invalid", "structure");
}

/// A judge that types the carry `n` as its text writes it, or as an `i32` from its initial value `100` (spec 3.4), else as
/// an `f64` (`x`): what `check` gives, worked out by hand from spec 6.2 and 3.4.
struct Carried;

impl Judge for Carried {
    fn callable(&self, file: &str, call: &str) -> Lookup {
        Table.callable(file, call)
    }
    fn errors(&self, file: &str, text: &str) -> Vec<Diagnostic> {
        Table.errors(file, text)
    }
    fn value_type(&self, _: &str, text: &str, _: u32, name: &str) -> ValueType {
        // The command asks for the carry under a name of its own (`n_alone`), so that no output of the loop hides it.
        if !name.starts_with('n') {
            return ValueType::default();
        }
        let shown = if text.contains(&format!("carry {name} = 100")) { "i32" } else { "f64" };
        ValueType { kind: if shown == "i32" { TypeKind::Integer } else { TypeKind::Other }, shown: shown.to_owned(), private: None }
    }
}

/// #829, decision of the owner (2026-12-22): "No type" only when it changes nothing. `carry n: f64 = 100` without its type
/// would be an `i32` (spec 6.2, 3.4), and `core.div` would divide integers: refused, nothing written. `carry n: f64 = x`,
/// `x` an `f64`, loses its type.
#[test]
fn a_carry_loses_its_type_only_when_that_changes_nothing() {
    let each = |initial: &str| {
        format!(
            "use core\n\nfn f(x: f64) -> () {{\n    #l: n = loop carry n: f64 = {initial} {{\n        next n = core.div(n, 2)\n        until ?\n    }}\n}}\n"
        )
    };
    let apply_with = |before: &str| {
        let before = text(before);
        let mut files = Files::new();
        files.insert(FILE, &before);
        apply(&files, &set_carry_type("#l", "n", None), &Carried, &Limits::default())
    };
    let error = apply_with(&each("100")).err().unwrap_or_else(|| panic!("refused expected"));
    assert_eq!((error.code, error.parameter), ("params.invalid", Some("type")));
    assert_eq!(error.message, "Its initial value has the type `i32`: without its written type the carry `n` would have it, not `f64`");
    let edited = apply_with(&each("x")).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(edited.texts.get(FILE), Some(&text(&each("x").replace("carry n: f64 = x", "carry n = x"))));
}
