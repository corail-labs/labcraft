//! A constant that names a library brings its `use` line, in the same step, with the renames of R-1 (#474, commands.md
//! 9.2, "A library that a command imports"): `input.set_constant`, `constant.add`, `constant.set`, the default of an
//! input and the initial value of a carry. A constant names a library when the first name of its path names one that the
//! project knows (decision of the owner, 2026-12-03): the test judge knows `a`, its sub-library `a.b`, `serial` and
//! `visa` (`Table`). Each expected text is written by hand from commands.md 6.7 and 9.2, the spec
//! (4, R-1, 5.2 for the order of the lines and of the `use` lines) and N-14 for the suffix, never from the output of this
//! crate.

use super::{FILE, OPEN, gives, refused};
use crate::{Op, Terminal, Within};

fn set(to: &str, value: &str) -> Op {
    Op::InputSetConstant {
        file: FILE.to_owned(),
        to: to.to_owned(),
        value: value.to_owned(),
        replace: false,
        accept_mismatch: false,
        arm: None,
        comments_of: None,
    }
}

fn renamed(edited: &crate::Edited) -> Vec<(&str, &str)> {
    edited.renamed.iter().map(|renamed| (renamed.from.as_str(), renamed.to.as_str())).collect()
}

#[test]
fn a_variant_of_a_library_on_an_input_brings_its_use() {
    // `serial.StopBits.Two` is `lib.Type.Variant` (spec 4): the file gains `use serial`, after `use core` in the order of
    // the names.
    let edited = gives(
        OPEN,
        set("s.a", "serial.StopBits.Two"),
        "use core\nuse serial\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    s = core.add(serial.StopBits.Two)\n    y = x\n}\n",
    );
    assert!(edited.renamed.is_empty());
    // A library that the file imports already changes nothing.
    gives(
        "use core\nuse serial\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    s = core.add()\n    y = x\n}\n",
        set("s.b", "serial.StopBits.One"),
        "use core\nuse serial\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    s = core.add(b: serial.StopBits.One)\n    y = x\n}\n",
    );
    // `use a.b` imports a sub-library: `a.b.T.V` is the variant `V` of its type `T`.
    gives(OPEN, set("s.a", "a.b.T.V"), "use a.b\nuse core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    s = core.add(a.b.T.V)\n    y = x\n}\n");
    // A variant of a type of the library of the file names no library, nor does a path whose first name is no library
    // known: both are written as they are.
    gives(OPEN, set("s.a", "Verdict.Pass"), "use core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    s = core.add(Verdict.Pass)\n    y = x\n}\n");
    gives(OPEN, set("s.a", "q.T.V"), "use core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    s = core.add(q.T.V)\n    y = x\n}\n");
}

#[test]
fn a_path_that_reads_a_value_and_names_no_library_is_written_as_it_is() {
    // `p` is a value and no library `p` is known: `p.a.b` reads the value, and nothing is imported or renamed. `p` comes
    // before `s`, which now reads it (spec 5.2). Its type is not the point here: `accept_mismatch`.
    let op = Op::InputSetConstant {
        file: FILE.to_owned(),
        to: "s.a".to_owned(),
        value: "p.a.b".to_owned(),
        replace: false,
        accept_mismatch: true,
        arm: None,
        comments_of: None,
    };
    let edited = gives(
        "use core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    p = core.abs(x)\n    s = core.add()\n    y = x\n}\n",
        op,
        "use core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    p = core.abs(x)\n    s = core.add(p.a.b)\n    y = x\n}\n",
    );
    assert!(edited.renamed.is_empty());
}

#[test]
fn a_value_named_after_the_library_of_a_constant_is_renamed() {
    // R-1: `serial` becomes the name of a library, so the value takes the suffix of N-14, with its readers and its entries
    // of `layout`; the constant keeps naming the library. `serial2` comes before `s`, which reads it (spec 5.2).
    let before = "use core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    serial = core.abs(x)\n    s = core.add(serial)\n    y = serial\n}\n\nlayout {\n    node serial at (40, 80)\n    wire serial -> s.a via (120, 80)\n}\n";
    let edited = gives(
        before,
        set("s.b", "serial.StopBits.Two"),
        "use core\nuse serial\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    serial2 = core.abs(x)\n    s = core.add(serial2, serial.StopBits.Two)\n    y = serial2\n}\n\nlayout {\n    node serial2 at (40, 80)\n    wire serial2 -> s.a via (120, 80)\n}\n",
    );
    assert_eq!(renamed(&edited), [("serial", "serial2")]);
}

#[test]
fn an_input_named_after_the_library_of_a_constant_refuses_it() {
    // Renaming a terminal would change the callers (decision of the owner, 2026-11-23): nothing is written.
    let before = "use core\n\nfn f(serial: f64) -> (y: f64) {\n    s = core.add()\n    y = serial\n}\n";
    let error = refused(before, set("s.a", "serial.StopBits.Two"), "name.taken");
    assert!(error.message.contains("signature.rename"), "{}", error.message);
}

fn add_constant(value: &str, name: Option<&str>) -> Op {
    Op::ConstantAdd { file: FILE.to_owned(), value: value.to_owned(), at: None, name: name.map(str::to_owned), within: Within::default() }
}

#[test]
fn a_named_constant_of_a_library_brings_its_use() {
    gives(
        "fn f(x: f64) -> (y: f64) {\n    y = x\n}\n",
        add_constant("serial.StopBits.Two", None),
        "use serial\n\nfn f(x: f64) -> (y: f64) {\n    constant = serial.StopBits.Two\n    y = x\n}\n",
    );
    // `constant` comes before `serial2` by name (spec 5.2).
    let before = "fn f(x: f64) -> (y: f64) {\n    serial = x\n    y = serial\n}\n";
    let edited = gives(
        before,
        add_constant("serial.StopBits.Two", None),
        "use serial\n\nfn f(x: f64) -> (y: f64) {\n    constant = serial.StopBits.Two\n    serial2 = x\n    y = serial2\n}\n",
    );
    assert_eq!(renamed(&edited), [("serial", "serial2")]);
    // A name that the caller gives is never renamed behind their back.
    refused("fn f(x: f64) -> (y: f64) {\n    y = x\n}\n", add_constant("serial.StopBits.Two", Some("serial")), "name.taken");
    refused(before, add_constant("serial.StopBits.Two", Some("serial")), "name.taken");

    let set = Op::ConstantSet { file: FILE.to_owned(), constant: "limit".to_owned(), value: "serial.StopBits.Two".to_owned() };
    gives(
        "fn f(x: f64) -> (y: f64) {\n    limit = 1\n    y = x\n}\n",
        set,
        "use serial\n\nfn f(x: f64) -> (y: f64) {\n    limit = serial.StopBits.Two\n    y = x\n}\n",
    );
}

#[test]
fn a_default_of_an_input_brings_the_use_of_its_library() {
    // The type written by hand without its `use`: the default of a variant of the library brings it, and the value named
    // after it is renamed (R-1).
    let before = "fn f(x: f64, stop: serial.StopBits) -> (y: f64) {\n    serial = x\n    y = serial\n}\n";
    let op = Op::SignatureSetDefault {
        file: FILE.to_owned(),
        terminal: Terminal::Input("stop".to_owned()),
        default: Some("serial.StopBits.Two".to_owned()),
    };
    let edited = gives(
        before,
        op,
        "use serial\n\nfn f(x: f64, stop: serial.StopBits = serial.StopBits.Two) -> (y: f64) {\n    serial2 = x\n    y = serial2\n}\n",
    );
    assert_eq!(renamed(&edited), [("serial", "serial2")]);
    // `signature.add` reads its default the same way: a type of the language, a default of a library.
    let op = Op::SignatureAdd {
        file: FILE.to_owned(),
        terminal: Terminal::Input("stop".to_owned()),
        ty: "i32".to_owned(),
        default: Some("serial.StopBits.Two".to_owned()),
        position: None,
    };
    gives(
        "fn f(x: f64) -> (y: f64) {\n    y = x\n}\n",
        op,
        "use serial\n\nfn f(x: f64, stop: i32 = serial.StopBits.Two) -> (y: f64) {\n    y = x\n}\n",
    );
    // A path of two names: the name of a function of a library (spec 4) brings its library too.
    let op = Op::SignatureSetDefault { file: FILE.to_owned(), terminal: Terminal::Input("m".to_owned()), default: Some("visa.read".to_owned()) };
    gives("fn f(x: f64, m: f64) -> (y: f64) {\n    y = x\n}\n", op, "use visa\n\nfn f(x: f64, m: f64 = visa.read) -> (y: f64) {\n    y = x\n}\n");
}

#[test]
fn the_initial_value_of_a_carry_brings_the_use_of_its_library() {
    let op = Op::StructureAddCarry {
        file: FILE.to_owned(),
        structure: "#l".to_owned(),
        name: "stop".to_owned(),
        initial: Some("serial.StopBits.Two".to_owned()),
        ty: None,
    };
    gives(
        "fn f(x: f64) -> () {\n    #l: _ = loop {\n        until ?\n    }\n}\n",
        op,
        "use serial\n\nfn f(x: f64) -> () {\n    #l: stop = loop carry stop = serial.StopBits.Two {\n        until ?\n    }\n}\n",
    );
}

fn set_anyway(to: &str, value: &str) -> Op {
    Op::InputSetConstant {
        file: FILE.to_owned(),
        to: to.to_owned(),
        value: value.to_owned(),
        replace: false,
        accept_mismatch: true,
        arm: None,
        comments_of: None,
    }
}

#[test]
fn a_path_from_a_value_named_after_a_library_names_it_only_when_the_library_holds_the_rest() {
    // Decision of the owner, 2026-12-03: `file` is a value and a library known, and the library holds no `volts`, so
    // `file.volts` reads a field of the value, as before #474: nothing is imported or renamed. Its type is not the point
    // here: `accept_mismatch`.
    let before = "use core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    file = core.abs(x)\n    s = core.add()\n    y = x\n}\n";
    let edited = gives(
        before,
        set_anyway("s.a", "file.volts"),
        "use core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    file = core.abs(x)\n    s = core.add(file.volts)\n    y = x\n}\n",
    );
    assert!(edited.renamed.is_empty());
    // A named constant holds no value read, as before: `params.invalid`.
    let op = Op::ConstantSet { file: FILE.to_owned(), constant: "limit".to_owned(), value: "file.volts".to_owned() };
    let error = refused("fn f(x: f64) -> (y: f64) {\n    file = x\n    limit = 1\n    y = file\n}\n", op, "params.invalid");
    assert_eq!(error.parameter, Some("value"));
    // Of a sub-library: the value `a` and `a.b.T.V`, which `a.b` holds, bring `use a.b` and rename the value (R-1, N-14);
    // `a.b.x`, which it does not hold, reads the value.
    let before = "use core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    a = core.abs(x)\n    s = core.add(a)\n    y = a\n}\n";
    let edited = gives(
        before,
        set("s.b", "a.b.T.V"),
        "use a.b\nuse core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    a2 = core.abs(x)\n    s = core.add(a2, a.b.T.V)\n    y = a2\n}\n",
    );
    assert_eq!(renamed(&edited), [("a", "a2")]);
    let edited = gives(
        before,
        set_anyway("s.b", "a.b.x"),
        "use core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    a = core.abs(x)\n    s = core.add(a, a.b.x)\n    y = a\n}\n",
    );
    assert!(edited.renamed.is_empty());
}

#[test]
fn a_named_constant_named_after_the_library_of_its_new_value_is_renamed() {
    // Decision of the owner, 2026-12-03: R-1 renames it like any other value (commands.md 9.2), the exception to "its name
    // stays" of `constant.set`.
    let set = Op::ConstantSet { file: FILE.to_owned(), constant: "serial".to_owned(), value: "serial.StopBits.Two".to_owned() };
    let edited = gives(
        "fn f(x: f64) -> (y: f64) {\n    serial = 1\n    y = x\n}\n",
        set,
        "use serial\n\nfn f(x: f64) -> (y: f64) {\n    serial2 = serial.StopBits.Two\n    y = x\n}\n",
    );
    assert_eq!(renamed(&edited), [("serial", "serial2")]);
}

#[test]
fn a_new_input_named_after_the_library_of_its_default_is_refused_with_another_name_to_choose() {
    // The input is not there yet: the message does not send the caller to `signature.rename`.
    let op = Op::SignatureAdd {
        file: FILE.to_owned(),
        terminal: Terminal::Input("serial".to_owned()),
        ty: "i32".to_owned(),
        default: Some("serial.StopBits.Two".to_owned()),
        position: None,
    };
    let error = refused("fn f(x: f64) -> (y: f64) {\n    y = x\n}\n", op, "name.taken");
    assert_eq!(error.parameter, Some("terminal"));
    assert!(error.message.contains("choose another name") && !error.message.contains("signature.rename"), "{}", error.message);
}

#[test]
fn a_renamed_value_does_not_take_the_name_that_the_command_gives() {
    // commands.md 9.2: "the names that the command gives come first". `serial2` is the name given, so the value `serial`
    // takes the next free one, `serial3` (N-14).
    let before = "fn f(x: f64) -> (y: f64) {\n    serial = x\n    y = serial\n}\n";
    let op = Op::SignatureAdd {
        file: FILE.to_owned(),
        terminal: Terminal::Input("serial2".to_owned()),
        ty: "i32".to_owned(),
        default: Some("serial.StopBits.Two".to_owned()),
        position: None,
    };
    let edited =
        gives(before, op, "use serial\n\nfn f(x: f64, serial2: i32 = serial.StopBits.Two) -> (y: f64) {\n    serial3 = x\n    y = serial3\n}\n");
    assert_eq!(renamed(&edited), [("serial", "serial3")]);
    // `serial2 = …` before `serial3 = x`, by name (spec 5.2).
    let edited = gives(
        before,
        add_constant("serial.StopBits.Two", Some("serial2")),
        "use serial\n\nfn f(x: f64) -> (y: f64) {\n    serial2 = serial.StopBits.Two\n    serial3 = x\n    y = serial3\n}\n",
    );
    assert_eq!(renamed(&edited), [("serial", "serial3")]);
    // The line of the loop is named `serial2`, its first output, so it comes before `serial3` (spec 5.2).
    let op = Op::StructureAddCarry {
        file: FILE.to_owned(),
        structure: "#l".to_owned(),
        name: "serial2".to_owned(),
        initial: Some("serial.StopBits.Two".to_owned()),
        ty: None,
    };
    let edited = gives(
        "fn f(x: f64) -> () {\n    serial = x\n    #l: _ = loop {\n        until ?\n    }\n}\n",
        op,
        "use serial\n\nfn f(x: f64) -> () {\n    #l: serial2 = loop carry serial2 = serial.StopBits.Two {\n        until ?\n    }\n    serial3 = x\n}\n",
    );
    assert_eq!(renamed(&edited), [("serial", "serial3")]);
}

#[test]
fn a_collect_or_a_last_of_a_constant_of_a_library_brings_its_use() {
    // `structure.add_collect` and `structure.add_last` take a value or a constant, as the initial value of a carry does.
    let before = "fn f(xs: [f64]) -> () {\n    #l: a = for v in xs, carry a = 0 {}\n}\n";
    let op = Op::StructureAddCollect {
        file: FILE.to_owned(),
        structure: "#l".to_owned(),
        value: "serial.StopBits.Two".to_owned(),
        name: Some("stops".to_owned()),
        y: None,
    };
    gives(
        before,
        op,
        "use serial\n\nfn f(xs: [f64]) -> () {\n    #l: a, stops = for v in xs, carry a = 0 {\n        collect serial.StopBits.Two\n    }\n}\n",
    );
    let op = Op::StructureAddLast {
        file: FILE.to_owned(),
        structure: "#l".to_owned(),
        value: "serial.StopBits.Two".to_owned(),
        name: Some("stop".to_owned()),
        y: None,
    };
    gives(
        before,
        op,
        "use serial\n\nfn f(xs: [f64]) -> () {\n    #l: a, stop = for v in xs, carry a = 0 {\n        last serial.StopBits.Two\n    }\n}\n",
    );
}

fn add_yield(value: &str, name: Option<&str>) -> Op {
    Op::StructureAddYield {
        file: FILE.to_owned(),
        structure: "#m".to_owned(),
        arm: "true".to_owned(),
        value: value.to_owned(),
        name: name.map(str::to_owned),
        y: None,
    }
}

#[test]
fn a_yield_of_a_constant_of_a_library_brings_its_use() {
    // `structure.add_yield` takes a constant as `structure.add_collect` does (#1476).
    let before = "fn f(c: bool) -> () {\n    #m: _ = match c {\n        true => {\n        }\n        false => {\n        }\n    }\n}\n";
    gives(
        before,
        add_yield("serial.StopBits.Two", None),
        "use serial\n\nfn f(c: bool) -> () {\n    #m: value = match c {\n        true => yield serial.StopBits.Two\n        false => yield ?\n    }\n}\n",
    );
    gives(
        before,
        add_yield("visa.read", None),
        "use visa\n\nfn f(c: bool) -> () {\n    #m: value = match c {\n        true => yield visa.read\n        false => yield ?\n    }\n}\n",
    );
    // A name that the caller gives is never renamed behind their back.
    refused(before, add_yield("serial.StopBits.Two", Some("serial")), "name.taken");
}

#[test]
fn a_value_named_after_the_library_of_a_yield_is_renamed() {
    // R-1, on the output of the structure itself, with its reader.
    let before = "fn f(c: bool, x: f64) -> (y: f64) {\n    #m: serial = match c {\n        true => yield x\n        false => yield x\n    }\n    y = serial\n}\n";
    let edited = gives(
        before,
        add_yield("serial.StopBits.Two", None),
        "use serial\n\nfn f(c: bool, x: f64) -> (y: f64) {\n    #m: serial2, value = match c {\n        true => yield (x, serial.StopBits.Two)\n        false => yield (x, ?)\n    }\n    y = serial2\n}\n",
    );
    assert_eq!(renamed(&edited), [("serial", "serial2")]);
    // The name that the command gives comes first (commands.md 9.2).
    let edited = gives(
        before,
        add_yield("serial.StopBits.Two", Some("serial2")),
        "use serial\n\nfn f(c: bool, x: f64) -> (y: f64) {\n    #m: serial3, serial2 = match c {\n        true => yield (x, serial.StopBits.Two)\n        false => yield (x, ?)\n    }\n    y = serial3\n}\n",
    );
    assert_eq!(renamed(&edited), [("serial", "serial3")]);
    // An input keeps its name, so the command is refused.
    let input = "fn f(c: bool, serial: f64) -> () {\n    #m: _ = match c {\n        true => {\n        }\n        false => {\n        }\n    }\n}\n";
    let error = refused(input, add_yield("serial.StopBits.Two", None), "name.taken");
    assert!(error.message.contains("signature.rename"), "{}", error.message);
}
