//! The commands of a type (commands.md 6.7, `type.add_member` to `type.set_doc`; spec 3.2, 5.1, 6.1 and 11). Each expected
//! text is written by hand from the row of the command and the canonical form of spec 5.2: a list in braces that fits on
//! one line and holds no comment goes on one line, else a line per member. The places of a member come from the real
//! check of the project, as in `engine`.

use std::borrow::Cow;
use std::collections::BTreeMap;

use labcraft_check::{Checked, Content, LibrarySource, MemberPlaces, Origin, SourceFile, check};
use labcraft_types::{Interner, Limits, Severity};

use super::Nothing;
use crate::{EditError, Edited, Files, Judge, Lookup, Op, apply, members_of};

type Project<'a> = BTreeMap<&'a str, &'a str>;

/// A judge that knows the project: its root and the folders in it.
struct Checking(Checked, Interner);

fn checking(project: &Project) -> Checking {
    let mut root = LibrarySource::new(String::new(), String::new(), Origin::Project);
    let mut folders: BTreeMap<&str, Vec<SourceFile>> = BTreeMap::new();
    for (path, text) in project {
        let file = SourceFile { shown: (*path).to_owned(), content: Content::Bytes(Cow::Owned(text.as_bytes().to_vec())) };
        match path.split_once('/') {
            Some((folder, _)) => folders.entry(folder).or_default().push(file),
            None => root.files.push(file),
        }
    }
    for (folder, files) in folders {
        root.sub_libraries.push(LibrarySource { files, ..LibrarySource::new(folder.to_owned(), folder.to_owned(), Origin::Project) });
    }
    let mut names = Interner::new();
    let checked = check(root, &Nothing, &mut names, &Limits::default());
    Checking(checked, names)
}

impl Judge for Checking {
    fn callable(&self, _: &str, _: &str) -> Lookup {
        Lookup::Unknown(Vec::new())
    }
    fn errors(&self, file: &str, _: &str) -> Vec<labcraft_types::Diagnostic> {
        self.0.report.diagnostics().iter().filter(|found| found.severity() == Severity::Error && found.file == file).cloned().collect()
    }
    fn places_of_member(&self, file: &str, member: &str) -> Result<BTreeMap<String, MemberPlaces>, Option<String>> {
        let of = self.0.type_of_file(self.0.files.iter().position(|found| found.shown == file).unwrap()).ok_or(None)?;
        if !self.0.knows_members_of(of) {
            return Err(None);
        }
        let mut places: BTreeMap<String, MemberPlaces> = self.0.files.iter().map(|file| (file.shown.clone(), MemberPlaces::default())).collect();
        for (index, found) in self.0.places_of_member(&self.1, of, self.1.find(member).unwrap()) {
            places.insert(self.0.files[index as usize].shown.clone(), found);
        }
        Ok(places)
    }
    fn library_of_path(&self, _: &str, path: &str, _: bool) -> Option<String> {
        // `stations` is the library that the types of these tests name.
        path.starts_with("stations.").then(|| "stations".to_owned())
    }
}

fn run(project: &Project, op: &Op) -> Result<Edited, EditError> {
    let mut files = Files::new();
    for (path, text) in project {
        files.insert(path, text);
    }
    apply(&files, op, &checking(project), &Limits::default())
}

/// The text of the file after `op`, the only one that it changes.
#[track_caller]
fn alone(file: &str, text: &str, op: &Op) -> String {
    let edited = run(&Project::from([(file, text)]), op).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(edited.texts.len(), 1, "{:?}", edited.texts);
    edited.texts.get(file).cloned().unwrap_or_default()
}

#[track_caller]
fn refused(file: &str, text: &str, op: &Op) -> (&'static str, Option<&'static str>) {
    match run(&Project::from([(file, text)]), op) {
        Ok(edited) => panic!("an error expected, got {edited:?}"),
        Err(error) => (error.code, error.parameter),
    }
}

#[track_caller]
fn no_error(project: &Project) {
    let Checking(checked, _) = checking(project);
    let errors: Vec<_> = checked.report.diagnostics().iter().filter(|found| found.severity() == Severity::Error).collect();
    assert!(errors.is_empty(), "{errors:?}");
}

fn text(text: &str) -> Option<String> {
    Some(text.to_owned())
}

fn add(file: &str, name: &str, ty: Option<&str>, values: Option<&[&str]>, position: Option<u64>) -> Op {
    let values = values.map(|values| values.iter().map(|value| (*value).to_owned()).collect());
    Op::TypeAddMember { file: file.to_owned(), name: name.to_owned(), ty: ty.map(str::to_owned), values, position }
}

fn set(file: &str, member: &str, ty: Option<&str>, values: Option<&[&str]>) -> Op {
    let values = values.map(|values| values.iter().map(|value| (*value).to_owned()).collect());
    Op::TypeSetMember { file: file.to_owned(), member: member.to_owned(), ty: ty.map(str::to_owned), values }
}

fn rename(file: &str, member: &str, name: &str) -> Op {
    Op::TypeRenameMember { file: file.to_owned(), member: member.to_owned(), name: name.to_owned() }
}

fn shift(file: &str, member: &str, position: u64) -> Op {
    Op::TypeMoveMember { file: file.to_owned(), member: member.to_owned(), position }
}

fn remove(file: &str, member: &str) -> Op {
    Op::TypeRemoveMember { file: file.to_owned(), member: member.to_owned() }
}

fn alias(file: &str, ty: &str) -> Op {
    Op::TypeSetAlias { file: file.to_owned(), ty: ty.to_owned() }
}

/// A struct with a comment of each place that its text has: before the declaration, its documentation, on a field.
const STEP: &str = "labcraft 1\n\n// Kept with the bench.\n/// A test step.\ntype Step = struct {\n    name: string, // as the report shows it\n    low: f64[V],\n    // The worst case.\n    high: f64[V],\n}\n";
const VERDICT: &str = "labcraft 1\n\ntype Verdict = enum { Pass, Fail }\n";
const VOLTS: &str = "labcraft 1\n\ntype Volts = f64[V]\n";

#[test]
fn a_field_and_a_variant_are_added_where_asked() {
    let with = |before: &str, line: &str| STEP.replace(before, &format!("{line}{before}"));
    assert_eq!(
        alone("Step.lct", STEP, &add("Step.lct", "route", text("string").as_deref(), None, None)),
        STEP.replace("\n}\n", "\n    route: string,\n}\n")
    );
    assert_eq!(
        alone("Step.lct", STEP, &add("Step.lct", "route", Some("[f64[V]; 2]"), None, Some(0))),
        with("    name:", "    route: [f64[V]; 2],\n")
    );
    // At 2, before `high`, whose comment stays its own.
    assert_eq!(
        alone("Step.lct", STEP, &add("Step.lct", "mid", Some("f64[mV]"), None, Some(2))),
        with("    // The worst case.\n", "    mid: f64[mV],\n")
    );
    assert_eq!(
        alone("Verdict.lct", VERDICT, &add("Verdict.lct", "Unknown", None, None, None)),
        "labcraft 1\n\ntype Verdict = enum { Pass, Fail, Unknown }\n"
    );
    assert_eq!(
        alone("Verdict.lct", VERDICT, &add("Verdict.lct", "Range", None, Some(&["f64[V]", "struct { a: bool }"]), Some(1))),
        "labcraft 1\n\ntype Verdict = enum { Pass, Range(f64[V], struct { a: bool }), Fail }\n"
    );
    let edited = run(&Project::from([("Verdict.lct", VERDICT)]), &add("Verdict.lct", "Unknown", None, None, None)).unwrap();
    assert_eq!(edited.names.get("member").map(String::as_str), Some("Unknown"));
}

#[test]
fn a_member_that_cannot_be_added_changes_nothing() {
    let of_step =
        |name: &str, ty: Option<&str>, values: Option<&[&str]>, position| refused("Step.lct", STEP, &add("Step.lct", name, ty, values, position));
    assert_eq!(of_step("low", Some("bool"), None, None), ("name.taken", Some("name")));
    for name in ["2x", "match", "a.b", ""] {
        assert_eq!(of_step(name, Some("bool"), None, None), ("name.invalid", Some("name")), "{name:?}");
    }
    assert_eq!(of_step("x", None, None, None), ("params.missing", Some("type")));
    assert_eq!(of_step("x", Some("bool"), Some(&["bool"]), None), ("params.invalid", Some("values")));
    // Three fields: the last place is 3.
    assert_eq!(of_step("x", Some("bool"), None, Some(4)), ("params.invalid", Some("position")));
    // No type, more than one field, a comment that the type alone would lose, what closes the declaration.
    for ty in ["", "f64[", "bool, other: bool", "bool // why", "bool }", "element bool", "opaque", "bool\n", "?", "12"] {
        if ty == "bool\n" {
            // The spaces around a type are nothing.
            assert!(run(&Project::from([("Step.lct", STEP)]), &add("Step.lct", "x", Some(ty), None, None)).is_ok());
            continue;
        }
        assert_eq!(of_step("x", Some(ty), None, None), ("params.invalid", Some("type")), "{ty:?}");
    }
    let of_verdict = |op: &Op| refused("Verdict.lct", VERDICT, op);
    assert_eq!(of_verdict(&add("Verdict.lct", "Pass", None, None, None)), ("name.taken", Some("name")));
    assert_eq!(of_verdict(&add("Verdict.lct", "X", Some("bool"), None, None)), ("params.invalid", Some("type")));
    for value in ["bool, bool", "bool) , Y(bool", "", "opaque"] {
        assert_eq!(of_verdict(&add("Verdict.lct", "X", None, Some(&[value]), None)), ("params.invalid", Some("values")), "{value:?}");
    }
    assert_eq!(refused("Volts.lct", VOLTS, &add("Volts.lct", "x", Some("bool"), None, None)), ("params.invalid", Some("file")));
    assert_eq!(
        refused("Bad.lct", "labcraft 1\n\ntype Bad = struct {\n", &add("Bad.lct", "x", Some("bool"), None, None)),
        ("file.unparsed", Some("file"))
    );
    assert_eq!(refused("none.lct", VOLTS, &add("other.lct", "x", Some("bool"), None, None)), ("path.not_found", Some("file")));
}

#[test]
fn a_type_nested_past_the_limit_is_refused_and_never_written() {
    // `--max-nesting` bounds the depth of a text (cli.md 1): far past it, the type does not read, whatever the command.
    let deep = format!("{}bool{}", "[".repeat(100_000), "]".repeat(100_000));
    assert_eq!(refused("Step.lct", STEP, &add("Step.lct", "x", Some(&deep), None, None)), ("params.invalid", Some("type")));
    assert_eq!(refused("Verdict.lct", VERDICT, &add("Verdict.lct", "X", None, Some(&[&deep]), None)), ("params.invalid", Some("values")));
    assert_eq!(refused("Volts.lct", VOLTS, &alias("Volts.lct", &deep)), ("params.invalid", Some("type")));
    // At each depth about the limit, it is written and reads again, or it is refused: never a text that does not read.
    let limit = Limits::default().max_nesting() as usize;
    let mut refusals = 0;
    for depth in limit.saturating_sub(4)..=limit + 1 {
        let ty = format!("{}bool{}", "[".repeat(depth), "]".repeat(depth));
        for (file, before, op) in [
            ("Step.lct", STEP, add("Step.lct", "x", Some(&ty), None, None)),
            ("Verdict.lct", VERDICT, add("Verdict.lct", "X", None, Some(&[&ty]), None)),
            ("Volts.lct", VOLTS, alias("Volts.lct", &ty)),
        ] {
            match run(&Project::from([(file, before)]), &op) {
                Ok(edited) => assert!(members_of(file, &edited.texts[file], &Limits::default()).is_ok(), "{depth}"),
                Err(error) => {
                    assert_eq!(error.code, "params.invalid", "{depth}: {}", error.message);
                    refusals += 1;
                }
            }
        }
    }
    assert!(refusals > 0, "the limit is crossed");
}

#[test]
fn a_member_changes_its_type_and_keeps_its_comments() {
    assert_eq!(alone("Step.lct", STEP, &set("Step.lct", "high", Some("f64[mV]"), None)), STEP.replace("high: f64[V]", "high: f64[mV]"));
    assert_eq!(
        alone("Verdict.lct", VERDICT, &set("Verdict.lct", "Fail", None, Some(&["string"]))),
        "labcraft 1\n\ntype Verdict = enum { Pass, Fail(string) }\n"
    );
    let held = "labcraft 1\n\ntype Verdict = enum { Pass, Fail(string) }\n";
    assert_eq!(alone("Verdict.lct", held, &set("Verdict.lct", "Fail", None, Some(&[]))), VERDICT);
    // The type that it has already: nothing to write.
    let edited = run(&Project::from([("Step.lct", STEP)]), &set("Step.lct", "high", Some("f64[V]"), None)).unwrap();
    assert!(edited.texts.is_empty());
    let of_step = |op: &Op| refused("Step.lct", STEP, op);
    assert_eq!(of_step(&set("Step.lct", "hgih", Some("bool"), None)), ("edit.unknown", Some("member")));
    assert_eq!(of_step(&set("Step.lct", "high", None, None)), ("params.missing", Some("type")));
    assert_eq!(of_step(&set("Step.lct", "high", None, Some(&[]))), ("params.invalid", Some("values")));
    assert_eq!(refused("Verdict.lct", VERDICT, &set("Verdict.lct", "Pass", None, None)), ("params.missing", Some("values")));
    assert_eq!(refused("Verdict.lct", VERDICT, &set("Verdict.lct", "Pass", Some("bool"), None)), ("params.invalid", Some("type")));
}

#[test]
fn a_name_that_no_member_bears_gives_the_nearest() {
    let error = run(&Project::from([("Step.lct", STEP)]), &remove("Step.lct", "hihg")).unwrap_err();
    assert_eq!(error.code, "edit.unknown");
    // `high` is 2 letters away, `low` 4, and `name` 4 (edit distance, worked out by hand).
    assert_eq!(error.expected.first().map(String::as_str), Some("high"));
}

#[test]
fn a_type_of_a_library_adds_its_use_once() {
    let bench = "labcraft 1\n\ntype Bench = struct { ok: bool }\n";
    let with = "labcraft 1\n\nuse stations\n\ntype Bench = struct { ok: bool, step: stations.Step }\n";
    assert_eq!(alone("Bench.lct", bench, &add("Bench.lct", "step", Some("stations.Step"), None, None)), with);
    assert_eq!(
        alone("Bench.lct", with, &add("Bench.lct", "steps", Some("[stations.Step]"), None, Some(0))),
        "labcraft 1\n\nuse stations\n\ntype Bench = struct { steps: [stations.Step], ok: bool, step: stations.Step }\n"
    );
    assert_eq!(alone("Volts.lct", VOLTS, &alias("Volts.lct", "stations.Step")), "labcraft 1\n\nuse stations\n\ntype Volts = stations.Step\n");
}

#[test]
fn a_member_moves_with_its_comments_and_one_goes_with_them() {
    // `high`, the third, becomes the first, and `name` the last: the others keep their order.
    let high_first = "labcraft 1\n\n// Kept with the bench.\n/// A test step.\ntype Step = struct {\n    // The worst case.\n    high: f64[V],\n    name: string, // as the report shows it\n    low: f64[V],\n}\n";
    let name_last = "labcraft 1\n\n// Kept with the bench.\n/// A test step.\ntype Step = struct {\n    low: f64[V],\n    // The worst case.\n    high: f64[V],\n    name: string, // as the report shows it\n}\n";
    assert_eq!(alone("Step.lct", STEP, &shift("Step.lct", "high", 0)), high_first);
    assert_eq!(alone("Step.lct", STEP, &shift("Step.lct", "name", 2)), name_last);
    assert!(run(&Project::from([("Step.lct", STEP)]), &shift("Step.lct", "low", 1)).unwrap().texts.is_empty());
    assert_eq!(refused("Step.lct", STEP, &shift("Step.lct", "low", 3)), ("params.invalid", Some("position")));
    assert_eq!(refused("Step.lct", STEP, &shift("Step.lct", "lo", 0)), ("edit.unknown", Some("member")));
    assert_eq!(alone("Verdict.lct", VERDICT, &shift("Verdict.lct", "Fail", 0)), "labcraft 1\n\ntype Verdict = enum { Fail, Pass }\n");
    assert_eq!(alone("Step.lct", STEP, &remove("Step.lct", "high")), STEP.replace("    // The worst case.\n    high: f64[V],\n", ""));
    let one = "labcraft 1\n\ntype Verdict = enum { Fail }\n";
    assert_eq!(alone("Verdict.lct", VERDICT, &remove("Verdict.lct", "Pass")), one);
    // An enumeration and a struct need a member (spec 14.3).
    assert_eq!(refused("Verdict.lct", one, &remove("Verdict.lct", "Fail")), ("params.invalid", Some("member")));
    assert_eq!(refused("P.lct", "labcraft 1\n\ntype P = struct { x: f64 }\n", &remove("P.lct", "x")), ("params.invalid", Some("member")));
}

#[test]
fn an_alias_names_another_type_and_stays_one() {
    let documented = "labcraft 1\n\n/// What the meter reads.\ntype Volts = f64[V]\n";
    assert_eq!(alone("Volts.lct", documented, &alias("Volts.lct", "[f64[mV]]")), documented.replace("f64[V]", "[f64[mV]]"));
    for ty in ["struct { a: bool }", "enum { A }", "opaque", "f64[V] // volts", "bool\ntype Other = bool"] {
        assert_eq!(refused("Volts.lct", VOLTS, &alias("Volts.lct", ty)), ("params.invalid", Some("type")), "{ty:?}");
    }
    assert_eq!(refused("Step.lct", STEP, &alias("Step.lct", "bool")), ("params.invalid", Some("file")));
    assert_eq!(refused("Verdict.lct", VERDICT, &alias("Verdict.lct", "bool")), ("params.invalid", Some("file")));
    assert_eq!(refused("link.lct", "labcraft 1\n\ntype link = opaque\n", &alias("link.lct", "bool")), ("params.invalid", Some("file")));
}

#[test]
fn the_documentation_is_written_where_it_was_and_removed() {
    let doc = |doc: &str| Op::TypeSetDoc { file: "Step.lct".to_owned(), doc: doc.to_owned() };
    assert_eq!(
        alone("Step.lct", STEP, &doc("One step.\n\nWith its limits.")),
        STEP.replace("/// A test step.\n", "/// One step.\n///\n/// With its limits.\n")
    );
    // The plain comment is not the documentation.
    assert_eq!(alone("Step.lct", STEP, &doc("")), STEP.replace("/// A test step.\n", ""));
    assert_eq!(refused("Step.lct", STEP, &doc("a\u{7}b")), ("params.invalid", Some("doc")));
}

const BENCH: &str = "labcraft 1\n\nuse stations\n\ntype Bench = struct { step: stations.Step, low: bool }\n";
/// Another type with a field `low`.
const LIMITS: &str = "labcraft 1\n\ntype Limits = struct { low: f64[V] }\n";
const WIDTH: &str = "labcraft 1\n\nuse core\n\nfn width(step: Step) -> (width: f64[V]) {\n    width = core.sub(step.high, step.low)\n}\n";
/// Reads `low` of a `Step` through a `Bench`, of a `Bench` and of a `Limits`; builds a `Step` and a `Limits`; `low` is also
/// a value. The second entry of `layout` ends at the field of `made`, the third at that of `other`.
const MAIN: &str = "labcraft 1\n\nuse core\nuse stations\n\nfn main(bench: Bench, limits: Limits) -> (a: f64[V], b: bool, made: stations.Step, other: Limits) {\n    low = core.add(bench.step.low, limits.low)\n    made = stations.Step { name: \"x\", low: low, high: bench.step.high }\n    other = Limits { low: low }\n    a = low\n    b = bench.low\n}\n\nlayout {\n    node low at (40, 80)\n    wire low -> made.low via (200, 80) (200, 120)\n    wire low -> other.low via (200, 80) (200, 240)\n}\n";

fn two_libraries<'a>() -> Project<'a> {
    Project::from([("stations/Step.lct", STEP), ("stations/width.lcf", WIDTH), ("Bench.lct", BENCH), ("Limits.lct", LIMITS), ("main.lcf", MAIN)])
}

#[test]
fn a_field_renamed_follows_in_two_functions_of_two_libraries_and_no_other_type() {
    let project = two_libraries();
    no_error(&project);
    let edited = run(&project, &rename("stations/Step.lct", "low", "least")).unwrap();
    assert_eq!(edited.names.get("member").map(String::as_str), Some("least"));
    let mut after = project.clone();
    for (path, text) in &edited.texts {
        after.insert(project.get_key_value(path.as_str()).unwrap().0, text);
    }
    assert_eq!(after["stations/Step.lct"], STEP.replace("low:", "least:"));
    assert_eq!(after["stations/width.lcf"], WIDTH.replace("step.low", "step.least"));
    // By hand: the read through `bench.step`, the field of `stations.Step { … }` and its wire; nothing of `Bench`, of
    // `Limits` nor of the value `low`.
    let main = MAIN
        .replace("bench.step.low", "bench.step.least")
        .replace("name: \"x\", low: low", "name: \"x\", least: low")
        .replace("made.low", "made.least");
    assert_eq!(after["main.lcf"], main);
    assert_eq!(edited.texts.len(), 3, "{:?}", edited.texts.keys());
    no_error(&after);
    // A function in a `.lct` is a mistake (`LC0103`), and its uses follow all the same.
    let mut misplaced = project.clone();
    misplaced.insert("stations/Width.lct", WIDTH);
    misplaced.remove("stations/width.lcf");
    let edited = run(&misplaced, &rename("stations/Step.lct", "low", "least")).unwrap();
    assert_eq!(edited.texts.get("stations/Width.lct").map(String::as_str), Some(after["stations/width.lcf"]));
    // And that of `Bench`, whose name is also that of a field of a field.
    let edited = run(&project, &rename("Bench.lct", "low", "quiet")).unwrap();
    assert_eq!(edited.texts.get("main.lcf").map(String::as_str), Some(MAIN.replace("bench.low", "bench.quiet").as_str()));
    assert_eq!(edited.texts.len(), 2, "{:?}", edited.texts.keys());
}

const MODE: &str = "labcraft 1\n\ntype Mode = enum { Fast, Slow(f64) }\n";
const SPEED: &str = "labcraft 1\n\ntype Speed = enum { Fast, Slow }\n";
/// `M` is another name of `Mode` (spec 3.2).
const M: &str = "labcraft 1\n\ntype M = Mode\n";
/// A variant at each place that one can stand: a default, a named constant, an array, a pattern, alone and in a list, a
/// construction, a `yield`, the `default:` of an element of the panel. The signature is over the 100 characters of a line.
const RUN: &str = "labcraft 1\n\nuse ui\n\nfn run(\n    mode: Mode = Mode.Fast,\n    speed: Speed = Speed.Fast,\n) -> (then: Mode, n: f64, all: [Mode], kept: Speed) {\n    k = M.Fast\n    kept = ui.get(pick)\n    n = match speed {\n        Speed.Fast, Speed.Slow => yield 1.0\n    }\n    slow = Mode.Slow(1.0)\n    list = [k, Mode.Fast, slow]\n    then = match mode {\n        Mode.Fast => {\n            s = Mode.Slow(2.0)\n            yield s\n        }\n        Mode.Slow(v) => yield Mode.Fast\n    }\n    all = list\n}\n\npanel {\n    control pick: dropdown(default: Speed.Fast)\n}\n";

#[test]
fn a_variant_renamed_follows_in_constants_constructions_patterns_defaults_and_the_panel() {
    let project = Project::from([("Mode.lct", MODE), ("Speed.lct", SPEED), ("M.lct", M), ("run.lcf", RUN)]);
    no_error(&project);
    let renamed = |file: &str, from: &str, to: &str| run(&project, &rename(file, from, to)).unwrap();
    let edited = renamed("Mode.lct", "Fast", "Quick");
    assert_eq!(edited.texts.get("Mode.lct").map(String::as_str), Some(MODE.replace("Fast", "Quick").as_str()));
    assert_eq!(edited.texts.get("run.lcf").map(String::as_str), Some(RUN.replace("Mode.Fast", "Mode.Quick").replace("M.Fast", "M.Quick").as_str()));
    assert_eq!(edited.texts.len(), 2);
    let edited = renamed("Mode.lct", "Slow", "Timed");
    assert_eq!(edited.texts.get("run.lcf").map(String::as_str), Some(RUN.replace("Mode.Slow", "Mode.Timed").as_str()));
    let edited = renamed("Speed.lct", "Fast", "Quick");
    assert_eq!(edited.texts.get("run.lcf").map(String::as_str), Some(RUN.replace("Speed.Fast", "Speed.Quick").as_str()));
    let mut after = project.clone();
    after.insert("Speed.lct", &edited.texts["Speed.lct"]);
    after.insert("run.lcf", &edited.texts["run.lcf"]);
    no_error(&after);
}

#[test]
fn a_wire_entry_follows_the_construction_that_its_value_reaches() {
    // `r` is a `Step` in one arm and a `Limits` in the other: an entry names the bodies where a wire joins it (spec 11), so
    // `x -> r.low` is of the first and `y -> r.low` of the second.
    let pick = "labcraft 1\n\nfn pick(c: bool, x: f64[V], y: f64[V]) -> (l: f64[V]) {\n    l = match c {\n        true => {\n            r = Step { low: x }\n            yield r.low\n        }\n        false => {\n            r = Limits { low: y }\n            yield r.low\n        }\n    }\n}\n\nlayout {\n    wire x -> r.low via (40, 40)\n    wire y -> r.low via (40, 80)\n}\n";
    let step = "labcraft 1\n\ntype Step = struct { low: f64[V] }\n";
    let project = Project::from([("Step.lct", step), ("Limits.lct", LIMITS), ("pick.lcf", pick)]);
    no_error(&project);
    let edited = run(&project, &rename("Step.lct", "low", "least")).unwrap();
    let expected =
        pick.replacen("{ low: x }\n            yield r.low", "{ least: x }\n            yield r.least", 1).replace("x -> r.low", "x -> r.least");
    assert_eq!(edited.texts.get("pick.lcf").map(String::as_str), Some(expected.as_str()));
}

#[test]
fn a_rename_is_refused_whole() {
    let project = two_libraries();
    let error = |project: &Project, op: &Op| run(project, op).map_err(|error| (error.code, error.parameter)).unwrap_err();
    assert_eq!(error(&project, &rename("stations/Step.lct", "low", "high")), ("name.taken", Some("name")));
    assert_eq!(error(&project, &rename("stations/Step.lct", "low", "loop")), ("name.invalid", Some("name")));
    assert_eq!(error(&project, &rename("stations/Step.lct", "lost", "x")), ("edit.unknown", Some("member")));
    assert_eq!(error(&Project::from([("Volts.lct", VOLTS)]), &rename("Volts.lct", "low", "x")), ("params.invalid", Some("file")));
    // Its own name: nothing to write.
    assert!(run(&project, &rename("stations/Step.lct", "low", "low")).unwrap().texts.is_empty());
    // A file that does not parse may hold a use only if it writes the name (commands.md 6.7).
    let mut broken = two_libraries();
    broken.insert("broken.lcf", "labcraft 1\n\nfn broken(s: stations.Step) -> () {\n    y = core.neg(s.low\n}\n");
    let found = run(&broken, &rename("stations/Step.lct", "low", "least")).unwrap_err();
    assert_eq!(found.code, "file.unparsed");
    assert!(found.message.contains("broken.lcf"), "{}", found.message);
    assert!(run(&broken, &rename("stations/Step.lct", "name", "title")).is_ok());
    // The values of a type with an error have no type, so nothing says what `s.low` reads: no rename is half done.
    let mut wrong = two_libraries();
    let unknown = STEP.replace("name: string", "name: Nothing");
    wrong.insert("stations/Step.lct", &unknown);
    assert_eq!(error(&wrong, &rename("stations/Step.lct", "low", "least")), ("params.invalid", Some("file")));
}

#[test]
fn a_name_is_written_whole_and_normalized() {
    for (text, name, expected) in [
        ("y = s.low", "low", true),
        ("low", "low", true),
        ("// low.", "low", true),
        ("slow lower _low low2 lowé", "low", false),
        ("slow low", "low", true),
        // `é` in one code point and in two (R-20), and an accent that makes another name.
        ("s.cafe\u{301}", "café", true),
        ("s.cafe\u{301}", "cafe", false),
        ("anything", "", false),
    ] {
        assert_eq!(crate::writes_name(text, name), expected, "{text} {name}");
    }
}
