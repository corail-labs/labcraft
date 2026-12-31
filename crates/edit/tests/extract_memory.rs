//! The memory that `function.extract` takes to judge the routes of the new function: it does not hold the name of a parameter again for each
//! argument, each call or each entry. One test, since the peak that Linux gives (`VmHWM`) is that of the process.

use labcraft_edit::{Callable, Files, Input, Judge, Kind, Lookup, TypeKind, ValueType, extract};
use labcraft_types::{Diagnostic, Limits};

const FILE: &str = "f.lcf";
const NEW_FILE: &str = "made.lcf";
/// The arguments of one call, or the calls of one argument each.
const ARGUMENTS: usize = 4000;
/// How many letters the name of the parameter has. Held once for each argument, that name takes 763 MiB.
const LETTERS: usize = 200_000;
/// The bound of `tests/harness/tests/bounds.rs`.
const BYTES: u64 = 512 * 1024 * 1024;

/// A judge that knows `g`, a function of one parameter, whose name [`parameter`] gives, and draws nothing. The value `ok` is a `bool`, each
/// other value a `f64`.
struct OneParameter {
    variadic: bool,
}

impl Judge for OneParameter {
    fn callable(&self, _: &str, call: &str) -> Lookup {
        if call != "g" {
            return Lookup::Unknown(Vec::new());
        }
        let input = Input { name: parameter(), required: true, variadic: self.variadic, named_only: false, element: false, literal: None };
        Lookup::Found(Callable { kind: Kind::Function, library: None, inputs: vec![input], outputs: vec!["z".to_owned()], generics: 0 })
    }

    fn errors(&self, _: &str, _: &str) -> Vec<Diagnostic> {
        Vec::new()
    }

    fn value_type(&self, _: &str, _: &str, _: u32, name: &str) -> ValueType {
        match name {
            "ok" => ValueType { kind: TypeKind::Bool, shown: "bool".to_owned(), private: None },
            _ => ValueType { kind: TypeKind::Other, shown: "f64".to_owned(), private: None },
        }
    }
}

/// The name of the parameter of `g`.
fn parameter() -> String {
    "p".repeat(LETTERS)
}

/// The peak of the resident memory of this process, in bytes.
fn peak_memory() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find_map(|line| line.strip_prefix("VmHWM:"))?;
    let kilobytes: u64 = line.trim().strip_suffix("kB")?.trim().parse().ok()?;
    Some(kilobytes * 1024)
}

/// Extracts the `match` of these `arms`, whose wires have the `wire` entries `entries`: the peak stays under [`BYTES`], and the new function
/// has the entries `kept`. Run with `--nocapture` for the peak.
#[track_caller]
fn extracts(case: &str, variadic: bool, arms: &str, entries: &[String], kept: &[String]) {
    let layout: String = entries.iter().map(|entry| format!("    wire {entry}\n")).collect();
    let before = format!("labcraft 1\n\nfn f(x: f64, ok: bool) -> (y: f64) {{\n    y = match ok {{\n{arms}    }}\n}}\n\nlayout {{\n{layout}}}\n");
    let mut files = Files::new();
    files.insert(FILE, &before);
    let edited = extract(&files, FILE, &["y".to_owned()], "made", NEW_FILE, &OneParameter { variadic }, &Limits::default());
    if cfg!(target_os = "linux") {
        let peak = peak_memory().unwrap();
        println!("{case}: peak of {} MiB", peak / (1024 * 1024));
        assert!(peak < BYTES, "{case}: peak of {} MiB", peak / (1024 * 1024));
    }
    let made = edited.unwrap().texts.remove(NEW_FILE).unwrap();
    let name = parameter();
    // `P` stands for the long name in a message.
    let shown = |entry: &str| entry.replace(&name, "P");
    let found: Vec<String> = made.lines().filter_map(|line| line.strip_prefix("    wire ")).map(shown).collect();
    let expected: Vec<String> = kept.iter().map(|entry| shown(entry.as_str())).collect();
    assert_eq!(found, expected, "{case}");
}

/// Commands.md 9.8: the wires inside the `match` keep their points in the new function, that of `x`, an input there, included. The peak
/// never goes down, so each case is judged with those before it.
#[test]
fn the_memory_of_extract_does_not_grow_with_the_name_of_a_parameter() {
    let call = format!("            d = g({})\n", ["x"; ARGUMENTS].join(", "));
    let one = format!("        true => {{\n{call}            yield d\n        }}\n        false => yield 0.0\n");
    let entry = ["x -> d via (8, 8)".to_owned()];
    extracts("one call of many values", true, &one, &entry, &entry);

    // `x -> d` names a wire in each arm (`LC5006`), so it does not go to the new function (9.8); `d -> e` names one.
    let two = format!(
        "        true => {{\n{call}            yield d\n        }}\n        false => {{\n{call}            e = g(d)\n            yield e\n        }}\n"
    );
    let entries = ["d -> e via (16, 16)", "x -> d via (8, 8)"].map(str::to_owned);
    extracts("a call of many values in each arm", true, &two, &entries, &entries[..1]);

    let mut calls = "            a0 = g(x)\n".to_owned();
    calls.extend((1..ARGUMENTS).map(|at| format!("            a{at} = g(a{})\n", at - 1)));
    let chain = format!("        true => {{\n{calls}            yield a{}\n        }}\n        false => yield 0.0\n", ARGUMENTS - 1);
    let mut entries: Vec<String> = (1..ARGUMENTS).map(|at| format!("a{} -> a{at} via (8, 8)", at - 1)).collect();
    entries.push("x -> a0 via (8, 8)".to_owned());
    // The canonical order of the entries (spec 5.2), by the name of the value: each value starts one wire.
    entries.sort();
    extracts("many calls of one value", false, &chain, &entries, &entries);

    let name = parameter();
    let entries = [format!("x -> d.{name}.0 via (8, 8)"), format!("x -> d.{name}.{} via (16, 16)", ARGUMENTS - 1)];
    extracts("entries that name an input of one call of many values", true, &one, &entries, &entries);
}
