//! `library.move` through the session (commands.md 9.12, scenario 3 of acceptance-0.10.0.md): what names a function or a type follows it
//! to another library and back, and what cannot follow refuses the move. The texts expected are written by hand from the documents.

use super::library::{all, refused_with, refusing, undone_and_redone};
use super::members::project;
use super::*;

const TO_VOLTS: &str = "labcraft 1\n\nfn to_volts(raw: f64) -> (volts: f64) {\n    volts = raw\n}\n";
const READ_VOLTS: &str = "labcraft 1\n\nfn read_volts(raw: f64) -> (volts: f64) {\n    volts = to_volts(raw)\n}\n";
const WITHIN: &str =
    "labcraft 1\n\nuse core\n\n/// Whether a voltage is high enough.\nfn within(volts: f64) -> (ok: bool) {\n    ok = core.ge(volts, 1.0)\n}\n";
const CHECK: &str = "labcraft 1\n\n// The charger of the bench.\nfn check_charger(raw: f64) -> (ok: bool) {\n    volts = read_volts(raw)\n    ok = within(volts)\n}\n\nlayout {\n    node ok at (400, 80)\n    node volts at (40, 80)\n    wire volts -> ok via (300, 80) (300, 120)\n}\n";
const QUICK: &str = "labcraft 1\n\nfn quick_look(raw: f64) -> (volts: f64) {\n    volts = to_volts(raw)\n}\n";
const MANIFEST: &str = "# ours\nname = \"meas\"\nversion = \"0.1.0\"\n";
const BENCH_A: [(&str, &str); 7] = [
    ("check_charger.lcf", CHECK),
    ("quick_look.lcf", QUICK),
    ("read_volts.lcf", READ_VOLTS),
    ("to_volts.lcf", TO_VOLTS),
    ("within.lcf", WITHIN),
    ("meas/labcraft.toml", MANIFEST),
    ("bench.toml", ""),
];

fn shift(session: &mut Session, files: &[&str], folder: &str) -> Value {
    ok(session, "library.move", json!({ "files": files, "folder": folder }))
}

#[track_caller]
fn stopped(session: &mut Session, memory: &Memory, files: &[&str], folder: &str, code: &str) -> CommandError {
    refused_with(session, memory, "library.move", json!({ "files": files, "folder": folder }), code)
}

fn needs(error: &CommandError) -> Vec<String> {
    error.needs.as_ref().map(|needs| needs.files.clone()).unwrap_or_else(|| panic!("{}", error.message))
}

/// A function `name` that gives its input back.
fn same(name: &str) -> String {
    format!("labcraft 1\n\nfn {name}(x: f64) -> (y: f64) {{\n    y = x\n}}\n")
}

/// A function `name` that calls `callee`, with these `use` lines.
fn calling(name: &str, uses: &[&str], callee: &str) -> String {
    let uses: String = uses.iter().map(|library| format!("use {library}\n")).collect();
    let uses = if uses.is_empty() { uses } else { format!("{uses}\n") };
    format!("labcraft 1\n\n{uses}fn {name}(x: f64) -> (y: f64) {{\n    y = {callee}(x)\n}}\n")
}

// Scenario 3.

#[test]
fn a_function_goes_to_a_library_and_its_calls_follow() {
    let (mut session, memory) = project(&BENCH_A);
    let before = all(&memory);
    let result = shift(&mut session, &["within.lcf"], "meas");
    let check = CHECK.replace("labcraft 1\n\n", "labcraft 1\n\nuse meas\n\n").replace("= within", "= meas.within");
    assert_eq!(text(&memory, "/p/check_charger.lcf"), check, "its layout has not moved");
    assert_eq!(text(&memory, "/p/meas/within.lcf"), WITHIN);
    assert!(memory.get("/p/within.lcf").is_none());
    assert_eq!(text(&memory, "/p/meas/labcraft.toml"), MANIFEST);
    assert_eq!((&result["summary"]["errors"], &result["summary"]["warnings"]), (&json!(0), &json!(0)));
    assert_eq!(result["names"], json!({ "library": "meas", "folder": "meas", "files": ["meas/within.lcf"] }));
    assert_eq!(result["made_public"], json!([]));
    undone_and_redone(&mut session, &memory, &before);
}

#[test]
fn what_would_stay_behind_is_named_and_moves_in_the_same_step() {
    let (mut session, memory) = project(&BENCH_A);
    let before = all(&memory);
    let error = stopped(&mut session, &memory, &["read_volts.lcf"], "meas", "library.left_behind");
    assert_eq!(needs(&error), ["to_volts.lcf"]);
    assert_eq!(error.to_json()["error"]["needs"], json!(["to_volts.lcf"]));
    assert!(error.message.contains("`read_volts.lcf` uses `to_volts`"), "{}", error.message);
    let result = shift(&mut session, &["read_volts.lcf", "to_volts.lcf"], "meas");
    assert_eq!(result["summary"]["errors"], json!(0));
    assert_eq!(text(&memory, "/p/meas/read_volts.lcf"), READ_VOLTS);
    assert_eq!(
        text(&memory, "/p/quick_look.lcf"),
        QUICK.replace("labcraft 1\n\n", "labcraft 1\n\nuse meas\n\n").replace("to_volts", "meas.to_volts")
    );
    // Moved back to the root, the files are what they were, byte for byte.
    shift(&mut session, &["meas/read_volts.lcf", "meas/to_volts.lcf"], ".");
    assert_eq!(all(&memory), before);
}

/// `needs` holds all that would have to come, and not only what the files given use.
#[test]
fn needs_is_complete() {
    let (mut session, memory) = project(&[
        ("a.lcf", &calling("a", &[], "b")),
        ("b.lcf", &calling("b", &[], "c")),
        ("c.lcf", &calling("c", &[], "d")),
        ("d.lcf", &same("d")),
        ("e.lcf", &calling("e", &[], "a")),
        ("meas/labcraft.toml", MANIFEST),
    ]);
    let error = stopped(&mut session, &memory, &["a.lcf"], "meas", "library.left_behind");
    let more = needs(&error);
    assert_eq!(more, ["b.lcf", "c.lcf", "d.lcf"]);
    let all: Vec<&str> = std::iter::once("a.lcf").chain(more.iter().map(String::as_str)).collect();
    assert_eq!(shift(&mut session, &all, "meas")["summary"]["errors"], json!(0));
}

/// Home again, what stays in the library and uses it would have to come: nothing can use the root.
#[test]
fn what_uses_a_function_that_goes_to_the_root_must_come_too() {
    let (mut session, memory) = project(&[
        ("meas/to_volts.lcf", TO_VOLTS),
        ("meas/read_volts.lcf", READ_VOLTS),
        ("meas/both.lcf", &calling("both", &[], "read_volts")),
        ("other/user.lcf", &calling("user", &["meas"], "meas.within")),
        ("meas/within.lcf", &same("within")),
    ]);
    let error = stopped(&mut session, &memory, &["meas/to_volts.lcf"], ".", "library.left_behind");
    assert_eq!(needs(&error), ["meas/both.lcf", "meas/read_volts.lcf"]);
    // Another library uses it: no move of more files of `meas` would do.
    let error = stopped(&mut session, &memory, &["meas/within.lcf"], ".", "library.left_behind");
    assert_eq!(needs(&error), [""; 0]);
    assert!(error.message.contains("`other/user.lcf`"), "{}", error.message);
}

#[test]
fn two_libraries_never_use_each_other() {
    let (mut session, memory) = project(&[
        ("dsp/filter.lcf", &calling("filter", &["meas"], "meas.within")),
        ("meas/within.lcf", &same("within")),
        ("meas/twice.lcf", &same("twice")),
        ("meas/user.lcf", &calling("user", &[], "twice")),
    ]);
    // `dsp` uses `meas` already, and `user`, which stays in `meas`, would use `dsp`.
    let error = stopped(&mut session, &memory, &["meas/twice.lcf"], "dsp", "library.left_behind");
    assert!(error.message.contains("would use each other"), "{}", error.message);
    assert!(error.message.contains("`meas/user.lcf`") && error.message.contains("`dsp/filter.lcf`"), "{}", error.message);
    let more = needs(&error);
    assert_eq!(more.len(), 1, "{more:?}");
    let files = ["meas/twice.lcf", more[0].as_str()];
    assert_eq!(shift(&mut session, &files, "dsp")["summary"]["errors"], json!(0));
}

/// A file that keeps a `use` that no name of it goes through uses that library all the same.
#[test]
fn an_idle_use_counts_in_a_cycle_and_no_library_uses_itself() {
    let idle = same("idle").replace("labcraft 1\n\n", "labcraft 1\n\nuse dsp\n\n");
    let (mut session, memory) = project(&[
        ("meas/idle.lcf", &idle),
        ("meas/twice.lcf", &same("twice")),
        ("meas/user.lcf", &calling("user", &[], "twice")),
        ("dsp/f.lcf", &same("f")),
    ]);
    stopped(&mut session, &memory, &["meas/user.lcf"], "dsp", "library.left_behind");
    let result = shift(&mut session, &["meas/idle.lcf"], "dsp");
    assert_eq!(text(&memory, "/p/dsp/idle.lcf"), same("idle"), "a library does not import itself");
    assert_eq!(result["summary"]["errors"], json!(0));
}

#[test]
fn a_private_function_that_stays_refuses_what_calls_it() {
    let private = MANIFEST.replace("version", "private = [\"to_volts\"]\nversion");
    let (mut session, memory) =
        project(&[("meas/to_volts.lcf", TO_VOLTS), ("meas/read_volts.lcf", READ_VOLTS), ("meas/labcraft.toml", &private), ("dsp/f.lcf", &same("f"))]);
    let before = all(&memory);
    for folder in ["dsp", "."] {
        let error = stopped(&mut session, &memory, &["meas/read_volts.lcf"], folder, "library.left_behind");
        assert_eq!(needs(&error), ["meas/to_volts.lcf"]);
        assert!(error.message.contains("private to `meas`"), "{}", error.message);
    }
    let result = shift(&mut session, &["meas/read_volts.lcf", "meas/to_volts.lcf"], "dsp");
    assert_eq!(result["made_public"], json!(["to_volts"]), "it arrives public");
    assert_eq!(text(&memory, "/p/meas/labcraft.toml"), MANIFEST);
    assert_eq!(result["summary"]["warnings"], json!(0));
    undone_and_redone(&mut session, &memory, &before);
}

#[test]
fn a_value_named_as_the_library_refuses_the_move_with_its_file() {
    let taken = CHECK.replace("volts", "meas").replace("read_meas", "read_volts");
    let (mut session, memory) = project(&BENCH_A);
    memory.put("/p/check_charger.lcf", taken);
    let error = stopped(&mut session, &memory, &["within.lcf"], "meas", "name.taken");
    assert!(error.message.contains("`check_charger.lcf`") && error.message.contains("`meas`"), "{}", error.message);
}

// Each form of a name.

const RANGE: &str = "labcraft 1\n\ntype Range = enum { Low, High, At(f64) }\n";
const STEP: &str = "labcraft 1\n\ntype Step = struct { low: f64, name: string }\n";

/// Each form, as the root writes it and as it writes it once `f`, `Range` and `Step` are in `lib`.
const FORMS: [(&str, &str); 16] = [
    ("a call", "fn user(x: f64) -> (y: f64) {\n    y = @f(x)\n}\n"),
    ("a reference", "fn user(x: f64) -> (y: f64) {\n    y = core.call(@f, x)\n}\n"),
    ("an array of one function", "fn user(x: f64) -> (y: f64) {\n    y, _ = first([@f], x)\n}\n"),
    ("an array of functions", "fn user(x: f64) -> (y: f64) {\n    y, _ = first([@f, @f], x)\n}\n"),
    ("a default that is a function", "fn user(x: f64, measure: fn(f64) -> (f64) = @f) -> (y: f64) {\n    y = core.call(measure, x)\n}\n"),
    ("types of a signature", "fn user(r: @Range, p: fn(@Range) -> (@Step)) -> (y: @Range) {\n    y = r\n}\n"),
    ("types in arrays", "fn user(steps: [@Step]) -> (all: [@Step]) {\n    all = steps\n}\n"),
    ("a default that is a variant", "fn user(r: @Range = @Range.Low) -> (y: @Range) {\n    y = r\n}\n"),
    ("a default that is a variant with a value", "fn user(r: @Range = @Range.At(1.0)) -> (y: @Range) {\n    y = r\n}\n"),
    ("a construction and a field", "fn user(x: f64) -> (y: f64) {\n    made = @Step { low: x, name: \"@\" }\n    y = made.low\n}\n"),
    (
        "a variant, bare and with a value",
        "fn user(x: f64) -> (a: @Range, b: @Range) {\n    a = @Range.At(x)\n    b = core.select(true, @Range.Low, @Range.High)\n}\n",
    ),
    (
        "a pattern",
        "fn user(range: @Range) -> (y: f64) {\n    y = match range {\n        @Range.Low, @Range.High => yield 0.0\n        @Range.At(x) => yield x\n    }\n}\n",
    ),
    (
        "a loop, its carry and its calls",
        "fn user(xs: [f64]) -> (r: @Range, y: [f64]) {\n    r, y = for x in xs, carry r: @Range = @Range.Low {\n        got = @f(x)\n        next r = @Range.At(got)\n        collect got\n    }\n}\n",
    ),
    ("an argument of a type", "fn user() -> (q: queue<@Step>) {\n    q, _ = queue.new<@Step>(1)\n}\n"),
    ("an alias", "type Alias = @Range\n"),
    ("a type of types", "type Holder = struct { r: @Range, s: [@Step], a: struct { one: @Step } }\n"),
];

fn form(body: &str, prefix: &str) -> String {
    let mut uses: Vec<&str> = ["core", "queue"].into_iter().filter(|library| body.contains(&format!("{library}."))).collect();
    if !prefix.is_empty() {
        uses.push(prefix.trim_end_matches('.'));
        uses.sort_unstable();
    }
    let uses: String = uses.iter().map(|library| format!("use {library}\n")).collect();
    let uses = if uses.is_empty() { uses } else { format!("{uses}\n") };
    // `\"@\"` is a text, which is left as it is.
    format!("labcraft 1\n\n{uses}{}", body.replace("\"@\"", "\"#\"").replace('@', prefix).replace("\"#\"", "\"@\""))
}

fn forms_through(folder: &str, prefix: &str) {
    let first = "labcraft 1\n\nuse array\nuse core\n\nfn first(all: [fn(f64) -> (f64)], x: f64, err: error = none) -> (y: f64, err: error) {\n    one, err = array.get(all, 0, err: err)\n    y = core.call(one, x)\n}\n";
    for (what, body) in FORMS {
        let file = if body.starts_with("type Alias") {
            "Alias.lct"
        } else if body.starts_with("type") {
            "Holder.lct"
        } else {
            "user.lcf"
        };
        let bare = form(body, "");
        let (mut session, memory) = project(&[
            ("f.lcf", &same("f")),
            ("Range.lct", RANGE),
            ("Step.lct", STEP),
            ("first.lcf", first),
            (file, &bare),
            (&format!("{folder}/labcraft.toml"), "version = \"1.0.0\"\n"),
        ]);
        let before = all(&memory);
        let checked = ok(&mut session, "library.check", json!({}));
        assert_eq!(checked["summary"]["errors"], json!(0), "{what}: {checked}\n{bare}");
        ok(&mut session, "file.format", json!({ "path": file }));
        assert_eq!(text(&memory, &format!("/p/{file}")), bare, "{what}: canonical");
        let result = shift(&mut session, &["f.lcf", "Range.lct", "Step.lct"], folder);
        assert_eq!(text(&memory, &format!("/p/{file}")), form(body, prefix), "{what}");
        assert_eq!(result["summary"]["errors"], json!(0), "{what}");
        let moved = ["f.lcf", "Range.lct", "Step.lct"].map(|file| format!("{folder}/{file}"));
        shift(&mut session, &moved.each_ref().map(String::as_str), ".");
        assert_eq!(all(&memory), before, "{what}: and back");
    }
}

/// A function may bear the name of a type, one of the language or of another library: only what the name means where it stands follows.
#[test]
fn a_function_named_as_a_type_is_no_type() {
    let user = "labcraft 1\n\nfn user(x: f64) -> (y: f64) {\n    y = f64(x)\n}\n";
    let (mut session, memory) = project(&[("f64.lcf", &same("f64")), ("user.lcf", user), ("lib/g.lcf", &same("g"))]);
    let before = all(&memory);
    let result = shift(&mut session, &["f64.lcf"], "lib");
    let after = user.replace("fn user", "use lib\n\nfn user").replace("= f64(", "= lib.f64(");
    assert_eq!(text(&memory, "/p/user.lcf"), after);
    assert_eq!((text(&memory, "/p/lib/f64.lcf"), &result["summary"]["errors"]), (same("f64"), &json!(0)));
    shift(&mut session, &["lib/f64.lcf"], ".");
    assert_eq!(all(&memory), before);
}

#[test]
fn each_form_of_a_name_follows_to_a_library_and_back() {
    forms_through("lib", "lib.");
}

#[test]
fn each_form_of_a_name_follows_to_a_sub_library_and_back() {
    forms_through("bench/lib", "bench.lib.");
}

#[test]
fn the_default_of_an_element_follows_its_type() {
    let main = "labcraft 1\n\nfn main() -> () {}\n\npanel {\n    control mode: ring(default: Range.High)\n}\n";
    let (mut session, memory) =
        project(&[("main.lcf", main), ("Range.lct", "labcraft 1\n\ntype Range = enum { Low, High }\n"), ("lib/f.lcf", &same("f"))]);
    let before = all(&memory);
    let checked = ok(&mut session, "library.check", json!({}));
    assert_eq!(checked["summary"]["errors"], json!(0), "{checked}");
    shift(&mut session, &["Range.lct"], "lib");
    let after = main.replace("fn main", "use lib\n\nfn main").replace("Range", "lib.Range");
    assert_eq!(text(&memory, "/p/main.lcf"), after);
    shift(&mut session, &["lib/Range.lct"], ".");
    assert_eq!(all(&memory), before);
}

// From one library to another.

#[test]
fn the_names_of_a_file_moved_are_those_of_its_new_place() {
    let user = "labcraft 1\n\nuse dsp\nuse meas.raw\n\nfn user(x: f64) -> (y: f64) {\n    a = twice(x)\n    b = dsp.f(a)\n    y = meas.raw.g(b)\n}\n";
    let (mut session, memory) = project(&[
        ("meas/labcraft.toml", MANIFEST),
        ("meas/user.lcf", user),
        ("meas/twice.lcf", &same("twice")),
        ("meas/raw/g.lcf", &same("g")),
        ("dsp/f.lcf", &same("f")),
        ("main.lcf", &calling("main", &["meas"], "meas.user")),
    ]);
    let before = all(&memory);
    shift(&mut session, &["meas/user.lcf"], "dsp");
    // What stays in `meas` gets its name, what is in `dsp` loses it, and the third library keeps its own.
    let after = user.replace("use dsp\n", "use meas\n").replace("= twice", "= meas.twice").replace("dsp.f", "f");
    assert_eq!(text(&memory, "/p/dsp/user.lcf"), after);
    assert_eq!(text(&memory, "/p/main.lcf"), calling("main", &["dsp"], "dsp.user"));
    shift(&mut session, &["dsp/user.lcf"], "meas");
    assert_eq!(all(&memory), before);
}

/// `libs/meas` names itself `meas` in its files (spec 4.2), and the root names it `libs.meas`.
#[test]
fn a_library_that_names_itself_is_named_so_from_inside() {
    let g = calling("g", &["meas"], "meas.f");
    let (mut session, memory) = project(&[
        ("libs/meas/labcraft.toml", MANIFEST),
        ("libs/meas/f.lcf", &same("f")),
        ("libs/meas/h.lcf", &same("h")),
        ("libs/meas/raw/g.lcf", &g),
        ("libs/meas/raw/k.lcf", &calling("k", &["meas"], "meas.h")),
        ("main.lcf", &calling("main", &["libs.meas.raw"], "libs.meas.raw.g")),
    ]);
    let before = all(&memory);
    shift(&mut session, &["libs/meas/raw/g.lcf"], ".");
    assert_eq!(text(&memory, "/p/g.lcf"), calling("g", &["libs.meas"], "libs.meas.f"));
    assert_eq!(text(&memory, "/p/main.lcf"), calling("main", &[], "g"));
    // The way back needs `main` to name it again.
    shift(&mut session, &["g.lcf"], "libs/meas/raw");
    assert_eq!(all(&memory), before);
    // From the library down to its sub-library.
    let result = shift(&mut session, &["libs/meas/h.lcf"], "libs/meas/raw");
    assert_eq!(text(&memory, "/p/libs/meas/raw/k.lcf"), calling("k", &[], "h"));
    assert_eq!(result["summary"]["errors"], json!(0));
}

/// A library opened alone, whose manifest gives a name to the root: its sub-libraries can use it (spec 4.2).
#[test]
fn a_root_with_a_name_can_be_used() {
    let (mut session, memory) =
        project(&[("labcraft.toml", MANIFEST), ("f.lcf", &calling("f", &[], "g")), ("g.lcf", &same("g")), ("raw/h.lcf", &same("h"))]);
    let before = all(&memory);
    let result = shift(&mut session, &["f.lcf"], "raw");
    assert_eq!(text(&memory, "/p/raw/f.lcf"), calling("f", &["meas"], "meas.g"));
    assert_eq!(result["summary"]["errors"], json!(0));
    let result = shift(&mut session, &["raw/f.lcf"], ".");
    assert_eq!(result["names"]["library"], json!("meas"));
    assert_eq!(all(&memory), before);
}

#[test]
fn a_use_stays_while_a_name_needs_it_and_its_comment_always() {
    let user = "labcraft 1\n\nuse meas // the readings\n\nfn user(x: f64) -> (y: f64) {\n    a = meas.f(x)\n    y = meas.g(a)\n}\n";
    let (mut session, memory) = project(&[("user.lcf", user), ("meas/f.lcf", &same("f")), ("meas/g.lcf", &same("g")), ("dsp/h.lcf", &same("h"))]);
    shift(&mut session, &["meas/f.lcf"], "dsp");
    assert_eq!(text(&memory, "/p/user.lcf"), user.replace("use meas", "use dsp\nuse meas").replace("meas.f", "dsp.f"));
    shift(&mut session, &["meas/g.lcf"], "dsp");
    let after = text(&memory, "/p/user.lcf");
    assert!(after.contains("// the readings") && !after.contains("use meas"), "{after}");
    assert!(after.contains("y = dsp.g(a)"), "{after}");
}

/// The last file leaves a folder without a manifest, which is no library any more: an idle `use` of it goes too.
#[test]
fn the_use_of_a_library_that_is_no_more_goes() {
    let idle = same("idle").replace("labcraft 1\n\n", "labcraft 1\n\nuse meas\n\n");
    let (mut session, memory) = project(&[("idle.lcf", &idle), ("meas/f.lcf", &same("f"))]);
    let before = all(&memory);
    let result = shift(&mut session, &["meas/f.lcf"], ".");
    assert_eq!(text(&memory, "/p/idle.lcf"), same("idle"));
    assert_eq!(result["summary"]["errors"], json!(0));
    undone_and_redone(&mut session, &memory, &before);
}

#[test]
fn a_folder_that_is_no_library_yet_becomes_one() {
    let (mut session, memory) = project(&BENCH_A);
    memory.put_folder("/p/plain");
    let result = shift(&mut session, &["within.lcf"], "plain");
    assert_eq!(result["summary"]["errors"], json!(0));
    assert!(memory.get("/p/plain/labcraft.toml").is_none());
    assert!(text(&memory, "/p/check_charger.lcf").contains("ok = plain.within(volts)"));
    // A folder that no `use` can name, and one whose name is taken.
    memory.put_folder("/p/two words");
    memory.put_folder("/p/core");
    stopped(&mut session, &memory, &["to_volts.lcf"], "two words", "name.invalid");
    stopped(&mut session, &memory, &["to_volts.lcf"], "core", "name.taken");
}

// What is refused.

#[test]
fn what_cannot_be_moved_is_refused_and_nothing_is_written() {
    let (mut session, memory) = project(&BENCH_A);
    memory.put("/p/dsp/Within.lct", "labcraft 1\n\ntype Within = f64\n");
    memory.put("/p/dsp/f.lcf", same("f"));
    for (files, folder, code) in [
        (&[][..], "meas", "params.invalid"),
        (&["within.lcf", "dsp/f.lcf"], "meas", "params.invalid"),
        (&["bench.toml"], "meas", "path.invalid"),
        (&["nowhere.lcf"], "meas", "path.not_found"),
        (&["within.lcf"], "nowhere", "path.not_found"),
        (&["within.lcf"], "../out", "path.outside_project"),
        // A type of that name, case aside.
        (&["within.lcf"], "dsp", "path.exists"),
    ] {
        stopped(&mut session, &memory, files, folder, code);
    }
    let many = vec!["within.lcf"; 257];
    stopped(&mut session, &memory, &many, "meas", "params.invalid");
    let stale = json!({ "files": ["within.lcf"], "folder": "meas", "expected_revision": { "check_charger.lcf": sha("other") } });
    refused_with(&mut session, &memory, "library.move", stale, "file.stale");
    let batch = json!({ "commands": [{ "id": "library.move", "params": { "files": ["within.lcf"], "folder": "meas" } }] });
    refused_with(&mut session, &memory, "commands.batch", batch, "params.invalid");
    assert_eq!(shift(&mut session, &["within.lcf"], ".")["step"], Value::Null, "it is there already");
}

/// A value hides a function passed by its name, and a function cannot bear the name of a library that its library imports (R-1).
#[test]
fn a_name_that_would_mean_something_else_is_taken() {
    let user = "labcraft 1\n\nuse core\nuse meas\n\nfn user(f: f64) -> (y: f64) {\n    y = core.call(meas.f, f)\n}\n";
    let (mut session, memory) = project(&[("user.lcf", user), ("meas/f.lcf", &same("f")), ("meas/core.lcf", &same("core"))]);
    let error = stopped(&mut session, &memory, &["meas/f.lcf"], ".", "name.taken");
    assert!(error.message.contains("`user.lcf`"), "{}", error.message);
    stopped(&mut session, &memory, &["meas/core.lcf"], ".", "name.taken");
    // A type that arrives where a value has its name.
    let value = "labcraft 1\n\nfn held(Range: f64) -> (y: f64) {\n    y = Range\n}\n";
    memory.put("/p/held.lcf", value);
    memory.put("/p/meas/Range.lct", RANGE);
    ok(&mut session, "library.check", json!({}));
    let error = stopped(&mut session, &memory, &["meas/Range.lct"], ".", "name.taken");
    assert!(error.message.contains("`held.lcf`"), "{}", error.message);
}

#[test]
fn only_a_file_that_names_what_is_moved_must_read() {
    let (mut session, memory) = project(&BENCH_A);
    memory.put("/p/broken.lcf", "labcraft 1\n\nfn broken( {\n    y = within(x)\n");
    let error = stopped(&mut session, &memory, &["within.lcf"], "meas", "file.unparsed");
    assert!(error.message.contains("`broken.lcf`"), "{}", error.message);
    stopped(&mut session, &memory, &["broken.lcf"], "meas", "file.unparsed");
    memory.put("/p/broken.lcf", "labcraft 1\n\nfn broken( {\n");
    shift(&mut session, &["within.lcf"], "meas");
    // One that a file moved uses, and that does not read, cannot come.
    memory.put("/p/user.lcf", calling("user", &[], "broken"));
    ok(&mut session, "library.check", json!({}));
    let error = stopped(&mut session, &memory, &["user.lcf"], "meas", "library.left_behind");
    assert_eq!(needs(&error), [""; 0]);
}

/// The table `dependencies` of a library is for its files alone (spec 4.3).
#[test]
fn a_library_of_another_folder_that_the_new_place_does_not_have_is_missing() {
    let (mut session, memory) = project(&[
        ("meas/labcraft.toml", "[dependencies]\nshared = { path = \"../../shared\" }\n"),
        ("meas/user.lcf", &calling("user", &["shared"], "shared.f")),
        ("dsp/g.lcf", &same("g")),
    ]);
    memory.put("/shared/f.lcf", same("f"));
    assert_eq!(ok(&mut session, "library.check", json!({}))["summary"]["errors"], json!(0));
    let error = stopped(&mut session, &memory, &["meas/user.lcf"], "dsp", "library.missing");
    assert!(error.message.contains("shared"), "{}", error.message);
}

#[test]
fn a_function_that_its_manifest_marks_is_not_moved() {
    let native = "labcraft 1\n\nextern rust(crate: \"tool\", function: \"g\")\nfn g(x: f64, err: error = none) -> (y: f64, err: error)\n";
    let (mut session, memory) = project(&[("meas/g.lcf", native), ("meas/labcraft.toml", "always = [\"g\"]\n"), ("dsp/f.lcf", &same("f"))]);
    let error = stopped(&mut session, &memory, &["meas/g.lcf"], "dsp", "params.invalid");
    assert!(error.message.contains("`always`"), "{}", error.message);
    memory.put("/p/meas/labcraft.toml", "version = \"1.0.0\"\n");
    shift(&mut session, &["meas/g.lcf"], "dsp");
    assert_eq!(text(&memory, "/p/dsp/g.lcf"), native);
}

// A library made by the move.

fn making(session: &mut Session, files: &[&str], folder: &str) -> Value {
    ok(session, "library.move", json!({ "files": files, "folder": folder, "create": true }))
}

/// `Move to ▸ New library…` of the window: the library and what goes in it are one step.
#[test]
fn a_library_is_made_by_the_step_that_moves_into_it() {
    let (mut session, memory) = project(&BENCH_A);
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_function", json!({ "function": "within" }));
    let before = all(&memory);
    let result = making(&mut session, &["within.lcf"], "limits");
    assert_eq!(text(&memory, "/p/limits/labcraft.toml"), "name = \"limits\"\nversion = \"0.1.0\"\n", "as `library.create` writes it");
    assert_eq!(text(&memory, "/p/limits/within.lcf"), WITHIN);
    let check = CHECK.replace("labcraft 1\n\n", "labcraft 1\n\nuse limits\n\n").replace("= within", "= limits.within");
    assert_eq!(text(&memory, "/p/check_charger.lcf"), check);
    assert_eq!(result["names"], json!({ "library": "limits", "folder": "limits", "files": ["limits/within.lcf"] }));
    assert_eq!((&result["summary"]["errors"], &result["summary"]["warnings"]), (&json!(0), &json!(0)));
    assert_eq!(session.view().main.function.as_deref(), Some("limits.within"));
    undone_and_redone(&mut session, &memory, &before);
    assert_eq!(session.view().main.function.as_deref(), Some("within"));
    // The folders on the way are made too, and go with it.
    making(&mut session, &["read_volts.lcf", "to_volts.lcf"], "bench/meas/raw");
    assert_eq!(text(&memory, "/p/bench/meas/raw/labcraft.toml"), "name = \"raw\"\nversion = \"0.1.0\"\n");
    assert_eq!(text(&memory, "/p/quick_look.lcf"), calling_raw(QUICK));
    undone_and_redone(&mut session, &memory, &before);
}

fn calling_raw(text: &str) -> String {
    text.replace("labcraft 1\n\n", "labcraft 1\n\nuse bench.meas.raw\n\n").replace("to_volts", "bench.meas.raw.to_volts")
}

/// From a library that has no manifest and holds nothing more: it is one no more, and the new one is under it.
#[test]
fn the_last_functions_of_a_library_go_to_a_new_one_under_it() {
    let (mut session, memory) = project(&[("meas/f.lcf", &same("f")), ("main.lcf", &calling("main", &["meas"], "meas.f"))]);
    let before = all(&memory);
    let result = making(&mut session, &["meas/f.lcf"], "meas/raw");
    assert_eq!(text(&memory, "/p/main.lcf"), calling("main", &["meas.raw"], "meas.raw.f"));
    assert_eq!((&result["summary"]["errors"], &result["summary"]["warnings"]), (&json!(0), &json!(0)));
    undone_and_redone(&mut session, &memory, &before);
}

/// What refuses the library or the move leaves no folder behind, and `create` never fills a library that is there.
#[test]
fn a_library_that_cannot_be_made_or_filled_leaves_nothing() {
    let taken = CHECK.replace("volts", "limits").replace("read_limits", "read_volts");
    let (mut session, memory) = project(&BENCH_A);
    for (files, folder, code, parameter) in [
        (["within.lcf"], "meas", "path.exists", "folder"),
        (["within.lcf"], ".", "path.exists", "folder"),
        (["within.lcf"], "Meas", "path.invalid", "folder"),
        (["within.lcf"], "2nd", "name.invalid", "folder"),
        (["within.lcf"], "core", "name.taken", "folder"),
        (["read_volts.lcf"], "limits", "library.left_behind", "files"),
        (["absent.lcf"], "limits", "path.not_found", "files"),
    ] {
        let error = refused_with(&mut session, &memory, "library.move", json!({ "files": files, "folder": folder, "create": true }), code);
        assert_eq!(error.parameter.as_deref(), Some(parameter), "{folder}: {}", error.message);
    }
    let error = refused_with(
        &mut session,
        &memory,
        "library.move",
        json!({ "files": ["read_volts.lcf"], "folder": "limits", "create": true }),
        "library.left_behind",
    );
    assert_eq!(needs(&error), ["to_volts.lcf"]);
    // Without `create`, a name mistyped makes no library.
    stopped(&mut session, &memory, &["within.lcf"], "limits", "path.not_found");
    let (mut session, memory) = project(&[&[("check_charger.lcf", taken.as_str())], &BENCH_A[1..]].concat());
    let error =
        refused_with(&mut session, &memory, "library.move", json!({ "files": ["within.lcf"], "folder": "limits", "create": true }), "name.taken");
    assert!(error.message.contains("`check_charger.lcf`") && error.message.contains("`limits`"), "{}", error.message);
    assert_eq!(error.parameter.as_deref(), Some("folder"), "another name for the library mends it");
    // The name of the library that the file leaves, and has to use from there: no other name for the new one would do.
    let reads = READ_VOLTS.replace("(raw", "(meas");
    let (mut session, memory) =
        project(&[("meas/labcraft.toml", MANIFEST), ("meas/read_volts.lcf", reads.as_str()), ("meas/to_volts.lcf", TO_VOLTS)]);
    let params = json!({ "files": ["meas/read_volts.lcf"], "folder": "limits", "create": true });
    let error = refused_with(&mut session, &memory, "library.move", params, "name.taken");
    assert!(error.message.contains("`meas`"), "{}", error.message);
    assert_eq!(error.parameter.as_deref(), Some("files"));
}

// What is open, and what the system refuses.

#[test]
fn the_tabs_follow_through_undo_and_redo() {
    let (mut session, _) = project(&[
        ("main.lcf", &calling("main", &["meas"], "meas.f")),
        ("meas/f.lcf", &same("f")),
        ("meas/Range.lct", RANGE),
        ("libs/dsp/g.lcf", &same("g")),
    ]);
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_file", json!({ "file": "meas/Range.lct" }));
    ok(&mut session, "view.show_function", json!({ "function": "meas.f" }));
    let shown = |session: &Session| {
        let view = session.view();
        (view.main.function.clone(), view.opened.clone())
    };
    let before = shown(&session);
    for (from, to, name) in [("meas", "libs/dsp", "libs.dsp.f"), ("libs/dsp", ".", "f"), (".", "meas", "meas.f")] {
        let file = |name: &str| if from == "." { name.to_owned() } else { format!("{from}/{name}") };
        shift(&mut session, &[&file("f.lcf"), &file("Range.lct")], to);
        let after = shown(&session);
        assert_eq!(after.0.as_deref(), Some(name));
        let ty = if to == "." { "Range.lct".to_owned() } else { format!("{to}/Range.lct") };
        assert!(after.1.contains(&crate::view::Opened::Type(ty)), "{:?}", after.1);
        assert_eq!(after.1.len(), before.1.len());
        ok(&mut session, "history.undo", json!({}));
        ok(&mut session, "history.redo", json!({}));
        assert_eq!(shown(&session), after);
    }
    for _ in 0..3 {
        ok(&mut session, "history.undo", json!({}));
    }
    assert_eq!(shown(&session), before);
}

/// Each change refused in turn, at the move, its undo and its redo: all of it is given back, and it works the next time.
#[test]
fn a_change_that_the_system_refuses_leaves_nothing_half_done() {
    let (mut session, memory, refusing) = refusing();
    // The manifest is not changed; `read_volts` and `to_volts` are removed and written, and `check_charger` is written.
    let (params, changes) = (json!({ "files": ["meas/read_volts.lcf", "meas/to_volts.lcf"], "folder": "meas/raw" }), 5);
    let before = all(&memory);
    for at in 1..=changes {
        refusing.refuse(at);
        refused_with(&mut session, &memory, "library.move", params.clone(), "file.unwritable");
    }
    refusing.refuse(changes + 1);
    ok(&mut session, "library.move", params);
    let after = all(&memory);
    for (id, held) in [("history.undo", &before), ("history.redo", &after)] {
        for at in 1..=changes {
            refusing.refuse(at);
            refused_with(&mut session, &memory, id, json!({}), "file.unwritable");
        }
        refusing.refuse(0);
        ok(&mut session, id, json!({}));
        assert_eq!(all(&memory), *held, "{id}");
    }
    assert_eq!(session.history.len(), 1, "nothing was taken for a write from outside");
}

/// `needs` never names a file that the command would refuse in its turn.
#[test]
fn needs_holds_no_file_that_cannot_go() {
    let private = "private = [\"g\"]\n";
    let (mut session, memory) = project(&[
        ("meas/labcraft.toml", private),
        ("meas/f.lcf", &calling("f", &[], "g")),
        ("meas/g.lcf", &same("g")),
        ("dsp/G.lct", "labcraft 1\n\ntype G = f64\n"),
    ]);
    let error = stopped(&mut session, &memory, &["meas/f.lcf"], "dsp", "library.left_behind");
    assert_eq!(needs(&error), [""; 0], "`dsp` has a name `G`");
    ok(&mut session, "file.delete", json!({ "path": "dsp/G.lct" }));
    memory.put_folder("/p/dsp");
    let error = stopped(&mut session, &memory, &["meas/f.lcf"], "dsp", "library.left_behind");
    assert_eq!(needs(&error), ["meas/g.lcf"]);
}

/// `use a.b` means `a/b`: no `use` names the folder `a.b`.
#[test]
fn a_folder_whose_name_holds_a_dot_takes_nothing() {
    let (mut session, memory) = project(&[("f.lcf", &same("f"))]);
    memory.put_folder("/p/a.b");
    stopped(&mut session, &memory, &["f.lcf"], "a.b", "name.invalid");
}

/// A cycle that is there already is said on the first of its files: another one says it once that file is gone.
#[test]
fn a_file_leaves_a_cycle_that_was_there() {
    let (mut session, memory) = project(&[
        ("a/x.lcf", &calling("x", &["b"], "b.z")),
        ("a/y.lcf", &calling("y", &["b"], "b.z")),
        ("a/w.lcf", &same("w")),
        ("b/z.lcf", &calling("z", &["a"], "a.w")),
        ("c/v.lcf", &same("v")),
    ]);
    shift(&mut session, &["a/x.lcf"], "c");
    assert_eq!(text(&memory, "/p/c/x.lcf"), calling("x", &["b"], "b.z"));
}

/// More errors than a report lists: those that enter the list as the paths change are not new.
#[test]
fn the_errors_past_the_end_of_a_report_are_not_new() {
    let lines: String = (0..600).map(|at| format!("    a{at} = nothing{at}(x)\n")).collect();
    let wrong = |name: &str| same(name).replace("    y = x\n", &format!("{lines}    y = x\n"));
    let (mut session, _) = project(&[("a/f.lcf", &wrong("f")), ("b/g.lcf", &wrong("g")), ("z/h.lcf", &same("h"))]);
    let result = shift(&mut session, &["a/f.lcf"], "z");
    assert_eq!(result["names"]["files"], json!(["z/f.lcf"]));
}

/// A file that does not bear the name of its function (`LC2023`) keeps its tab, which the window names by the file.
#[test]
fn the_tab_of_a_file_of_another_name_follows() {
    let (mut session, _) = project(&[("meas/copy.lcf", &same("f")), ("dsp/g.lcf", &same("g"))]);
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_function", json!({ "function": "meas.copy" }));
    shift(&mut session, &["meas/copy.lcf"], "dsp");
    assert_eq!(session.view().main.function.as_deref(), Some("dsp.copy"));
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(session.view().main.function.as_deref(), Some("meas.copy"));
}

/// The folder `a.b` has a name of two segments in the window, and one on the disk.
#[test]
fn a_rename_in_a_folder_whose_name_holds_a_dot_keeps_the_tab() {
    let (mut session, _) = project(&[("a.b/f.lcf", &same("f"))]);
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_function", json!({ "function": "a.b.f" }));
    ok(&mut session, "function.rename", json!({ "file": "a.b/f.lcf", "name": "g" }));
    assert_eq!(session.view().main.function.as_deref(), Some("a.b.g"));
}

/// TOML can write a name with escapes: it is the name all the same (spec 4.4).
#[test]
fn a_private_name_written_with_an_escape_follows() {
    let private = "private = [\"mesur\\u00e9\"]\n";
    let (mut session, memory) = project(&[("meas/labcraft.toml", private), ("meas/mesuré.lcf", &same("mesuré")), ("dsp/g.lcf", &same("g"))]);
    let result = shift(&mut session, &["meas/mesuré.lcf"], "dsp");
    assert_eq!(result["made_public"], json!(["mesuré"]));
    assert!(memory.get("/p/meas/labcraft.toml").is_none(), "nothing is left in it");
    ok(&mut session, "history.undo", json!({}));
    ok(&mut session, "function.rename", json!({ "file": "meas/mesuré.lcf", "name": "lecture" }));
    assert_eq!(text(&memory, "/p/meas/labcraft.toml"), "private = [\"lecture\"]\n");
}

/// `F.LCF` is no program, and is `f.lcf` on Windows and macOS: what it holds is never written over.
#[test]
fn a_file_that_differs_by_its_case_alone_is_there() {
    let (mut session, memory) = project(&[("f.lcf", &same("f")), ("g.lcf", &same("g")), ("lib/h.lcf", &same("h"))]);
    memory.put("/p/lib/F.LCF", "mine");
    memory.put("/p/lib/g.LCT", "mine");
    stopped(&mut session, &memory, &["f.lcf"], "lib", "path.exists");
    stopped(&mut session, &memory, &["g.lcf"], "lib", "path.exists");
}

/// The process stops after any of its writes, and nothing gives them back: each file is still somewhere on the disk.
#[test]
fn a_move_cut_short_loses_no_file() {
    let moved = json!({ "files": ["meas/read_volts.lcf", "meas/to_volts.lcf"], "folder": "meas/raw" });
    let held = |memory: &Memory| {
        for name in ["read_volts", "to_volts"] {
            let places = [format!("/p/meas/{name}.lcf"), format!("/p/meas/raw/{name}.lcf")];
            assert!(places.iter().any(|place| memory.get(place).is_some()), "{name}");
        }
    };
    for at in 1..=5 {
        for id in ["library.move", "history.undo", "history.redo"] {
            let (mut session, memory, refusing) = refusing();
            if id != "library.move" {
                ok(&mut session, "library.move", moved.clone());
            }
            if id == "history.redo" {
                ok(&mut session, "history.undo", json!({}));
            }
            refusing.refuse(at);
            refusing.last();
            refused(&mut session, &Author::User, id, if id == "library.move" { moved.clone() } else { json!({}) });
            held(&memory);
        }
    }
}

/// A call of a function that is not there finds the one that arrives.
#[test]
fn a_name_that_meant_nothing_may_find_what_arrives() {
    let (mut session, memory) = project(&[("u.lcf", &calling("u", &[], "f")), ("meas/f.lcf", &same("f")), ("meas/g.lcf", &same("g"))]);
    let result = shift(&mut session, &["meas/f.lcf"], ".");
    assert_eq!((&result["summary"]["errors"], text(&memory, "/p/u.lcf")), (&json!(0), calling("u", &[], "f")));
}

/// A list of the library where a function arrives can hold its name already: it arrives public, and is never marked by it.
#[test]
fn what_the_other_manifest_says_of_the_name() {
    let (mut session, memory) = project(&[("f.lcf", &same("f")), ("lib/g.lcf", &same("g")), ("lib/labcraft.toml", "private = [\"f\", \"g\"]\n")]);
    let result = shift(&mut session, &["f.lcf"], "lib");
    assert_eq!((&result["made_public"], text(&memory, "/p/lib/labcraft.toml").as_str()), (&json!(["f"]), "private = [\"g\"]\n"));
    ok(&mut session, "history.undo", json!({}));
    memory.put("/p/lib/labcraft.toml", "atomic = [\"f\"]\n");
    ok(&mut session, "library.check", json!({}));
    stopped(&mut session, &memory, &["f.lcf"], "lib", "params.invalid");
}

/// A chain of functions of a library in a cycle, beside files that call them very often: the search looks at each name once a turn.
#[test]
#[allow(clippy::disallowed_methods)]
fn a_long_search_of_what_must_come_ends_soon() {
    let mut files: Vec<(String, String)> =
        vec![("dsp/back.lcf".to_owned(), calling("back", &["meas"], "meas.f0")), ("meas/user.lcf".to_owned(), calling("user", &[], "f0"))];
    for at in 0..200 {
        let next = if at < 199 { calling(&format!("f{at}"), &[], &format!("f{}", at + 1)) } else { same("f199") };
        files.push((format!("meas/f{at}.lcf"), next));
    }
    let many: String = (0..20_000).map(|at| format!("    a{at} = f1(x)\n")).collect();
    files.push(("meas/many.lcf".to_owned(), same("many").replace("    y = x\n", &format!("{many}    y = x\n"))));
    let files: Vec<(&str, &str)> = files.iter().map(|(file, text)| (file.as_str(), text.as_str())).collect();
    let (mut session, memory) = project(&files);
    ok(&mut session, "library.check", json!({}));
    let start = std::time::Instant::now();
    stopped(&mut session, &memory, &["meas/f0.lcf"], "dsp", "library.left_behind");
    assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
}
