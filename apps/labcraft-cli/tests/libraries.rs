//! The manifest of a library, its own name and the libraries of another folder, as a user runs `labcraft-cli`: scenarios
//! 5, 8 and 9 of `docs/acceptance-0.10.0.md`, and the order of `docs/cli.md`, section 3.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

/// A folder of its own for a test, removed at its end.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("libraries-{name}"));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Folder(path)
    }

    fn file(&self, relative: &str, text: impl AsRef<[u8]>) -> &Self {
        let path = self.0.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        self
    }

    fn command(&self, inside: &str, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_labcraft-cli")).current_dir(self.0.join(inside)).args(args).output().expect("the program starts")
    }

    /// `check .` in this folder: its diagnostics.
    fn check(&self, inside: &str) -> Vec<Value> {
        self.check_with(inside, &["."])
    }

    fn check_with(&self, inside: &str, args: &[&str]) -> Vec<Value> {
        let output = self.command(inside, &[&["check", "--json"], args].concat());
        assert!(output.stderr.is_empty(), "{}", String::from_utf8_lossy(&output.stderr));
        let document: Value = serde_json::from_slice(&output.stdout).unwrap();
        document["diagnostics"].as_array().unwrap().clone()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The diagnostics, as `CODE file:line`, the line 0 without a place.
fn said(diagnostics: &[Value]) -> Vec<String> {
    let line = |found: &Value| found["span"]["start"]["line"].as_u64().unwrap_or(0);
    diagnostics.iter().map(|found| format!("{} {}:{}", found["code"].as_str().unwrap(), found["file"].as_str().unwrap(), line(found))).collect()
}

fn message(diagnostic: &Value) -> &str {
    diagnostic["message"].as_str().unwrap()
}

/// A function that calls `callee` of `library`, or nothing.
fn caller(name: &str, library: &str, callee: &str) -> String {
    format!("labcraft 1\n\nuse {library}\n\nfn {name}(x: f64) -> (y: f64) {{\n    y = {library}.{callee}(x)\n}}\n")
}

fn leaf(name: &str) -> String {
    format!("labcraft 1\n\nuse core\n\nfn {name}(x: f64) -> (y: f64) {{\n    y = core.mul(x, 2.0)\n}}\n")
}

/// The library `meas` at `place`, whose `read_volts` uses its sub-library `raw`, named as `raw_library`.
fn meas(folder: &Folder, place: &str, raw_library: &str) {
    folder
        .file(&format!("{place}/labcraft.toml"), "name = \"meas\"\nversion = \"1.3.0\"\n")
        .file(&format!("{place}/read_volts.lcf"), caller("read_volts", raw_library, "scale"))
        .file(&format!("{place}/raw/scale.lcf"), leaf("scale"));
}

/// `bench_b`, which adds `meas` from `path`: `check_supply` uses it, `alone` does not.
fn bench_b(folder: &Folder, place: &str, path: &str) {
    folder
        .file(&format!("{place}/labcraft.toml"), format!("version = \"0.1.0\"\n\n[dependencies]\nmeas = {{ path = \"{path}\" }}\n"))
        .file(&format!("{place}/check_supply.lcf"), caller("check_supply", "meas", "read_volts"))
        .file(&format!("{place}/alone.lcf"), leaf("alone"));
}

const NOTHING: Vec<String> = Vec::new();

/// Scenario 5: `use meas.raw` in a file of `meas`, wherever its folder is.
#[test]
fn a_library_that_names_itself_checks_alone_in_a_project_and_from_another_folder() {
    let folder = Folder::new("own-name");
    meas(&folder, "meas", "meas.raw");
    meas(&folder, "meas-main", "meas.raw");
    meas(&folder, "bench_a/meas", "meas.raw");
    folder.file("bench_a/main.lcf", caller("main", "meas", "read_volts"));
    meas(&folder, "bench_libs/libs/meas", "meas.raw");
    folder.file("bench_libs/main.lcf", caller("main", "libs.meas", "read_volts"));
    bench_b(&folder, "bench_b", "../bench_a/meas");
    bench_b(&folder, "bench_c", "../bench_libs/libs/meas");
    for inside in ["meas", "meas-main", "bench_a", "bench_libs", "bench_b", "bench_c"] {
        assert_eq!(said(&folder.check(inside)), NOTHING, "{inside}");
    }
    let run = folder.command("bench_b", &["run", ".", "check_supply", "--arg", "x=3"]);
    let shown = String::from_utf8_lossy(&run.stdout);
    assert!(run.status.success() && shown.contains('6'), "{shown}{}", String::from_utf8_lossy(&run.stderr));
}

/// Scenario 5: `use raw` in its place, and the fix that writes `meas.raw`.
#[test]
fn a_library_that_does_not_write_its_whole_name_gets_the_fix() {
    let folder = Folder::new("whole-name");
    meas(&folder, "meas", "raw");
    meas(&folder, "bench_a/meas", "raw");
    folder.file("bench_a/main.lcf", caller("main", "meas", "read_volts"));
    bench_b(&folder, "bench_b", "../bench_a/meas");
    for (inside, file) in [("meas", "read_volts.lcf"), ("bench_a", "meas/read_volts.lcf"), ("bench_b", "<linked>/meas/read_volts.lcf")] {
        let found = folder.check(inside);
        assert_eq!(said(&found), [format!("LC2004 {file}:3")], "{inside}");
        assert!(found[0]["fixes"].to_string().contains("meas.raw"), "{inside}: {}", found[0]);
    }
    // The edits of the fix write what checks.
    let fix = &folder.check("meas")[0]["fixes"][0]["edits"];
    let texts: Vec<&str> = fix.as_array().unwrap().iter().map(|edit| edit["text"].as_str().unwrap()).collect();
    assert_eq!(texts, ["meas.raw", "meas.raw.scale"]);
    let lines: Vec<u64> = fix.as_array().unwrap().iter().map(|edit| edit["span"]["start"]["line"].as_u64().unwrap()).collect();
    assert_eq!(lines, [3, 6]);
}

/// The nearest name of `LC2004` is one that a `use` finds there: the whole name in a folder that has one, and an entry of
/// `dependencies`.
#[test]
fn the_nearest_name_is_one_that_the_file_can_write() {
    let folder = Folder::new("nearest");
    meas(&folder, "meas", "meas.raw");
    bench_b(&folder, "bench_b", "../meas");
    let fix = |inside: &str| {
        let found = folder.check(inside);
        let at = found.iter().find(|one| one["code"] == "LC2004").unwrap_or_else(|| panic!("{inside}: {found:?}"));
        at["fixes"].as_array().into_iter().flatten().map(|fix| fix["edits"][0]["text"].as_str().unwrap().to_owned()).collect::<Vec<_>>()
    };
    folder.file("meas/typed.lcf", caller("typed", "meas.rav", "scale"));
    assert_eq!(fix("meas"), ["meas.raw"]);
    // `raw` alone names nothing in a folder that has a name.
    folder.file("meas/typed.lcf", caller("typed", "rawe", "scale"));
    assert_eq!(fix("meas"), Vec::<String>::new());
    folder.file("meas/typed.lcf", caller("typed", "meas.raw", "scale"));
    folder.file("bench_b/typed.lcf", caller("typed", "meass", "read_volts"));
    assert_eq!(fix("bench_b"), ["meas"]);
}

/// Scenario 8, point 1: one error, on the line of the manifest, and only a run that reaches the library is refused.
#[test]
fn a_library_that_is_not_there_is_one_error_on_its_line() {
    let folder = Folder::new("not-there");
    bench_b(&folder, "moved/bench_b", "../bench_a/meas");
    let found = folder.check("moved/bench_b");
    assert_eq!(said(&found), ["LC0109 labcraft.toml:4"]);
    let why = message(&found[0]);
    assert!(why.contains("`../bench_a/meas`") && why.contains("moved/bench_a/meas`") && !why.contains("//?/"), "{why}");
    let refused = folder.command("moved/bench_b", &["run", ".", "check_supply", "--arg", "x=3"]);
    assert_eq!(refused.status.code(), Some(1), "{}", String::from_utf8_lossy(&refused.stdout));
    let alone = folder.command("moved/bench_b", &["run", ".", "alone", "--arg", "x=3"]);
    assert!(alone.status.success(), "{}{}", String::from_utf8_lossy(&alone.stdout), String::from_utf8_lossy(&alone.stderr));

    // A folder that holds no library, and one that holds another.
    fs::create_dir_all(folder.0.join("moved/bench_a/meas/empty")).unwrap();
    assert!(message(&folder.check("moved/bench_b")[0]).contains("there is no library"));
    folder.file("moved/bench_a/meas/labcraft.toml", "name = \"dsp\"\n");
    let found = folder.check("moved/bench_b");
    assert_eq!(said(&found), ["LC0109 labcraft.toml:4"]);
    assert!(message(&found[0]).contains("the library there is `dsp`"), "{}", found[0]);
}

/// Scenario 9, points 2 to 4.
#[test]
fn what_a_manifest_says_is_judged_on_its_line() {
    let folder = Folder::new("manifest");
    let judged = |manifest: &str| {
        folder.file("p/f.lcf", leaf("f")).file("p/labcraft.toml", manifest);
        folder.check("p")
    };
    assert_eq!(said(&judged("lisence = \"MIT\"\nversion = \"1.2\"\n")), ["LC0110 labcraft.toml:1", "LC0110 labcraft.toml:2"]);
    let reserved = "license = \"MIT\"\nauthors = [\"A\"]\nrepository = \"r\"\nlabcraft = \"0.10.0\"\n\n[build]\nx = 1\n\n[tool.x]\ny = 1\n";
    assert_eq!(said(&judged(reserved)), NOTHING);
    let old = judged("name = \"p\"\nversion = \"1.0.0\"\ndependencies = [\"visa\"]\n");
    assert_eq!(said(&old), ["LC0110 labcraft.toml:3"]);
    assert_eq!(old[0]["severity"], "warning");
    let git = judged("[dependencies]\ndsp = { git = \"https://example.org/dsp\" }\n");
    assert_eq!(said(&git), ["LC0108 labcraft.toml:2"]);
    assert!(message(&git[0]).contains("needs a newer LabCraft"), "{}", git[0]);
    for path in ["/shared/dsp", "C:/shared/dsp", "//server/share/dsp", "..\\\\shared\\\\dsp"] {
        assert_eq!(said(&judged(&format!("[dependencies]\ndsp = {{ path = \"{path}\" }}\n"))), ["LC0108 labcraft.toml:2"], "{path}");
    }
}

/// Scenario 9, point 2: a library named as a shipped one takes its place, for the project and not for a shipped library.
#[test]
fn an_entry_named_as_a_shipped_library_replaces_it_with_a_warning() {
    let folder = Folder::new("replaces");
    folder
        .file("shared/visa/double.lcf", leaf("double"))
        .file("p/labcraft.toml", "[dependencies]\nvisa = { path = \"../shared/visa\" }\n")
        .file("p/f.lcf", caller("f", "visa", "double"))
        .file("p/g.lcf", "labcraft 1\n\nuse scpi\n\nfn g() -> () {}\n");
    let found = folder.check("p");
    assert_eq!(said(&found), ["LC0112 labcraft.toml:2"]);
    assert_eq!(found[0]["severity"], "warning");
}

/// `use visa` in a project that has a name takes the shipped library, not its folder `visa`, which is `meas.visa`.
#[test]
fn a_use_that_passes_by_a_folder_of_a_named_project_is_a_warning() {
    let folder = Folder::new("passes-by");
    let uses = |library: &str, name: &str| format!("labcraft 1\n\nuse {library}\n\nfn {name}() -> () {{}}\n");
    folder
        .file("p/labcraft.toml", "name = \"meas\"\n")
        .file("p/visa/double.lcf", leaf("double"))
        .file("p/queue/double.lcf", leaf("double"))
        .file("p/dsp/gain.lcf", leaf("gain"))
        .file("p/core/double.lcf", leaf("double"))
        .file("libs/dsp/gain.lcf", leaf("gain"))
        .file("p/f.lcf", uses("visa", "f"))
        .file("p/g.lcf", uses("queue", "g"))
        .file("p/h.lcf", uses("dsp", "h"))
        .file("p/i.lcf", uses("core", "i"))
        .file("p/raw/j.lcf", uses("visa", "j"))
        .file("p/k.lcf", uses("meas.visa", "k"));
    let found = folder.check_with("p", &[".", "--lib-path", "../libs"]);
    assert_eq!(said(&found), ["LC2029 f.lcf:3", "LC2029 g.lcf:3", "LC2029 h.lcf:3", "LC2029 raw/j.lcf:3"]);
    assert!(found.iter().all(|one| one["severity"] == "warning"));
    let visa = "`visa` is the library shipped with LabCraft, not the folder `visa` of this project, which a file writes `meas.visa` (4.2)";
    assert_eq!(message(&found[0]), visa);
    assert!(message(&found[1]).starts_with("`queue` is the library of the language,"), "{}", found[1]);
    assert!(message(&found[2]).starts_with("`dsp` is the library of a `--lib-path`,"), "{}", found[2]);
    // Without a `name`, the folders of the project take their place.
    folder.file("p/labcraft.toml", "version = \"1.0.0\"\n").file("p/k.lcf", uses("visa", "k"));
    assert_eq!(said(&folder.check_with("p", &[".", "--lib-path", "../libs"])), NOTHING);
}

/// In the folder `visa` itself, `meas.visa` would be a cycle, so nothing is said; in a sub-library of it, it is not one.
#[test]
fn a_file_of_the_folder_itself_is_not_told_to_use_it() {
    let folder = Folder::new("passes-by-itself");
    let uses = |library: &str, name: &str| format!("labcraft 1\n\nuse {library}\n\nfn {name}() -> () {{}}\n");
    folder.file("p/labcraft.toml", "name = \"meas\"\n").file("p/visa/w.lcf", uses("visa", "w"));
    assert_eq!(said(&folder.check("p")), NOTHING);
    folder.file("p/visa/raw/j.lcf", uses("visa", "j"));
    assert_eq!(said(&folder.check("p")), ["LC2029 visa/raw/j.lcf:3"]);
    // What the warning advises, in each of the two places.
    folder.file("p/visa/raw/j.lcf", uses("meas.visa", "j"));
    assert_eq!(said(&folder.check("p")), NOTHING);
    folder.file("p/visa/w.lcf", uses("meas.visa", "w"));
    assert_eq!(said(&folder.check("p")), ["LC2021 visa/w.lcf:3"]);
}

/// An entry that has the name of a library of the language that nothing replaces is read and never used.
#[test]
fn an_entry_named_as_a_library_that_nothing_replaces_is_a_warning() {
    let folder = Folder::new("never-used");
    folder.file("shared/lib/double.lcf", leaf("double")).file("p/f.lcf", leaf("f"));
    let manifest = |name: &str| format!("[dependencies]\n{name} = {{ path = \"../shared/lib\" }}\n");
    for name in ["core", "string", "array", "errors", "time", "ui"] {
        folder.file("p/labcraft.toml", manifest(name));
        let found = folder.check("p");
        assert_eq!(said(&found), ["LC0110 labcraft.toml:2"], "{name}");
        assert_eq!(message(&found[0]), format!("`{name}` is a library of the language, which nothing replaces: this entry is never used (4.3)"));
    }
    // `queue` gives way to an entry.
    folder.file("p/labcraft.toml", manifest("queue"));
    assert_eq!(said(&folder.check("p")), ["LC0112 labcraft.toml:2"]);
}

#[test]
fn a_folder_with_a_manifest_alone_is_a_library() {
    let folder = Folder::new("empty");
    folder.file("p/labcraft.toml", "name = \"p\"\nversion = \"0.1.0\"\n");
    assert_eq!(said(&folder.check("p")), NOTHING);
    folder.file("q/f.lcf", "labcraft 1\n\nuse meas\nuse tools\n\nfn f() -> () {}\n").file("q/tools/labcraft.toml", "name = \"tools\"\n");
    folder.file("libs/meas/labcraft.toml", "name = \"meas\"\n");
    assert_eq!(said(&folder.check_with("q", &[".", "--lib-path", "../libs"])), NOTHING);
    folder.file("q/labcraft.toml", "[dependencies]\nmeas = { path = \"../libs/meas\" }\n");
    assert_eq!(said(&folder.check("q")), NOTHING);
}

/// `docs/cli.md`, section 3, rule 4: the library of the file, then what holds it, then the folder given; and a project does
/// not see what its libraries add.
#[test]
fn a_library_uses_its_own_dependencies_then_those_of_the_project() {
    let folder = Folder::new("chain");
    meas(&folder, "a/meas", "meas.raw");
    folder
        .file("a/meas/labcraft.toml", "name = \"meas\"\nversion = \"1.3.0\"\n\n[dependencies]\ndsp = { path = \"../../shared/dsp\" }\n")
        .file("a/meas/raw/scale.lcf", caller("scale", "dsp", "gain"))
        .file("a/meas/lacks.lcf", caller("lacks", "tools", "turn"))
        .file("shared/dsp/gain.lcf", leaf("gain"))
        .file("shared/tools/turn.lcf", leaf("turn"));
    bench_b(&folder, "b", "../a/meas");
    let lacks = folder.check("b");
    assert_eq!(said(&lacks), ["LC2004 <linked>/meas/lacks.lcf:3"], "nothing gives it `tools`");
    folder.file("b/labcraft.toml", "[dependencies]\nmeas = { path = \"../a/meas\" }\ntools = { path = \"../shared/tools\" }\n");
    assert_eq!(said(&folder.check("b")), NOTHING, "the project gives what the library lacks");
    folder.file("b/f.lcf", caller("f", "dsp", "gain"));
    assert_eq!(said(&folder.check("b")), ["LC2004 f.lcf:3"], "the project names what it uses itself");
}

#[test]
fn a_function_that_the_library_does_not_have_says_which_library_was_read() {
    let folder = Folder::new("which");
    meas(&folder, "bench_a/meas", "meas.raw");
    bench_b(&folder, "bench_b", "../bench_a/meas");
    folder.file("bench_b/check_supply.lcf", caller("check_supply", "meas", "within"));
    let found = folder.check("bench_b");
    assert_eq!(said(&found), ["LC2002 check_supply.lcf:6"]);
    let why = message(&found[0]);
    assert!(why.contains("1.3.0") && why.contains("`../bench_a/meas`") && why.contains("no function `within`"), "{why}");
}

/// Spec 4.3: one name is one library.
#[test]
fn a_name_of_two_folders_is_an_error() {
    let folder = Folder::new("two");
    meas(&folder, "a/meas", "meas.raw");
    meas(&folder, "p/meas", "meas.raw");
    folder.file("p/labcraft.toml", "[dependencies]\nmeas = { path = \"../a/meas\" }\n").file("p/f.lcf", caller("f", "meas", "read_volts"));
    assert_eq!(said(&folder.check("p")), ["LC2026 labcraft.toml:2"], "a folder of the project");
    assert_eq!(folder.check("p")[0]["related"][0]["file"], "./meas");
    // `meas` holds no file of its own: `use meas` would read the other folder, and `use meas.raw` this one.
    fs::remove_file(folder.0.join("p/meas/read_volts.lcf")).unwrap();
    fs::remove_file(folder.0.join("p/meas/labcraft.toml")).unwrap();
    assert_eq!(said(&folder.check("p")), ["LC2026 labcraft.toml:2"], "a folder that holds a library");

    let dsp = |place: &str| folder.file(&format!("{place}/dsp/gain.lcf"), leaf("gain")).0.clone();
    dsp("one");
    dsp("two");
    folder
        .file("q/labcraft.toml", "[dependencies]\ndsp = { path = \"../one/dsp\" }\nlib = { path = \"../lib\" }\n")
        .file("q/f.lcf", caller("f", "lib", "g"))
        .file("lib/labcraft.toml", "[dependencies]\ndsp = { path = \"../two/dsp\" }\n")
        .file("lib/g.lcf", leaf("g"));
    let found = folder.check("q");
    assert_eq!(said(&found), ["LC2026 <linked>/lib/labcraft.toml:2"], "two manifests, two folders");
    assert_eq!(found[0]["related"][0]["file"], "labcraft.toml");
    folder.file("lib/labcraft.toml", "[dependencies]\ndsp = { path = \"../one/./dsp\" }\n");
    assert_eq!(said(&folder.check("q")), NOTHING, "two manifests, one folder");
}

/// In a folder whose manifest gives it a name too, and the names of a run are those that `functions.list` gives.
#[test]
fn a_named_project_keeps_one_name_for_one_library() {
    let folder = Folder::new("named");
    meas(&folder, "meas", "meas.raw");
    folder.file("other/raw/scale.lcf", leaf("scale"));
    for name in ["raw.scale", "meas.raw.scale"] {
        let run = folder.command("meas", &["run", ".", name, "--arg", "x=3"]);
        assert!(run.status.success(), "{name}: {}{}", String::from_utf8_lossy(&run.stdout), String::from_utf8_lossy(&run.stderr));
    }
    for entry in ["raw = { path = \"../other/raw\" }", "meas = { path = \"../other/raw\" }"] {
        folder.file("meas/labcraft.toml", format!("name = \"meas\"\n\n[dependencies]\n{entry}\n"));
        assert_eq!(said(&folder.check("meas")), ["LC2026 labcraft.toml:4"], "{entry}");
    }
}

/// A folder that holds a manifest alone is a library with nothing to draw (`docs/cli.md`, 7.6).
#[test]
fn a_manifest_alone_has_nothing_to_draw() {
    let folder = Folder::new("nothing-to-draw");
    folder.file("p/labcraft.toml", "name = \"p\"\n");
    let output = folder.command("p", &["diagram", "--svg", "--out", "out", "."]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stdout).contains("LC7003"), "{}", String::from_utf8_lossy(&output.stdout));
}

/// Hostile manifests: they end, with a code.
#[test]
fn libraries_that_name_each_other_end() {
    let folder = Folder::new("loop");
    folder
        .file("a/labcraft.toml", "name = \"a\"\n\n[dependencies]\nb = { path = \"../b\" }\n")
        .file("a/f.lcf", caller("f", "b", "g"))
        .file("b/labcraft.toml", "name = \"b\"\n\n[dependencies]\nc = { path = \"../c\" }\n")
        .file("b/g.lcf", caller("g", "c", "h"))
        .file("c/labcraft.toml", "name = \"c\"\n\n[dependencies]\nb = { path = \"../b\" }\n")
        .file("c/h.lcf", caller("h", "b", "g"));
    let found = folder.check("a");
    assert_eq!(found.iter().map(|found| found["code"].as_str().unwrap()).collect::<Vec<_>>(), ["LC2021"], "{found:?}");
    // Above the top of the disk, and a whole disk of names.
    folder.file("p/f.lcf", leaf("f")).file("p/labcraft.toml", format!("[dependencies]\nx = {{ path = \"{}x\" }}\n", "../".repeat(60)));
    assert_eq!(said(&folder.check("p")), ["LC0109 labcraft.toml:2"]);
    let many: String = (0..300).map(|index| format!("l{index} = {{ path = \"../many/l{index}\" }}\n")).collect();
    for index in 0..300 {
        folder.file(&format!("many/l{index}/labcraft.toml"), "");
    }
    folder.file("p/labcraft.toml", format!("[dependencies]\n{many}"));
    let found = folder.check("p");
    assert_eq!(found.iter().filter(|found| found["code"] == "LC0010").count(), 44, "300 less the 256 that are read");
}

/// The bounds of `docs/cli.md`, section 3: past 1024 entries, one error on the first left out, whoever writes them.
#[test]
fn a_manifest_of_too_many_entries_says_it_once() {
    let folder = Folder::new("entries");
    let wrong: String = (0..3000).map(|index| format!("a{index} = 1\n")).collect();
    folder.file("p/f.lcf", leaf("f")).file("p/labcraft.toml", format!("[dependencies]\n{wrong}"));
    let found = folder.check_with("p", &[".", "--max-report", "5000"]);
    assert_eq!(found.iter().filter(|one| one["code"] == "LC0108").count(), 1024);
    assert_eq!(said(&found).iter().filter(|one| !one.starts_with("LC0108")).collect::<Vec<_>>(), ["LC0010 labcraft.toml:1026"]);
    // In a linked library, under several names: the same bound for all of them together.
    folder.file("x/f.lcf", leaf("f")).file("x/labcraft.toml", format!("[dependencies]\n{wrong}"));
    let names: String = (0..8).map(|index| format!("x{index} = {{ path = \"../x\" }}\n")).collect();
    folder.file("p/labcraft.toml", format!("[dependencies]\n{names}"));
    let found = folder.check_with("p", &[".", "--max-report", "5000"]);
    assert_eq!(found.iter().filter(|one| one["code"] == "LC0108").count(), 1024 - 8);
    assert_eq!(found.iter().filter(|one| one["code"] == "LC0010").count(), 1);
    // A path through more than 64 folders.
    folder.file("p/labcraft.toml", format!("[dependencies]\nx = {{ path = \"{}x\" }}\n", "x/../".repeat(40)));
    assert_eq!(said(&folder.check("p")), ["LC0108 labcraft.toml:2"]);
}

/// A report cuts a long message: the reason comes before the path, which a deep folder makes long.
#[test]
fn a_library_that_is_not_there_says_why_in_a_deep_folder() {
    let folder = Folder::new("deep");
    let deep = format!("{0}/{0}/{0}/{0}", "d".repeat(40));
    bench_b(&folder, &format!("{deep}/b"), "../a/meas");
    let found = folder.check(&format!("{deep}/b"));
    assert!(message(&found[0]).contains("there is no folder where it leads"), "{}", found[0]);
}

/// A link is not followed, on the way as at the end.
#[cfg(unix)]
#[test]
fn a_symbolic_link_on_the_path_is_not_followed() {
    let folder = Folder::new("link");
    meas(&folder, "real/meas", "meas.raw");
    std::os::unix::fs::symlink(folder.0.join("real"), folder.0.join("linked")).unwrap();
    bench_b(&folder, "b", "../linked/meas");
    let found = folder.check("b");
    assert_eq!(said(&found), ["LC0109 labcraft.toml:4"]);
    assert!(message(&found[0]).contains("symbolic link"), "{}", found[0]);
}

/// Names are compared exactly, even on a file system that ignores case (R-20).
#[test]
fn a_path_is_compared_exactly() {
    let folder = Folder::new("case");
    meas(&folder, "a/meas", "meas.raw");
    bench_b(&folder, "b", "../A/meas");
    assert_eq!(said(&folder.check("b")), ["LC0109 labcraft.toml:4"]);
}

/// A manifest makes a library of its own folder alone, not of the next one given.
#[test]
fn an_empty_folder_after_one_with_a_manifest_is_still_said() {
    let folder = Folder::new("manifest-then-empty");
    folder.file("a/labcraft.toml", "name = \"meas\"\n");
    fs::create_dir_all(folder.0.join("empty")).unwrap();
    assert_eq!(said(&folder.check_with(".", &["a"])), NOTHING);
    for args in [["a", "empty"], ["empty", "a"]] {
        let found = folder.check_with(".", &args);
        assert_eq!(found.iter().map(|one| one["code"].as_str().unwrap()).collect::<Vec<_>>(), ["LC0002"], "{args:?}");
    }
}

/// A library of a `--lib-path` follows its own manifest too (`docs/cli.md`, 3).
#[test]
fn a_library_of_a_lib_path_has_its_name_and_its_dependencies() {
    let folder = Folder::new("lib-path");
    meas(&folder, "libs/meas", "meas.raw");
    folder
        .file("libs/meas/labcraft.toml", "name = \"meas\"\n\n[dependencies]\ndsp = { path = \"../../shared/dsp\" }\n")
        .file("libs/meas/raw/scale.lcf", caller("scale", "dsp", "gain"))
        .file("shared/dsp/gain.lcf", leaf("gain"))
        .file("p/f.lcf", caller("f", "meas", "read_volts"));
    assert_eq!(said(&folder.check_with("p", &[".", "--lib-path", "../libs"])), NOTHING);
}

/// Scenarios 6 and 7 on the disk: the library of `bench_a` is linked in `bench_b`, then copied into it, and the run gives the same. The
/// original keeps its bytes.
#[test]
fn a_library_is_linked_then_copied_and_its_original_never_changes() {
    let folder = Folder::new("link-then-copy");
    meas(&folder, "bench_a/meas", "meas.raw");
    folder.file("bench_b/check_supply.lcf", caller("check_supply", "meas", "read_volts"));
    let held = |place: &str| {
        let files = ["labcraft.toml", "read_volts.lcf", "raw/scale.lcf"];
        files.map(|file| fs::read_to_string(folder.0.join(place).join(file)).unwrap())
    };
    let original = held("bench_a/meas");
    let exec = |id: &str, args: &str| folder.command("bench_b", &["exec", id, args]);
    let ran = || {
        let run = folder.command("bench_b", &["run", ".", "check_supply", "--arg", "x=3"]);
        assert!(run.status.success(), "{}{}", String::from_utf8_lossy(&run.stdout), String::from_utf8_lossy(&run.stderr));
        String::from_utf8_lossy(&run.stdout).contains('6')
    };
    // A folder that holds no library.
    let refused = exec("library.add", r#"{ "from": "../bench_a" }"#);
    assert!(!refused.status.success() && !folder.0.join("bench_b/labcraft.toml").exists());

    let added = exec("library.add", r#"{ "from": "../bench_a/meas" }"#);
    assert!(added.status.success(), "{}{}", String::from_utf8_lossy(&added.stdout), String::from_utf8_lossy(&added.stderr));
    let manifest = fs::read_to_string(folder.0.join("bench_b/labcraft.toml")).unwrap();
    assert_eq!(manifest, "[dependencies]\nmeas = { path = \"../bench_a/meas\" }\n", "with `/` on Windows too");
    assert_eq!(said(&folder.check("bench_b")), NOTHING);
    assert!(ran());

    let copied = exec("library.copy_into_project", r#"{ "names": ["meas"] }"#);
    assert!(copied.status.success(), "{}{}", String::from_utf8_lossy(&copied.stdout), String::from_utf8_lossy(&copied.stderr));
    assert!(!folder.0.join("bench_b/labcraft.toml").exists());
    let from = "copied_from = { path = \"../../bench_a/meas\", version = \"1.3.0\" }\n";
    assert_eq!(held("bench_b/meas"), [format!("{}{from}", original[0]), original[1].clone(), original[2].clone()]);
    assert_eq!(held("bench_a/meas"), original);
    // Alone in another folder, it still checks and runs.
    fs::rename(folder.0.join("bench_a"), folder.0.join("gone")).unwrap();
    assert_eq!(said(&folder.check("bench_b")), NOTHING);
    assert!(ran());
}

/// Scenario 9, point 1: no manifest of the repository says anything. `the_programs_of_the_repository_are_clean` checks the rest.
#[test]
fn the_shipped_manifests_say_nothing() {
    let libs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../libs");
    let mut count = 0;
    for entry in fs::read_dir(&libs).unwrap() {
        let path = entry.unwrap().path();
        if path.join("labcraft.toml").is_file() {
            count += 1;
            let output = Command::new(env!("CARGO_BIN_EXE_labcraft-cli")).current_dir(&path).args(["check", "--json", "."]).output().unwrap();
            let document: Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(said(document["diagnostics"].as_array().unwrap()), NOTHING, "{}", path.display());
        }
    }
    assert!(count >= 6, "{count}");
}
