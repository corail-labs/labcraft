//! Scenario 4 of M1 (`docs/acceptance-m1.md`): editing at random never breaks. A project in memory from `examples/`, then
//! a sequence of at most 500 steps read from the input: editing commands with parameters drawn from it (names that exist
//! and names that do not, positions, files, revisions), batches, `file.write`, undo and redo, by the user or an agent, and
//! external writes of random bytes to the files of the project, a new one among them, on the clock of the tests
//! (`engine::Still`), so that the merging of external writes is the same at each run.
//!
//! Never a panic, and never `internal`. A command that fails writes nothing. After each editing command, every file that
//! it wrote parses (commands.md 9.1); undo just after it gives back the bytes before it, and redo those after it. After the
//! whole sequence, as many undo give back the bytes of the start, external writes included; and with no external write,
//! no step is signed `external`: a write of the session is never taken for one.
//!
//! The input is read one byte at a time; past its end every byte is 0. It runs on the stack of a host
//! (`format::STACK_SIZE`), as the program does.
#![no_main]

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use labcraft_engine::workspace::Kind;
use labcraft_engine::{Author, CommandError, Config, Memory, Session, Shipped, ShippedFile, ShippedLibrary, Still, Workspace};
use labcraft_format::STACK_SIZE;
use labcraft_types::{Interner, Limits};
use libfuzzer_sys::fuzz_target;
use serde_json::{Value as Json, json};

/// At most this many steps *(proposed)*, below the bound of the history.
const MAX_STEPS: usize = 500;

const PROJECT: &[(&str, &str)] = &[
    ("Verdict.lct", include_str!("../../examples/Verdict.lct")),
    // A struct, an alias, and a function that builds it and reads its fields, for the commands of a type (0.8.0).
    ("Step.lct", include_str!("../../examples/Step.lct")),
    ("Level.lct", "labcraft 1\n\ntype Level = f64[V]\n"),
    ("widen.lcf", WIDEN),
    ("check_voltage.lcf", include_str!("../../examples/check_voltage.lcf")),
    ("settle.lcf", include_str!("../../examples/settle.lcf")),
    ("Path.lct", include_str!("../../examples/Path.lct")),
    ("projectile.lcf", include_str!("../../examples/projectile.lcf")),
    // `events`, notifiers and a `for … until` (0.7.0).
    ("supply_panel.lcf", include_str!("../../docs/rfc/supply_panel.lcf")),
    ("latest_reading.lcf", include_str!("../../docs/rfc/latest_reading.lcf")),
    // Notches that `layout` places, one that nothing reads, one inside another, one by a second name (spec 11).
    ("gains.lcf", GAINS),
];

const WIDEN: &str = "labcraft 1\n\nuse core\n\nfn widen(step: Step, by: Level) -> (wide: Step) {\n    high = core.add(step.high, by)\n    wide = Step { name: step.name, route: step.route, voltage: step.voltage, low: step.low, high: high }\n}\n\nlayout {\n    wire high -> wide.high via (200, 80)\n}\n";
const GAINS: &str = "labcraft 1\n\nuse core\n\nfn gains(xs: [f64], gain: f64, spare: f64, high: bool) -> (y: f64) {\n    #calib: _ = for i in 0..3 {\n        _ = core.add(i, 1)\n    }\n    same = spare\n    total = for x in xs, carry sum = 0.0 {\n        scaled = match high {\n            true => {\n                more = core.mul(x, gain)\n                yield more\n            }\n            _ => yield x\n        }\n        next sum = core.add(sum, scaled)\n    }\n    y = core.add(total, same)\n}\n\nlayout {\n    input #calib.gain at 48\n    input scaled.gain at 96\n    input scaled.high at 120\n    input scaled.spare at 144\n    input total.gain at 72\n    input total.same at 200\n    output scaled.scaled at 88\n    wire spare -> total via (120, 200)\n}\n";

/// The files a command names: those of the project, and some that are not.
const FILES: &[&str] = &[
    "check_voltage.lcf",
    "settle.lcf",
    "projectile.lcf",
    "supply_panel.lcf",
    "latest_reading.lcf",
    "Verdict.lct",
    "none.lcf",
    "../out.lcf",
    "",
    "Step.lct",
    "widen.lcf",
    "gains.lcf",
];
/// The files that a command of a type names.
const TYPE_FILES: &[&str] = &["Step.lct", "Verdict.lct", "Level.lct", "widen.lcf", "none.lct"];
/// Types of a member (commands.md 6.7, `type.*`): some read, some do not, one names a library, one is written in place.
const MEMBER_TYPES: &[&str] =
    &["f64[V]", "bool", "Verdict", "Step", "visa.Session", "struct { a: [bool] }", "bool, b: bool", "bool }", "opaque", "Nothing", ""];
const CALLS: &[&str] = &[
    "core.add",
    "core.mul",
    "core.ge",
    "string.format",
    "visa.open",
    "settle",
    "Verdict.Pass",
    "check_voltage",
    "ui.get",
    "ui.set",
    "nothing.here",
    "core",
    // With type arguments (commands.md 9.10): right, too many, for a function that takes none, and not closed.
    "queue.new<f64[A]>",
    "notifier.new<Verdict>",
    "queue.new<f64, bool>",
    "core.add<f64>",
    "queue.new<f64",
];
const CONSTANTS: &[&str] = &["1", "240 V", "\"MEAS?\"", "Verdict.Pass", "[1, 2]", "x", "?", "1 +", ""];
const MADE_UP: &[&str] = &["nothing", "x", "y", "_", "?", "", "a.b.c", "element"];
const KINDS: &[&str] = &["numeric", "button", "switch", "led", "chart", "graph", "dropdown", "error", "text_box", "dial", ""];
const DIRECTIONS: &[&str] = &["control", "indicator", "both"];
const ARGUMENTS: &[&str] = &["default", "label", "mode", "format", "history", "nothing", ""];
/// Type arguments of `node.set_types` (commands.md 9.10): some read, some do not, one names a library.
const TYPE_ARGUMENTS: &[&str] = &["f64[A]", "bool", "Verdict", "visa.Session", "[i32]", "f64[", "element bool", ""];
/// Types of a terminal: of an element parameter (spec 10.1), of a value, and some that are no type.
const TYPES: &[&str] = &["element bool", "element f64[V]", "element Verdict", "bool", "f64[V]", "element", "element ", "element element bool", ""];
/// The kinds of `structure.surround`, and the patterns and sources of an arm (commands.md 9.6, 9.10), with some that do not
/// read.
const STRUCTURES: &[&str] = &["match", "handle", "for", "loop", "events", "while", ""];
const PATTERNS: &[&str] =
    &["stop", "voltage(x)", "quit(q)", "timeout 1 s", "timeout ?", "timeout", "1, 3..=5", "_", "true", "voltage(x", "a => {", ""];
const PARTS: &[&str] = &["until", "timeout", "stop", "voltage", "carry n", "in i", "collect y", "_", ""];
const ARGUMENT_VALUES: &[&str] = &["held", "pressed", "\"Go\"", "\".3\"", "500", "0.5 V", "true", "[1, 2]", "?", "1)", "a, b: 2", ""];

fn shipped() -> Shipped {
    // One value for the process, cloned for each input: its clones share the files it read once (#431).
    static SHIPPED: std::sync::OnceLock<Shipped> = std::sync::OnceLock::new();
    SHIPPED.get_or_init(new_shipped).clone()
}

fn new_shipped() -> Shipped {
    let files = |files: &'static [labcraft_libs::File]| files.iter().map(|file| ShippedFile { name: file.name, bytes: file.bytes }).collect();
    Shipped::new(
        labcraft_libs::LIBRARIES
            .iter()
            .map(|library| ShippedLibrary {
                name: library.name,
                manifest: library.manifest,
                files: files(library.files),
                simulations: files(library.simulations),
            })
            .collect(),
    )
}

/// The input, a byte at a time; 0 past its end.
struct Input<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Input<'_> {
    fn byte(&mut self) -> u8 {
        let byte = self.bytes.get(self.at).copied().unwrap_or(0);
        self.at += 1;
        byte
    }

    fn done(&self) -> bool {
        self.at >= self.bytes.len()
    }

    fn pick<'s>(&mut self, from: &[&'s str]) -> &'s str {
        from.get(usize::from(self.byte()) % from.len().max(1)).copied().unwrap_or_default()
    }

    fn flag(&mut self) -> bool {
        self.byte() & 1 == 1
    }
}

/// Every file of the project but `.labcraft/`, the journal's, by its path.
fn snapshot(memory: &Memory) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut folders = vec![Path::new("/p").to_path_buf()];
    while let Some(folder) = folders.pop() {
        let _ = memory.read_dir(&folder, &mut |entry| {
            let Ok(entry) = entry else { return };
            let path = folder.join(&entry.name);
            match entry.kind {
                Ok(Kind::Folder) if entry.name != ".labcraft" => folders.push(path),
                Ok(Kind::File) => {
                    files.insert(path.to_string_lossy().replace('\\', "/"), memory.get(&path).unwrap_or_default());
                }
                _ => {}
            }
        });
    }
    files
}

/// The names of a file of the project, which a command may name: its words, as the text writes them.
fn names_of(memory: &Memory, file: &str) -> Vec<String> {
    let text = String::from_utf8_lossy(&memory.get(format!("/p/{file}")).unwrap_or_default()).into_owned();
    let mut names: BTreeSet<String> = text
        .split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.'))
        .filter(|word| !word.is_empty() && word.len() < 40)
        .map(str::to_owned)
        .collect();
    names.extend(MADE_UP.iter().map(|name| (*name).to_owned()));
    names.into_iter().collect()
}

fn name(input: &mut Input<'_>, names: &[String]) -> String {
    names.get(usize::from(input.byte()) % names.len().max(1)).cloned().unwrap_or_default()
}

/// An input of a node, `node.input` or `node`.
fn input_of(input: &mut Input<'_>, names: &[String]) -> String {
    let node = name(input, names);
    if input.flag() { format!("{node}.{}", name(input, names)) } else { node }
}

/// The id and the parameters of an editing command, drawn from the input.
fn edit(input: &mut Input<'_>, memory: &Memory) -> (&'static str, Json) {
    let file = input.pick(FILES);
    let names = names_of(memory, file);
    let (id, mut params) = match input.byte() % 11 {
        0 => {
            let mut params = json!({ "file": file, "call": input.pick(CALLS) });
            if input.flag() {
                params["at"] = json!([i64::from(input.byte()) * 8 - 512, i64::from(input.byte()) * 8 - 512]);
            }
            ("node.add", params)
        }
        1 => ("node.delete", json!({ "file": file, "nodes": [name(input, &names)] })),
        2 => {
            let (from, to) = (name(input, &names), input_of(input, &names));
            ("wire.connect", json!({ "file": file, "from": from, "to": to, "replace": input.flag(), "accept_mismatch": input.flag() }))
        }
        3 => {
            let (from, to) = (name(input, &names), input_of(input, &names));
            ("wire.disconnect", json!({ "file": file, "wire": format!("{from} -> {to}") }))
        }
        4 => ("constant.add", json!({ "file": file, "value": input.pick(CONSTANTS) })),
        5 => element(input, file, &names),
        6 => {
            let types: Vec<&str> = (0..input.byte() % 3).map(|_| input.pick(TYPE_ARGUMENTS)).collect();
            ("node.set_types", json!({ "file": file, "node": name(input, &names), "types": types }))
        }
        7 => structure(input, file, &names),
        8 => drawn(input, file, &names),
        9 => return member(input, memory),
        _ => panel(input, file, &names),
    };
    // `name` only where the command takes it, so that the others reach the edit code.
    let takes_no_name = id.starts_with("input.")
        || id.starts_with("signature.")
        || id.starts_with("structure.")
        || id == "node.set_types"
        || ["wire.leave", "wire.enter", "wire.disconnect", "wire.route", "node.resize", "node.move", "constant.set", "layout.arrange"].contains(&id)
        || (id.starts_with("panel.") && id != "panel.add");
    if input.byte() % 4 == 0 && !takes_no_name {
        params["name"] = json!(name(input, &names));
    }
    (id, params)
}

/// A command on a type and its members (commands.md 6.7, `type.*`), on names that exist and names that do not.
fn member(input: &mut Input<'_>, memory: &Memory) -> (&'static str, Json) {
    let file = input.pick(TYPE_FILES);
    let names = names_of(memory, file);
    let of = name(input, &names);
    let mut params = json!({ "file": file });
    let id = match input.byte() % 8 {
        0 => "type.add_member",
        1 => "type.set_member",
        2 => "type.move_member",
        3 => "type.remove_member",
        4 => "type.set_alias",
        5 => "type.set_doc",
        // Twice as often: it is the one that writes other files.
        _ => "type.rename_member",
    };
    match id {
        "type.add_member" => params["name"] = json!(new_name(input, &names)),
        "type.set_alias" => params["type"] = json!(input.pick(MEMBER_TYPES)),
        "type.set_doc" => params["doc"] = json!(of),
        _ => params["member"] = json!(of),
    }
    if matches!(id, "type.add_member" | "type.set_member") {
        if input.flag() {
            params["type"] = json!(input.pick(MEMBER_TYPES));
        } else {
            let values: Vec<&str> = (0..input.byte() % 3).map(|_| input.pick(MEMBER_TYPES)).collect();
            params["values"] = json!(values);
        }
    }
    if id == "type.move_member" || (id == "type.add_member" && input.flag()) {
        params["position"] = json!(input.byte() % 8);
    }
    if id == "type.rename_member" {
        params["name"] = json!(new_name(input, &names));
    }
    (id, params)
}

/// A name for a member: one that its type does not have, or one of its file.
fn new_name(input: &mut Input<'_>, names: &[String]) -> String {
    if input.flag() { format!("m{}", input.byte() % 4) } else { name(input, names) }
}

/// A command on a structure and its parts (commands.md 9.6, 9.10): surrounding, an `events` included, its arms by their
/// patterns or their sources, the `until` of a `for`, the type of a carry (#829).
fn structure(input: &mut Input<'_>, file: &str, names: &[String]) -> (&'static str, Json) {
    let structure = name(input, names);
    match input.byte() % 6 {
        0 => {
            let nodes: Vec<String> = (0..input.byte() % 3).map(|_| name(input, names)).collect();
            let mut params = json!({ "file": file, "kind": input.pick(STRUCTURES), "nodes": nodes });
            if input.flag() {
                params["arm"] = json!(input.pick(PATTERNS));
            }
            if input.flag() {
                params["selector"] = json!(name(input, names));
            }
            if input.flag() {
                params["over"] = json!(name(input, names));
            }
            if input.flag() {
                params["inside"] = json!(name(input, names));
            }
            if input.flag() {
                params["at"] = point(input);
            }
            if input.flag() {
                params["size"] = point(input);
            }
            ("structure.surround", params)
        }
        1 => ("structure.add_arm", json!({ "file": file, "structure": structure, "patterns": input.pick(PATTERNS) })),
        2 => {
            let arm = input.pick(PATTERNS);
            ("structure.set_patterns", json!({ "file": file, "structure": structure, "arm": arm, "patterns": input.pick(PATTERNS) }))
        }
        3 => ("structure.remove_part", json!({ "file": file, "structure": structure, "part": input.pick(PARTS) })),
        4 => {
            let mut params = json!({ "file": file, "structure": structure, "carry": name(input, names) });
            if input.flag() {
                params["type"] = json!(input.pick(TYPE_ARGUMENTS));
            }
            ("structure.set_carry_type", params)
        }
        _ => {
            let mut params = json!({ "file": file, "structure": structure });
            if input.flag() {
                params["value"] = json!(name(input, names));
            }
            ("structure.add_until", params)
        }
    }
}

/// A command on an open wire, a notch that `layout` places or the size of a constant (commands.md 9.11), or one that carries them along: a rename, a
/// move, a new value, an arrangement.
fn drawn(input: &mut Input<'_>, file: &str, names: &[String]) -> (&'static str, Json) {
    // Few places, so that two open wires of a value share an end now and then.
    let point = |input: &mut Input<'_>| json!([i64::from(input.byte() % 8) * 40 - 80, i64::from(input.byte() % 8) * 40 - 80]);
    let value = name(input, names);
    match input.byte() % 10 {
        8 => {
            let via: Vec<Json> = (0..input.byte() % 3).map(|_| point(input)).collect();
            let structure = name(input, names);
            ("wire.enter", json!({ "file": file, "from": value, "structure": structure, "y": i64::from(input.byte() % 32) * 8, "via": via }))
        }
        9 => {
            let structure = name(input, names);
            let end = if input.flag() { structure } else { format!("{structure}.{value}") };
            ("wire.disconnect", json!({ "file": file, "wire": format!("{value} -> {end}") }))
        }
        0 | 1 => {
            let via: Vec<Json> = (0..input.byte() % 3).map(|_| point(input)).collect();
            ("wire.leave", json!({ "file": file, "from": value, "at": point(input), "via": via }))
        }
        2 => {
            let size = if input.flag() { Json::Null } else { json!([input.byte(), input.byte()]) };
            ("node.resize", json!({ "file": file, "node": value, "size": size }))
        }
        3 => {
            let mut params = json!({ "file": file, "wire": format!("{value} -> ?") });
            if input.flag() {
                params["at"] = point(input);
            }
            ("wire.disconnect", params)
        }
        4 => ("wire.route", json!({ "file": file, "wire": format!("{value} -> ?"), "via": [point(input)] })),
        5 => ("node.move", json!({ "file": file, "nodes": [value], "by": point(input) })),
        6 => ("constant.set", json!({ "file": file, "constant": value, "value": input.pick(CONSTANTS) })),
        _ => ("layout.arrange", json!({ "file": file })),
    }
}

/// A command on element parameters (spec 10.1): the argument that names an element, and a terminal made one or a value.
fn element(input: &mut Input<'_>, file: &str, names: &[String]) -> (&'static str, Json) {
    let side = if input.byte() % 4 == 0 { "output" } else { "input" };
    match input.byte() % 3 {
        0 => {
            let element = if input.flag() { Json::Null } else { json!(name(input, names)) };
            ("input.set_element", json!({ "file": file, "to": input_of(input, names), "element": element }))
        }
        1 => {
            let terminal = format!("{side} {}", name(input, names));
            let mut params = json!({ "file": file, "terminal": terminal, "type": input.pick(TYPES) });
            if input.flag() {
                params["default"] = json!(input.pick(CONSTANTS));
            }
            ("signature.add", params)
        }
        _ => ("signature.set_type", json!({ "file": file, "terminal": format!("{side} {}", name(input, names)), "type": input.pick(TYPES) })),
    }
}

/// A place or a size, off the grid too.
fn point(input: &mut Input<'_>) -> Json {
    json!([i64::from(input.byte()) * 9 - 1024, i64::from(input.byte()) * 9 - 1024])
}

/// A command of the panel (commands.md 6.7, "The panel"), on elements that exist and elements that do not.
fn panel(input: &mut Input<'_>, file: &str, names: &[String]) -> (&'static str, Json) {
    let element = name(input, names);
    match input.byte() % 8 {
        0 => {
            let mut params = json!({ "file": file, "kind": input.pick(KINDS), "direction": input.pick(DIRECTIONS) });
            if input.flag() {
                params["at"] = point(input);
            }
            ("panel.add", params)
        }
        1 => ("panel.delete", json!({ "file": file, "elements": [element] })),
        2 => {
            let other = name(input, names);
            ("panel.move", json!({ "file": file, "elements": [element, other], "by": point(input) }))
        }
        3 => ("panel.free", json!({ "file": file, "elements": [element] })),
        4 => {
            let size = if input.flag() { Json::Null } else { point(input) };
            ("panel.resize", json!({ "file": file, "element": element, "size": size }))
        }
        5 => ("panel.rename", json!({ "file": file, "element": element, "name": name(input, names) })),
        6 => {
            let mut params = json!({ "file": file, "element": element, "kind": input.pick(KINDS) });
            if input.flag() {
                params["direction"] = json!(input.pick(DIRECTIONS));
            }
            ("panel.set_kind", params)
        }
        _ => {
            let value = if input.flag() { Json::Null } else { json!(input.pick(ARGUMENT_VALUES)) };
            ("panel.set_argument", json!({ "file": file, "element": element, "argument": input.pick(ARGUMENTS), "value": value }))
        }
    }
}

/// A revision for `file`: none, the right one, or one that is stale.
fn revision(input: &mut Input<'_>, memory: &Memory, file: &str) -> Option<Json> {
    match input.byte() % 4 {
        0 => Some(json!({ file: labcraft_engine::revision(&memory.get(format!("/p/{file}")).unwrap_or_default()) })),
        1 => Some(json!({ file: "sha256:0000" })),
        _ => None,
    }
}

/// Never `internal`; a command that fails writes nothing.
fn judge_failure(error: &CommandError, id: &str, params: &Json, before: &BTreeMap<String, Vec<u8>>, memory: &Memory) {
    assert_ne!(error.code, "internal", "{id} {params}: {}", error.message);
    assert!(snapshot(memory) == *before, "{id} {params} failed with `{}` and wrote", error.code);
}

/// Every file that a command wrote parses.
fn judge_written(result: &Json, id: &str, memory: &Memory) {
    for file in result["files"].as_array().into_iter().flatten() {
        if file["revision"].is_null() {
            continue;
        }
        let shown = file["file"].as_str().unwrap_or_default();
        let bytes = memory.get(format!("/p/{shown}")).unwrap_or_default();
        let formatted = labcraft_format::format(&bytes, &mut Interner::new(), &Limits::default());
        assert!(formatted.text.is_some(), "{id} wrote `{shown}`, which does not parse: {}", String::from_utf8_lossy(&bytes));
    }
}

fn files_of(result: &Json) -> Vec<String> {
    result["files"].as_array().into_iter().flatten().filter_map(|file| file["file"].as_str().map(str::to_owned)).collect()
}

fn work(bytes: &[u8]) {
    let memory = Arc::new(Memory::new());
    for (name, text) in PROJECT {
        memory.put(format!("/p/{name}"), *text);
    }
    let start = snapshot(&memory);
    let config = Config {
        root: "/p".into(),
        lib_paths: Vec::new(),
        limits: Limits::default(),
        shipped: shipped(),
        natives: labcraft_libs::natives(),
        clock: Arc::new(Still),
        process: 0,
    };
    let ws: Arc<dyn Workspace> = memory.clone();
    let mut session = Session::new(ws, config, false).expect("a session in memory");
    // The first command reads the files of the project, which the session follows from then on.
    let _ = session.execute("history.list", &json!({}));
    let agent = Author::Agent("fuzz".to_owned());
    let mut input = Input { bytes, at: 0 };
    // The files that an external write may change: those of the project, those the session wrote, and a new one.
    let mut written: BTreeSet<String> = PROJECT.iter().map(|(name, _)| (*name).to_owned()).collect();
    written.insert("new.lcf".to_owned());
    let mut outside = false;
    for _ in 0..MAX_STEPS {
        if input.done() {
            break;
        }
        let author = if input.byte() % 4 == 0 { agent.clone() } else { Author::User };
        let before = snapshot(&memory);
        match input.byte() % 9 {
            0..=3 => {
                let (id, mut params) = edit(&mut input, &memory);
                let file = params["file"].as_str().unwrap_or_default().to_owned();
                if let Some(revision) = revision(&mut input, &memory, &file) {
                    params["expected_revision"] = revision;
                }
                let verify = input.flag();
                match session.execute_as(&author, id, &params) {
                    Err(error) => judge_failure(&error, id, &params, &before, &memory),
                    Ok(result) => {
                        judge_written(&result, id, &memory);
                        written.extend(files_of(&result));
                        if verify && result["step"].is_u64() {
                            let after = snapshot(&memory);
                            session.execute("history.undo", &json!({})).unwrap_or_else(|error| panic!("undo after {id} {params}: {}", error.message));
                            assert!(snapshot(&memory) == before, "undo after {id} {params} does not give back the bytes before it");
                            session.execute("history.redo", &json!({})).unwrap_or_else(|error| panic!("redo after {id} {params}: {}", error.message));
                            assert!(snapshot(&memory) == after, "redo after {id} {params} does not give back the bytes after it");
                        }
                    }
                }
            }
            4 => {
                let commands: Vec<Json> = (0..1 + input.byte() % 3)
                    .map(|_| {
                        let (id, params) = edit(&mut input, &memory);
                        json!({ "id": id, "params": params })
                    })
                    .collect();
                let params = json!({ "commands": commands });
                match session.execute_as(&author, "commands.batch", &params) {
                    Err(error) => judge_failure(&error, "commands.batch", &params, &before, &memory),
                    Ok(result) => {
                        judge_written(&result, "commands.batch", &memory);
                        written.extend(files_of(&result));
                    }
                }
            }
            5 | 6 => {
                let id = if input.flag() { "history.undo" } else { "history.redo" };
                match session.execute_as(&author, id, &json!({})) {
                    Err(error) => assert_ne!(error.code, "internal", "{id}: {}", error.message),
                    Ok(result) => written.extend(files_of(&result)),
                }
            }
            7 => {
                // A file written whole: a text of the project, the shortest program, or random bytes made text.
                let path = input.pick(FILES);
                let text = match input.byte() % 3 {
                    0 => String::from_utf8_lossy(&memory.get(format!("/p/{}", input.pick(FILES))).unwrap_or_default()).into_owned(),
                    1 => "labcraft 1\n".to_owned(),
                    _ => String::from_utf8_lossy(&(0..input.byte() % 64).map(|_| input.byte()).collect::<Vec<u8>>()).into_owned(),
                };
                let params = json!({ "path": path, "text": text, "check": input.flag() });
                match session.execute_as(&author, "file.write", &params) {
                    Err(error) => judge_failure(&error, "file.write", &params, &before, &memory),
                    Ok(_) => {
                        written.insert(path.to_owned());
                    }
                }
            }
            _ => {
                // An external write of random bytes, or a removal, to a file of the project.
                let known: Vec<&String> = written.iter().collect();
                let Some(file) = known.get(usize::from(input.byte()) % known.len().max(1)) else { continue };
                let path = format!("/p/{file}");
                outside = true;
                if input.byte() % 8 == 0 {
                    let _ = memory.remove_file(Path::new(&path));
                } else {
                    let bytes: Vec<u8> = (0..input.byte() % 64).map(|_| input.byte()).collect();
                    memory.put(&path, bytes);
                }
                if input.flag() {
                    session.files_changed();
                }
            }
        }
    }
    if !outside {
        let listed = session.execute("history.list", &json!({ "limit": 2 * MAX_STEPS })).expect("the history");
        let steps = listed["steps"].as_array().cloned().unwrap_or_default();
        assert!(steps.iter().all(|step| step["author"] != "external"), "a step signed `external` with no external write: {listed}");
    }
    // As many undo as there are steps give back the start.
    for _ in 0..2 * MAX_STEPS + 1 {
        match session.execute("history.undo", &json!({})) {
            Ok(_) => {}
            Err(error) if error.code == "history.empty" => break,
            Err(error) => panic!("undo back to the start: `{}` {}", error.code, error.message),
        }
    }
    assert!(snapshot(&memory) == start, "as many undo do not give back the bytes of the start");
}

fuzz_target!(|bytes: &[u8]| {
    let bytes = bytes.to_vec();
    std::thread::Builder::new().stack_size(STACK_SIZE).spawn(move || work(&bytes)).expect("a thread").join().expect("the editing");
});
