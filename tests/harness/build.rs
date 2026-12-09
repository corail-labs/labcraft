//! Embeds the corpora in the test binary, since WASM has no file system (`docs/architecture.md`, section 8).
//! Walking the folders here means that a new file joins the tests with nothing to declare.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    let root = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../..").canonicalize().unwrap();
    let mut out = String::new();

    let mut programs = Vec::new();
    for folder in ["examples", "libs", "docs/rfc"] {
        println!("cargo::rerun-if-changed={}", root.join(folder).display());
        walk(&root.join(folder), &mut programs);
    }
    writeln!(out, "pub static PROGRAMS: &[Embedded] = &[{}];", embedded(&root, &programs)).unwrap();

    // The manifests of these folders, which say what their libraries mark `always` or `atomic` and declare as resources; those
    // of the type errors too, for a case of `atomic` (scenario 7 of 0.7.0).
    let mut manifests = Vec::new();
    for folder in ["examples", "libs", "docs/rfc", "tests/acceptance/type-errors"] {
        walk_with(&root.join(folder), &mut manifests, "toml");
    }
    manifests.retain(|path| path.file_name().is_some_and(|name| name == "labcraft.toml"));
    writeln!(out, "pub static MANIFESTS: &[Embedded] = &[{}];", embedded(&root, &manifests)).unwrap();

    // The simulation files of `examples/`, which a case of the corpus of runs may name (`examples/soak_bench/`, scenarios 1
    // and 3 of 0.7.0): every `.toml` but the manifests and what a session writes in `.labcraft/`.
    let mut simulations = Vec::new();
    walk_with(&root.join("examples"), &mut simulations, "toml");
    simulations.retain(|path| {
        path.file_name().is_some_and(|name| name != "labcraft.toml") && !path.components().any(|part| part.as_os_str() == ".labcraft")
    });
    writeln!(out, "pub static SIMULATIONS: &[Embedded] = &[{}];", embedded(&root, &simulations)).unwrap();

    // The text form of the IR of each function of `PROGRAMS` (`docs/ir.md`, section 8).
    let snapshots = root.join("tests/harness/snapshots");
    println!("cargo::rerun-if-changed={}", snapshots.display());
    let mut stored = Vec::new();
    if snapshots.is_dir() {
        walk_with(&snapshots, &mut stored, "ir");
    }
    writeln!(out, "pub static SNAPSHOTS: &[Embedded] = &[{}];", embedded(&root, &stored)).unwrap();

    // The SVG of each function of `PROGRAMS` (`docs/architecture.md`, 11.6).
    let diagrams = snapshots.join("diagram");
    let mut drawn = Vec::new();
    if diagrams.is_dir() {
        walk_with(&diagrams, &mut drawn, "svg");
    }
    writeln!(out, "pub static DIAGRAMS: &[Embedded] = &[{}];", embedded(&root, &drawn)).unwrap();

    // The SVG of the function of each case of the corpus of runs, with the values of its trace (`docs/cli.md`, 7.3).
    let traced = snapshots.join("trace");
    let mut with_values = Vec::new();
    if traced.is_dir() {
        walk_with(&traced, &mut with_values, "svg");
    }
    writeln!(out, "pub static TRACED: &[Embedded] = &[{}];", embedded(&root, &with_values)).unwrap();

    for (name, folder) in [("HOSTILE", "tests/acceptance/hostile"), ("TYPE_ERRORS", "tests/acceptance/type-errors")] {
        let corpus = root.join(folder);
        println!("cargo::rerun-if-changed={}", corpus.display());
        let mut cases: Vec<PathBuf> = fs::read_dir(&corpus).unwrap().map(|entry| entry.unwrap().path()).collect();
        cases.sort();
        writeln!(out, "pub static {name}: &[Case] = &[").unwrap();
        for case in cases {
            let mut files = Vec::new();
            walk(&case, &mut files);
            let name = case.file_name().unwrap().to_str().unwrap();
            let expected = case.join("expected.json");
            writeln!(out, "Case {{ name: {name:?}, files: &[{}], expected: include_str!({expected:?}) }},", embedded(&root, &files)).unwrap();
        }
        writeln!(out, "];").unwrap();
    }

    // The corpus of runs (`tests/acceptance/runs/`): each case its `run.json` and `expected.json`, its own programs,
    // simulation files and traces if it has some, and the simulation files shipped with `visa`, which most cases name.
    let sims = root.join("libs/visa/sim");
    let mut shipped = Vec::new();
    walk_with(&sims, &mut shipped, "toml");
    writeln!(out, "pub static SIMS: &[Embedded] = &[{}];", embedded(&root, &shipped)).unwrap();
    let corpus = root.join("tests/acceptance/runs");
    println!("cargo::rerun-if-changed={}", corpus.display());
    let mut cases: Vec<PathBuf> =
        fs::read_dir(&corpus).unwrap().map(|entry| entry.unwrap().path()).filter(|path| path.join("run.json").is_file()).collect();
    cases.sort();
    writeln!(out, "pub static RUNS: &[RunCase] = &[").unwrap();
    for case in cases {
        let mut files = Vec::new();
        walk(&case, &mut files);
        walk_with(&case, &mut files, "toml");
        // The trace that a case replays (`replay` of `run.start`, cli.md 6.4).
        walk_with(&case, &mut files, "jsonl");
        let name = case.file_name().unwrap().to_str().unwrap();
        let (run, expected) = (case.join("run.json"), case.join("expected.json"));
        writeln!(
            out,
            "RunCase {{ name: {name:?}, files: &[{}], run: include_str!({run:?}), expected: include_str!({expected:?}) }},",
            embedded(&root, &files)
        )
        .unwrap();
    }
    writeln!(out, "];").unwrap();

    fs::write(PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("corpus.rs"), out).unwrap();
}

/// The programs below a folder, in the same order on every machine.
fn walk(folder: &Path, files: &mut Vec<PathBuf>) {
    walk_with(folder, files, "lcf");
}

/// The files below a folder with this extension, or `.lct` for programs, in the same order on every machine.
fn walk_with(folder: &Path, files: &mut Vec<PathBuf>, wanted: &str) {
    let mut entries: Vec<PathBuf> = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            walk_with(&path, files, wanted);
        } else if path.extension().is_some_and(|extension| extension == wanted || (wanted == "lcf" && extension == "lct")) {
            files.push(path);
        }
    }
}

fn embedded(root: &Path, files: &[PathBuf]) -> String {
    let mut out = String::new();
    for file in files {
        let path = file.strip_prefix(root).unwrap().to_str().unwrap().replace('\\', "/");
        write!(out, "Embedded {{ path: {path:?}, bytes: include_bytes!({file:?}) }},").unwrap();
    }
    out
}
