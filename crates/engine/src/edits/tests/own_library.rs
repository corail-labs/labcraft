//! A command that takes the whole name of a function or of a type of the library of the file
//! writes it short, with no `use` (spec 4, "Scope"; commands.md 6.7, 9.2 and 9.11). The texts
//! expected are written by hand from the spec, their lines by name (5.2).

use super::members::project;
use super::*;

const TO_VOLTS: &str = "labcraft 1\n\nfn to_volts(raw: f64) -> (volts: f64) {\n    volts = raw\n}\n";
const READ_VOLTS: &str = "labcraft 1\n\nfn read_volts(raw: f64) -> (volts: f64) {\n    volts = to_volts(raw)\n}\n";
const LIMITS: &str = "labcraft 1\n\ntype Limits = struct { low: f64, high: f64 }\n";
const READING: &str = "labcraft 1\n\ntype Reading = enum { Value(f64), Missing }\n";
const APPLY: &str =
    "labcraft 1\n\nuse core\n\nfn apply(x: f64, m: fn(f64) -> (f64)) -> (y: f64) {\n    chosen = read_volts\n    y = core.call(chosen, x)\n}\n";

const MANY: &str =
    "labcraft 1\n\nuse core\n\nfn many(n: i32) -> (k2: i32) {\n    k2 = for i in 0..n, carry k = 0 {\n        next k = core.add(k, 1)\n    }\n}\n";
const PICK: &str =
    "labcraft 1\n\nfn pick(on: bool, raw: f64) -> (y: f64) {\n    y = match on {\n        true => yield raw\n        false => yield 0.0\n    }\n}\n";

/// The same files in the library `meas` and in its sub-library `meas.fine`.
fn bench() -> (Session, Arc<Memory>) {
    project(&[
        ("meas/to_volts.lcf", TO_VOLTS),
        ("meas/read_volts.lcf", READ_VOLTS),
        ("meas/apply.lcf", APPLY),
        ("meas/many.lcf", MANY),
        ("meas/pick.lcf", PICK),
        ("meas/Limits.lct", LIMITS),
        ("meas/Reading.lct", READING),
        ("meas/fine/to_volts.lcf", TO_VOLTS),
        ("meas/fine/read_volts.lcf", READ_VOLTS),
        ("meas/fine/apply.lcf", APPLY),
        ("meas/fine/many.lcf", MANY),
        ("meas/fine/pick.lcf", PICK),
        ("meas/fine/Limits.lct", LIMITS),
        ("meas/fine/Reading.lct", READING),
    ])
}

/// Runs `command` on `file` of each library, with `name` in `key` short, then whole: the file is
/// `expected` each time, with `errors` errors.
fn writes(command: &str, file: &str, key: &str, name: &str, others: &Value, expected: &str, errors: u64) {
    for library in ["meas", "meas.fine"] {
        for given in [name.to_owned(), format!("{library}.{name}")] {
            let (mut session, memory) = bench();
            let path = format!("{}/{file}", library.replace('.', "/"));
            let mut params = others.clone();
            params["file"] = json!(path);
            params[key] = json!(given);
            let result = ok(&mut session, command, params);
            assert_eq!(text(&memory, &format!("/p/{path}")), expected, "{command} {given}");
            assert_eq!(result["summary"]["errors"], errors, "{command} {given}: {result}");
        }
    }
}

/// The one error is the input that is not wired (`LC2101`, commands.md 9.1).
#[test]
fn a_function_of_the_library_of_the_file_is_called_by_its_short_name() {
    let expected = READ_VOLTS.replace("(raw)\n", "(raw)\n    volts2 = to_volts()\n");
    writes("node.add", "read_volts.lcf", "call", "to_volts", &json!({}), &expected, 1);
}

#[test]
fn a_function_inserted_into_a_wire_has_its_short_name() {
    let expected = READ_VOLTS.replace("to_volts(raw)", "to_volts(volts2)").replace("    volts =", "    volts2 = to_volts(raw)\n    volts =");
    let into = json!({ "into": "raw -> volts.raw" });
    writes("node.add", "read_volts.lcf", "call", "to_volts", &into, &expected, 0);
}

/// Each field, and each value of the variant, is a hole: an error each (spec 5.1).
#[test]
fn a_construction_names_a_type_of_the_library_of_the_file_by_its_short_name() {
    let named = json!({ "name": "made" });
    let built = READ_VOLTS.replace("    volts =", "    made = Limits { low: ?, high: ? }\n    volts =");
    writes("node.add", "read_volts.lcf", "call", "Limits", &named, &built, 2);
    let held = READ_VOLTS.replace("    volts =", "    made = Reading.Value(?)\n    volts =");
    writes("node.add", "read_volts.lcf", "call", "Reading.Value", &named, &held, 1);
}

#[test]
fn a_function_reference_to_the_library_of_the_file_is_its_short_name() {
    let (named, chosen) = (json!({ "name": "other" }), json!({ "constant": "chosen" }));
    let added = APPLY.replace("    y =", "    other = to_volts\n    y =");
    writes("constant.add", "apply.lcf", "value", "to_volts", &named, &added, 0);
    let set = APPLY.replace("= read_volts", "= to_volts");
    writes("constant.set", "apply.lcf", "value", "to_volts", &chosen, &set, 0);
    let input = json!({ "to": "y.function", "replace": true });
    let wired = APPLY.replace("call(chosen", "call(to_volts");
    writes("input.set_constant", "apply.lcf", "value", "to_volts", &input, &wired, 0);
    let terminal = json!({ "terminal": "input m" });
    let default = APPLY.replace("(f64)) ->", "(f64) = to_volts) ->");
    writes("signature.set_default", "apply.lcf", "default", "to_volts", &terminal, &default, 0);
    let input = json!({ "terminal": "input n", "type": "fn(f64) -> (f64)" });
    let both = APPLY.replace("(f64)) ->", "(f64), n: fn(f64) -> (f64) = to_volts) ->");
    writes("signature.add", "apply.lcf", "default", "to_volts", &input, &both, 0);
}

/// The errors are the `next` of the carry and the `yield` of the other arm, not given yet
/// (commands.md 6.7).
#[test]
fn a_constant_of_a_structure_has_its_short_name() {
    for name in ["to_volts", "Reading.Missing"] {
        let collected = MANY.replace("    }\n", &format!("        collect {name}\n    }}\n"));
        let last = MANY.replace("    }\n", &format!("        last {name}\n    }}\n"));
        let cases = [
            (
                "structure.add_carry",
                json!({ "file": "many.lcf", "structure": "k2", "name": "f", "initial": name }),
                MANY.replace("k2 = for", "k2, f = for").replace("k = 0 {", &format!("k = 0, carry f = {name} {{")),
                1,
            ),
            (
                "structure.add_collect",
                json!({ "file": "many.lcf", "structure": "k2", "name": "f", "value": name }),
                collected.replace("k2 = for", "k2, f = for"),
                0,
            ),
            (
                "structure.add_last",
                json!({ "file": "many.lcf", "structure": "k2", "name": "f", "value": name }),
                last.replace("k2 = for", "k2, f = for"),
                0,
            ),
            (
                "structure.add_yield",
                json!({ "file": "pick.lcf", "structure": "y", "arm": "true", "name": "f", "value": name }),
                PICK.replace("y = match", "y, f = match")
                    .replace("yield raw", &format!("yield (raw, {name})"))
                    .replace("yield 0.0", "yield (0.0, ?)"),
                1,
            ),
        ];
        for (command, given, expected, errors) in cases {
            for (library, folder) in [("meas", "meas"), ("meas.fine", "meas/fine")] {
                let (mut session, memory) = bench();
                let mut params = given.clone();
                let path = format!("{folder}/{}", given["file"].as_str().unwrap());
                params["file"] = json!(path);
                let key = if command == "structure.add_carry" { "initial" } else { "value" };
                params[key] = json!(format!("{library}.{name}"));
                let result = ok(&mut session, command, params);
                assert_eq!(text(&memory, &format!("/p/{path}")), expected, "{command} {name}");
                assert_eq!(result["summary"]["errors"], errors, "{command} {name}: {result}");
            }
        }
    }
}

/// A sub-library is another library (spec 4): its names stay whole, and so do those of its parent.
#[test]
fn a_name_of_another_library_stays_whole_and_is_imported() {
    for (file, library) in [("meas/read_volts.lcf", "meas.fine"), ("meas/fine/read_volts.lcf", "meas")] {
        let (mut session, memory) = bench();
        ok(&mut session, "node.add", json!({ "file": file, "call": format!("{library}.to_volts") }));
        let expected = READ_VOLTS
            .replace("\n\nfn", &format!("\n\nuse {library}\n\nfn"))
            .replace("(raw)\n", &format!("(raw)\n    volts2 = {library}.to_volts()\n"));
        assert_eq!(text(&memory, &format!("/p/{file}")), expected);
    }
}

/// The short name would read the value `to_volts` and not the function (commands.md 9.11).
#[test]
fn a_reference_that_a_value_of_the_function_hides_is_refused() {
    let hides = READ_VOLTS.replace("raw", "to_volts").replace("= to_volts(to_volts)", "= to_volts");
    let (mut session, memory) = project(&[("meas/to_volts.lcf", TO_VOLTS), ("meas/read_volts.lcf", &hides)]);
    for value in ["to_volts", "meas.to_volts"] {
        let add = json!({ "file": "meas/read_volts.lcf", "value": value });
        assert_eq!(refused(&mut session, &Author::User, "constant.add", add).code, "params.invalid", "{value}");
    }
    assert_eq!(text(&memory, "/p/meas/read_volts.lcf"), hides);
}

#[test]
fn a_constant_of_a_structure_that_a_value_hides_is_refused() {
    let (many, pick) = (MANY.replace("n: i32", "n: i32, to_volts: f64"), PICK.replace("raw", "to_volts"));
    let files = [("meas/to_volts.lcf", TO_VOLTS), ("meas/many.lcf", &many), ("meas/pick.lcf", &pick)];
    let (mut session, memory) = project(&files);
    for (command, key, file, structure) in [
        ("structure.add_carry", "initial", "meas/many.lcf", "k2"),
        ("structure.add_collect", "value", "meas/many.lcf", "k2"),
        ("structure.add_last", "value", "meas/many.lcf", "k2"),
        ("structure.add_yield", "value", "meas/pick.lcf", "y"),
    ] {
        let mut params = json!({ "file": file, "structure": structure, "name": "f" });
        params[key] = json!("meas.to_volts");
        if command == "structure.add_yield" {
            params["arm"] = json!("true");
        }
        assert_eq!(refused(&mut session, &Author::User, command, params).code, "params.invalid", "{command}");
    }
    assert_eq!(text(&memory, "/p/meas/many.lcf"), many);
    assert_eq!(text(&memory, "/p/meas/pick.lcf"), pick);
}
