//! One case for each form that writes a name (spec 4.4): expected values worked out by hand from the spec.
use std::borrow::Cow;

use labcraft_types::{Code, Diagnostic, Interner, Limits};

use crate::{Content, Found, Libraries, LibrarySource, Origin, SourceFile, check, kept_by};

struct Nothing;

impl Libraries for Nothing {
    fn find(&self, _: &str, _: Origin) -> Found {
        Found::NotFound
    }
}

fn library(name: &str, manifest: &str, files: &[(&str, &str)]) -> LibrarySource {
    let shown = |file: &str| if name.is_empty() { file.to_owned() } else { format!("{name}/{file}") };
    let files = files
        .iter()
        .map(|(file, text)| SourceFile { shown: shown(file), content: Content::Bytes(Cow::Owned(format!("labcraft 1\n\n{text}\n").into_bytes())) })
        .collect();
    LibrarySource {
        files,
        manifest: (!manifest.is_empty()).then(|| Ok(manifest.to_owned())),
        ..LibrarySource::new(name.to_owned(), name.to_owned(), Origin::Project)
    }
}

const PRIVATE: &str = "private = [\"to_volts\", \"Mode\", \"Raw\", \"Volts\"]\n";

const MEAS: [(&str, &str); 6] = [
    ("to_volts.lcf", "fn to_volts(raw: f64) -> (volts: f64) {\n  volts = core.add(raw, 1.0)\n}"),
    ("open.lcf", "fn open(raw: f64) -> (volts: f64) {\n  volts = to_volts(raw)\n}"),
    ("Mode.lct", "type Mode = enum { Fast, Slow(f64) }"),
    ("Raw.lct", "type Raw = struct { counts: f64 }"),
    ("Volts.lct", "type Volts = f64"),
    ("Shown.lct", "type Shown = struct { value: f64 }"),
];

fn meas() -> LibrarySource {
    let files: Vec<(&str, String)> =
        MEAS.iter().map(|(name, text)| (*name, if name.ends_with(".lcf") { format!("use core\n\n{text}") } else { (*text).to_owned() })).collect();
    let files: Vec<(&str, &str)> = files.iter().map(|(name, text)| (*name, text.as_str())).collect();
    library("meas", PRIVATE, &files)
}

fn run(root: LibrarySource) -> Vec<Diagnostic> {
    let mut names = Interner::new();
    let mut report = check(root, &Nothing, &mut names, &Limits::default()).report;
    report.finish();
    report.diagnostics().to_vec()
}

fn said(diagnostics: &[Diagnostic]) -> Vec<String> {
    let place = |found: &Diagnostic| found.span.map_or((0, 0), |span| (span.start.line, span.start.column));
    diagnostics.iter().map(|found| format!("{} {}:{}:{}", found.code().as_str(), found.file, place(found).0, place(found).1)).collect()
}

/// What `check` says of one file of the root, which uses `meas`.
fn root_file(file: &str, text: &str) -> Vec<String> {
    let mut root = library("", "", &[(file, text)]);
    root.sub_libraries.push(meas());
    said(&run(root))
}

const NOTHING: [&str; 0] = [];

#[test]
fn the_library_names_what_is_its_own() {
    assert_eq!(root_file("f.lcf", "use meas\n\nfn f(x: f64) -> (y: f64) {\n  y = meas.open(x)\n}"), NOTHING);
}

#[test]
fn each_form_that_writes_a_private_name_from_outside_is_one_error() {
    let cases = [
        ("a call", "f.lcf", "use meas\n\nfn f(x: f64) -> (y: f64) {\n  y = meas.to_volts(x)\n}", 6, 7),
        ("a reference", "f.lcf", "use core\nuse meas\n\nfn f(x: f64) -> (y: f64) {\n  y = core.call(meas.to_volts, x)\n}", 7, 17),
        ("an input", "f.lcf", "use meas\n\nfn f(x: meas.Raw) -> () {}", 5, 9),
        ("an output", "f.lcf", "use meas\n\nfn f(x: f64) -> (y: meas.Volts) {\n  y = x\n}", 5, 21),
        ("the element of an array", "f.lcf", "use meas\n\nfn f(x: [meas.Raw]) -> () {}", 5, 10),
        ("a type argument", "f.lcf", "use meas\n\nfn f(x: queue<meas.Raw>) -> () {}", 5, 15),
        ("a function type", "f.lcf", "use meas\n\nfn f(x: fn(meas.Raw) -> ()) -> () {}", 5, 12),
        ("a field", "T.lct", "use meas\n\ntype T = struct { a: meas.Raw }", 5, 22),
        ("what a variant holds", "T.lct", "use meas\n\ntype T = enum { A(meas.Raw) }", 5, 19),
        ("an alias", "T.lct", "use meas\n\ntype T = meas.Volts", 5, 10),
        ("a construction", "f.lcf", "use meas\n\nfn f(x: f64) -> () {\n  _ = meas.Raw { counts: x }\n}", 6, 7),
    ];
    for (what, file, text, line, column) in cases {
        assert_eq!(root_file(file, text), [format!("LC2027 {file}:{line}:{column}")], "{what}");
    }
}

#[test]
fn a_variant_of_a_private_type_is_refused_in_a_value_a_call_and_a_pattern() {
    let text = "use meas\n\nfn f(x: f64) -> (y: f64) {\n  m = meas.Mode.Slow(x)\n  y = match m {\n    meas.Mode.Fast => {\n      yield 1.0\n    }\n    \
                meas.Mode.Slow(v) => {\n      yield v\n    }\n  }\n}";
    let found = root_file("f.lcf", text);
    assert_eq!(found, ["LC2027 f.lcf:6:7", "LC2027 f.lcf:8:5", "LC2027 f.lcf:11:5"]);
    // Nor does the arm that is missing: a pattern has its own diagnostic (R-8).
    let text =
        "use meas\n\nfn f(x: f64) -> (y: f64) {\n  m = meas.Mode.Slow(x)\n  y = match m {\n    meas.Mode.Fast => {\n      yield 1.0\n    }\n  }\n}";
    assert_eq!(root_file("f.lcf", text), ["LC2027 f.lcf:6:7", "LC2027 f.lcf:8:5"]);
    // By a public alias of it, the pattern is at no fault, and the missing arm is said.
    let mut root = library(
        "",
        "",
        &[("f.lcf", "use meas\n\nfn f(m: meas.Open) -> (y: f64) {\n  y = match m {\n    meas.Open.Fast => {\n      yield 1.0\n    }\n  }\n}")],
    );
    let files = [("Mode.lct", "type Mode = enum { Fast, Slow(f64) }"), ("Open.lct", "type Open = Mode")];
    root.sub_libraries.push(library("meas", "private = [\"Mode\"]\n", &files));
    assert_eq!(said(&run(root)), ["LC3010 f.lcf:6:7", "LC2028 meas/Open.lct:3:13"]);
    // A variant that does not exist adds nothing to the private name.
    let found = root_file("f.lcf", "use meas\n\nfn f(x: f64) -> () {\n  _ = meas.Mode.Nowhere(x)\n}");
    assert_eq!(found, ["LC2027 f.lcf:6:7"]);
}

#[test]
fn a_private_name_says_where_the_list_is() {
    let mut root = library("", "", &[("f.lcf", "use meas\n\nfn f(x: f64) -> (y: f64) {\n  y = meas.to_volts(x)\n}")]);
    root.sub_libraries.push(meas());
    let found = run(root);
    let [diagnostic] = found.as_slice() else { panic!("{found:?}") };
    let [related] = diagnostic.related.as_slice() else { panic!("{diagnostic:?}") };
    assert_eq!((related.file.as_str(), related.span.map(|span| (span.start.line, span.start.column))), ("meas/labcraft.toml", Some((1, 12))));
    assert_eq!(kept_by(diagnostic), Some(("to_volts", "meas/labcraft.toml")));
}

#[test]
fn a_public_declaration_that_writes_a_private_type_is_warned_once_for_each() {
    let files = [
        ("Mode.lct", "type Mode = enum { Fast, Slow }"),
        ("Raw.lct", "type Raw = struct { mode: Mode }"),
        ("Both.lct", "type Both = struct { mode: Mode, raw: [Raw], again: Mode }"),
        ("hidden.lcf", "fn hidden(mode: Mode) -> () {}"),
        ("shown.lcf", "fn shown(mode: Mode) -> (same: Mode) {\n  same = mode\n}"),
    ];
    let found = run(library("", "private = [\"Mode\", \"Raw\", \"hidden\"]\n", &files));
    assert_eq!(said(&found), ["LC2028 Both.lct:3:28", "LC2028 Both.lct:3:40", "LC2028 shown.lcf:3:16"]);
}

#[test]
fn a_name_of_the_list_that_is_nothing_is_a_warning_on_it() {
    let manifest = "private = [\n  \"f\",\n  \"g\",\n  \"broken\",\n  \"\",\n]\n";
    let found = run(library("", manifest, &[("f.lcf", "fn f() -> () {}"), ("broken.lcf", "fn broken(")]));
    let of_the_list: Vec<String> = said(&found).into_iter().filter(|line| line.starts_with("LC0111")).collect();
    assert_eq!(of_the_list, ["LC0111 labcraft.toml:3:3", "LC0111 labcraft.toml:5:3"], "a file that does not read may declare its name");
}

/// The fix of a carry writes the type of its `next`: not one that the file cannot name.
#[test]
fn no_fix_writes_a_private_type() {
    let fixes = |manifest: &str| {
        let text = "use meas\n\nfn f(x: f64) -> (y: f64) {\n  y = loop carry a: f64 = 0.0 {\n    next a = meas.mode_of(x)\n    until true\n  }\n}";
        let mut root = library("", "", &[("f.lcf", text)]);
        let files =
            [("Mode.lct", "type Mode = enum { Fast, Slow(f64) }"), ("mode_of.lcf", "fn mode_of(x: f64) -> (mode: Mode) {\n  mode = Mode.Slow(x)\n}")];
        root.sub_libraries.push(library("meas", manifest, &files));
        let found = run(root);
        let of_the_carry = found.iter().find(|diagnostic| diagnostic.code() == Code::Lc3007).unwrap_or_else(|| panic!("{found:?}"));
        of_the_carry.fixes.iter().map(|fix| fix.title.clone()).collect::<Vec<_>>()
    };
    assert!(matches!(fixes("name = \"meas\"\n").as_slice(), [title] if title.contains("carry a: meas.Mode")));
    assert_eq!(fixes("private = [\"Mode\"]\n"), Vec::<String>::new());
}

/// "Did you mean" proposes what the file can name: a private name from its own library alone.
#[test]
fn no_private_name_is_proposed_outside_its_library() {
    let titles = |manifest: &str, in_the_library: bool, text: &str| {
        let mut files =
            vec![("to_volts.lcf", "fn to_volts(raw: f64) -> (volts: f64) {\n  volts = raw\n}"), ("Mode.lct", "type Mode = enum { Fast }")];
        let mut root = library("", "", &[]);
        if in_the_library {
            files.push(("f.lcf", text));
        } else {
            root = library("", "", &[("f.lcf", text)]);
        }
        root.sub_libraries.push(library("meas", manifest, &files));
        run(root).iter().flat_map(|found| found.fixes.iter().map(|fix| fix.title.clone())).collect::<Vec<_>>()
    };
    let both = "private = [\"to_volts\", \"Mode\"]\n";
    let call = "use meas\n\nfn f(x: f64) -> (y: f64) {\n  y = meas.to_vots(x)\n}";
    let ty = "use meas\n\nfn f(x: meas.Mod) -> () {}";
    for (text, near) in [(call, "did you mean `meas.to_volts`?"), (ty, "did you mean `meas.Mode`?")] {
        assert_eq!(titles("", false, text), [near]);
        assert_eq!(titles(both, false, text), NOTHING);
    }
    let own = [("fn f(x: f64) -> (y: f64) {\n  y = to_vots(x)\n}", "did you mean `to_volts`?"), ("fn f(x: Mod) -> () {}", "did you mean `Mode`?")];
    for (text, near) in own {
        assert_eq!(titles(both, true, text), [near]);
    }
}
