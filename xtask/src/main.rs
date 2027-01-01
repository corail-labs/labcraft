//! Workspace tooling: `cargo xtask <command>` (`docs/architecture.md`, section 7).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod assets;
mod clean_room;
mod codes;
mod commands;
mod docs;
mod fast;
mod hooks;
mod layers;
mod libs;
mod licences;
mod notices;
mod packaging;
mod pr_body;
mod release_notes;
mod setup;
mod unicode;
mod web;

/// The function of 1,000 nodes and 2,000 wires of `bounds`.
#[path = "../../tests/harness/tests/frames_case/mod.rs"]
mod frames_case;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use serde_json::Value;

const USAGE: &str = "\
usage: cargo xtask <command>

commands:
  ci        lint, stack, test, bounds, wasm; stops at the first failure; --changed asks `.github/scripts/code-changed.sh`
            whether the branch changes only prose, and then runs the lint of the documents alone
  fast      before a push: lint, then the tests of the crates that own a file the branch changes, in one command; goes on
            after a failure, and says what it did not run; --list prints the files, the crates and the commands, and runs
            nothing; not part of ci
  setup     installs what ci needs and is missing (the WASM target, wasm-bindgen-test-runner), saying each command;
            checks Python and, on Windows, the path of the repository
  lint      fmt --check, layers, licences, libs, codes, commands, assets, clean-room, docs, packaging, clippy -D warnings
  test      the tests of the workspace, through cargo-nextest when it is installed (the test-group clock last, on its
            own), then the doctests
  stack     the stack that a file takes at the ceiling of nesting, without optimization: format and check within half of
            what a host gives, with the figures, and ir within all of it
  layers    a crate depends only on lower layers
  licences  no GPL, LGPL or AGPL dependency (D-23)
  libs      no crate of crates/ depends on libs/ or on a native crate of examples/, and none embeds their files but
            crates/check/src/primitive_blocks.rs those of libs/core, libs/string, libs/errors, libs/array, libs/time,
            libs/ui, libs/bytes, libs/queue and libs/notifier
  codes     the enumeration Code equals the tables of docs/cli.md, section 5, labcraft_visa::CODES those of simulation.md, 7, labcraft_net::CODES that of libs/net, and labcraft_serial::CODES that of libs/serial
  commands  the registry of engine equals the tables of docs/commands.md, section 6: ids, parameters, which are required, their defaults
  assets    every asset has its line in ATTRIBUTION.md, and every file that it names exists
  clean-room no LabVIEW file in the repository, tracked or about to be added (D-23)
  docs      no date, `Last updated` nor `decision of the owner` in docs/*.md, but decisions.md and acceptance-*.md
  packaging every .xml and .wxs file of packaging/ is well formed
  bounds    fmt, check, diagram and run of the cases of scenario 4 stay within their bounds, in release; memory on Linux only
  wasm      format, check, trace, ir, runtime, net, serial, visa, results_log, diagram, engine, editor, panel and labcraft-web build for wasm32-unknown-unknown, and the harness and labcraft-web pass there
  hooks     the Python tests of the hook of the agents (.claude/hooks); not part of ci
  web       clippy for WASM of labcraft-web, then trunk build --release into target/web; not part of ci
  web-serve serves target/web on http://127.0.0.1:8770/, to try the viewer in a browser; not part of ci
  web-smoke target/web in headless Chrome, as a browser opens it and with WebGL2 asked for: the page draws, traps its worker and draws again, edits, undoes and redoes, sets settings, downloads a zip that it checks, and loads again; not part of ci
  frames    builds labcraft in release and opens it on the function of 1,000 nodes and 2,000 wires of bounds, timing
            each frame (LABCRAFT_FRAMES), to see 60 frames/s by hand before a tag; not part of ci
  figures [--against FILE]  the size and the figure of stability of each example, in Markdown, for the summary of CI;
            with --against, fails when a figure of stability is worse than in FILE (scenario 5 of M1); not part of ci
  unicode   writes the tables of types::text from the Unicode Character Database, downloaded once into target/; not part of ci
  pr-body FILE  the description of a pull request in FILE keeps every box of the checklist of
            .github/pull_request_template.md, ticks the two of the clean room and says what a user sees; not part of ci:
            the workflow pr-body runs it
  release-notes [TAG]  what the pull requests merged since TAG (the last tag of a release) say that a user sees, in
            Markdown, to write the note of a release from; needs gh; not part of ci
  fuzz-licences  the same as licences, for fuzz/, outside the workspace; not part of ci: the job fuzz runs it
  notices TARGET OUT  writes into OUT the licences of the crates built into the binaries of a release for TARGET;
            not part of ci: the workflow release runs it
";

/// Set on a `cargo test` that watches the stack: `[profile.test]` of `Cargo.toml` optimizes our crates, which then take
/// far less of it than a debug build does.
const NOT_OPTIMIZED: (&str, &str) = ("CARGO_PROFILE_TEST_OPT_LEVEL", "0");

const WASM_TARGET: &str = "wasm32-unknown-unknown";
const WASM_RUNNER: &str = "wasm-bindgen-test-runner";
/// About the call stack of V8 in a worker, half of the 984 KiB of a page: the web viewer works in a worker
/// (`docs/architecture.md`, sections 4 and 5). The runner passes this to Node.
const WASM_ENGINE_STACK: &str = "--stack-size=492";

fn main() -> ExitCode {
    let command = std::env::args().nth(1);
    let flags: Vec<String> = std::env::args().skip(2).collect();
    let result = match command.as_deref() {
        Some("ci") => ci(&flags),
        Some("fast") => fast::run(&flags),
        Some("lint") => lint(),
        Some("test") => test(),
        Some("stack") => stack(),
        Some("layers") => check_layers(),
        Some("licences") => check_licences(),
        Some("fuzz-licences") => check_fuzz_licences(),
        Some("notices") => match (std::env::args().nth(2), std::env::args().nth(3)) {
            (Some(target), Some(out)) => write_notices(&target, Path::new(&out)),
            _ => Err(format!("notices needs a target and a file\n\n{USAGE}")),
        },
        Some("libs") => check_libs(),
        Some("codes") => check_codes(),
        Some("commands") => check_commands(),
        Some("assets") => check_assets(),
        Some("unicode") => unicode::generate(&root()),
        Some("wasm") => wasm(),
        Some("bounds") => bounds(),
        Some("figures") => match (std::env::args().nth(2).as_deref(), std::env::args().nth(3)) {
            (None, _) => figures(None),
            (Some("--against"), Some(file)) => figures(Some(Path::new(&file))),
            _ => Err(format!("figures takes nothing, or `--against FILE`\n\n{USAGE}")),
        },
        Some("frames") => frames(),
        Some("web") => web::build(&root()),
        Some("web-serve") => web::serve(&root()),
        Some("web-smoke") => web::smoke(&root()),
        Some("hooks") => hooks::run(&root()),
        Some("clean-room") => clean_room::check(&root()),
        Some("docs") => docs::check(&root()),
        Some("packaging") => packaging::check(&root()),
        Some("pr-body") => match std::env::args().nth(2) {
            Some(file) => pr_body::check(&root(), Path::new(&file)),
            None => Err(format!("pr-body needs the file of a description\n\n{USAGE}")),
        },
        Some("release-notes") => release_notes::write(&root(), std::env::args().nth(2).as_deref()),
        Some("setup") => setup::run(&root()),
        Some("-h" | "--help" | "help") | None => {
            print!("{USAGE}");
            Ok(())
        }
        Some(other) => Err(format!("unknown command `{other}`\n\n{USAGE}")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

/// The whole gate. The workflow `checks` runs its parts in jobs of their own, side by side: `lint`, `stack`, `test`, and
/// `bounds` with `wasm`.
fn whole() -> Result<(), String> {
    lint()?;
    stack()?;
    test()?;
    bounds()?;
    wasm()
}

/// `ci`, and with `--changed` the question of what the branch changes (issue 458): the workflow `checks` already skips
/// the jobs that build and run code for a pull request that changes only prose (#145), and this does the same on the
/// machine of the person who sends it.
fn ci(flags: &[String]) -> Result<(), String> {
    match flags {
        [] => whole(),
        [one] if one == "--changed" => changed(),
        _ => Err(format!("ci takes nothing, or `--changed`, not `{}`\n\n{USAGE}", flags.join(" "))),
    }
}

/// `ci --changed`: the files the branch changes, against `origin/main` and not committed, go to
/// `.github/scripts/code-changed.sh checks`, which alone holds the rule of what is prose. Its `code=false` runs the parts
/// of `lint` that read the documents and says what it skipped; `code=true`, no file, a script that fails, or no `bash`
/// runs the whole gate (issue 458).
fn changed() -> Result<(), String> {
    let files = match changed_files(&[]) {
        Ok(files) => files,
        Err(why) => {
            println!("ci --changed: {why}: the whole gate runs");
            return whole();
        }
    };
    if files.is_empty() {
        println!("ci --changed: no file changed against origin/main, and none uncommitted: the whole gate runs");
        return whole();
    }
    println!("ci --changed: {} file(s) changed against origin/main and uncommitted", files.len());
    let script = root().join(".github/scripts/code-changed.sh");
    match changes_code(&script, &files) {
        Ok(false) => {
            println!(
                "ci --changed: the branch changes only prose, as `{}` says: fmt, layers, licences, libs, clippy, stack, \
                 test, bounds and wasm are skipped, and the workflow `checks` skips them too (#145)",
                script.display()
            );
            lint_documents()
        }
        Ok(true) => {
            println!("ci --changed: the branch changes code: the whole gate runs");
            whole()
        }
        Err(why) => {
            println!("ci --changed: {why}: the whole gate runs");
            whole()
        }
    }
}

/// The parts of `lint` that read the documents, which a branch that changes only prose can still break (issue 458).
fn lint_documents() -> Result<(), String> {
    check_codes()?;
    check_commands()?;
    check_assets()?;
    clean_room::check(&root())?;
    docs::check(&root())?;
    packaging::check(&root())
}

/// The files the branch changes: those against `origin/main`, those not committed, and the new ones, each once. `flags`
/// go to `git diff`.
fn changed_files(flags: &[&str]) -> Result<Vec<String>, String> {
    let mut files: Vec<String> = Vec::new();
    let diff = |against| [["diff", "--name-only"].as_slice(), flags, &[against]].concat();
    for args in [diff("origin/main...HEAD"), diff("HEAD"), vec!["ls-files", "--others", "--exclude-standard"]] {
        let what = format!("git {}", args.join(" "));
        let output = Command::new("git").args(&args).current_dir(root()).output().map_err(|error| format!("{what}: {error}"))?;
        if !output.status.success() {
            return Err(format!("{what}: {}", String::from_utf8_lossy(&output.stderr).trim()));
        }
        for file in String::from_utf8_lossy(&output.stdout).lines().map(str::trim).filter(|file| !file.is_empty()) {
            if !files.iter().any(|known| known == file) {
                files.push(file.to_owned());
            }
        }
    }
    Ok(files)
}

/// Why `changes_code` gave no answer. `NoBash` is the machine and not the branch: there is no `bash` to ask, so the
/// whole gate runs. `Unusable` is the script itself: it failed, it said nothing, or it is not there, and the whole gate
/// runs too, but a test that meets it fails instead of passing quietly.
enum Why {
    NoBash(String),
    Unusable(String),
}

impl std::fmt::Display for Why {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Why::NoBash(why) | Why::Unusable(why) => formatter.write_str(why),
        }
    }
}

/// The `bash` that runs the script. On Windows it is the one of Git for Windows: `Command::new("bash")` looks in
/// `System32` before `PATH`, where a machine with WSL has `bash.exe`, and that one gets `d:\…\code-changed.sh` with
/// the backslashes stripped and does not see `CHANGED_FILES` or `GITHUB_OUTPUT` unless `WSLENV` lists them, so the
/// script is never found and the whole gate always runs. `git --exec-path` names `…/Git/mingw64/libexec/git-core`, and
/// `bin/bash.exe` is three levels above it. Everywhere else `bash` from `PATH` is the one.
fn bash() -> Result<PathBuf, Why> {
    if !cfg!(windows) {
        return Ok(PathBuf::from("bash"));
    }
    let output = Command::new("git").arg("--exec-path").output().map_err(|error| Why::NoBash(format!("`git --exec-path`: {error}")))?;
    if !output.status.success() {
        return Err(Why::NoBash(format!("`git --exec-path`: {}", String::from_utf8_lossy(&output.stderr).trim())));
    }
    let exec = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    let Some(bash) = bash_of_git(&exec) else {
        return Err(Why::NoBash(format!("`git --exec-path` gave `{exec}`, which has no `bin` three levels above it")));
    };
    if !bash.is_file() {
        return Err(Why::NoBash(format!("no `{}`, the `bash` of Git for Windows", bash.display())));
    }
    Ok(bash)
}

/// The `bash` of Git for Windows, from what `git --exec-path` says: `C:/Program Files/Git/mingw64/libexec/git-core`
/// gives `C:/Program Files/Git/bin/bash.exe`, three levels above it.
fn bash_of_git(exec_path: &str) -> Option<PathBuf> {
    let git = Path::new(exec_path.trim()).ancestors().nth(3)?;
    Some(git.join("bin").join("bash.exe"))
}

/// Whether `files` change code, as the workflow `checks` decides it: the rule is `script`, which is asked rather than
/// copied. `Err` when there is no `bash`, when the script fails, or when it gives no answer: each of those means the
/// whole gate (issue 458).
fn changes_code(script: &Path, files: &[String]) -> Result<bool, Why> {
    let (said, code) = ask(script, files);
    print!("{said}");
    code
}

/// What `script` says of each of `files`, a line each (`prose: docs/vision.md`), and the answer of `changes_code`.
fn ask(script: &Path, files: &[String]) -> (String, Result<bool, Why>) {
    let mut said = String::new();
    let code = answer_of(script, files, &mut said);
    (said, code)
}

fn answer_of(script: &Path, files: &[String], said: &mut String) -> Result<bool, Why> {
    let bash = bash()?;
    let answer = std::env::temp_dir().join(format!("labcraft-code-changed-{}.out", std::process::id()));
    let output = Command::new(&bash)
        .arg(script)
        .arg("checks")
        .current_dir(root())
        .env("EVENT", "pull_request")
        .env("CHANGED_FILES", files.join("\n"))
        .env("GITHUB_OUTPUT", &answer)
        .stderr(Stdio::inherit())
        .output()
        .map_err(|error| Why::NoBash(format!("`{}` is needed for `{}`: {error}", bash.display(), script.display())))?;
    said.push_str(&String::from_utf8_lossy(&output.stdout));
    let answered = std::fs::read_to_string(&answer).unwrap_or_default();
    let _ = std::fs::remove_file(&answer);
    if !output.status.success() {
        return Err(Why::Unusable(format!("`{}` failed ({})", script.display(), output.status)));
    }
    match answered.lines().filter_map(|line| line.strip_prefix("code=")).next_back() {
        Some("true") => Ok(true),
        Some("false") => Ok(false),
        _ => Err(Why::Unusable(format!("`{}` gave no answer", script.display()))),
    }
}

fn lint() -> Result<(), String> {
    run(&["fmt", "--all", "--check"])?;
    check_layers()?;
    check_licences()?;
    check_libs()?;
    check_codes()?;
    check_commands()?;
    check_assets()?;
    clean_room::check(&root())?;
    docs::check(&root())?;
    packaging::check(&root())?;
    run(&["clippy", "--locked", "--workspace", "--all-targets", "--", "-D", "warnings"])
}

/// The two runs of cargo-nextest, each with its filter: the test-group `clock` runs last and on its own (`test`).
const NEXTEST_RUNS: [(&str, &str); 2] =
    [("every test but the group `clock`", "not group(clock)"), ("the group `clock`, last and alone", "group(clock)")];

fn nextest_installed() -> bool {
    let status = cargo().args(["nextest", "--version"]).stdout(Stdio::null()).stderr(Stdio::null()).status();
    status.is_ok_and(|status| status.success())
}

/// cargo-nextest runs the test binaries side by side, where `cargo test` runs them one after the other; without it the
/// gate still runs every test. The test-group `clock` of `.config/nextest.toml`, the tests that bound a duration from
/// above, runs last and on its own, so that nothing an earlier test left closing takes the processor while they read the
/// clock (#420). nextest does not run doctests. All these runs but the doctests go to the end, and the command says
/// which failed.
fn test() -> Result<(), String> {
    let nextest = nextest_installed();
    let cargo = cargo_of("test");
    let mut runs = Vec::new();
    if nextest {
        for (what, filter) in NEXTEST_RUNS {
            runs.push((what, run_on(cargo(), &["nextest", "run", "--locked", "--workspace", "--no-fail-fast", "-E", filter])));
        }
    } else {
        runs.push(("the tests of the workspace", run_on(cargo(), &["test", "--locked", "--workspace", "--no-fail-fast"])));
    }
    let failed: Vec<String> = runs.into_iter().filter_map(|(what, result)| result.err().map(|error| format!("{what}: {error}"))).collect();
    if !failed.is_empty() {
        return Err(failed.join("\n"));
    }
    if nextest { run_on(cargo(), &["test", "--locked", "--workspace", "--doc"]) } else { Ok(()) }
}

/// The `tests/stack.rs` of `format`, `check` and `ir` without optimization, the build that takes the most stack;
/// `--nocapture` puts the figures of the first two in the log.
fn stack() -> Result<(), String> {
    let args = [
        "test",
        "--locked",
        "--no-fail-fast",
        "--package",
        "labcraft-format",
        "--package",
        "labcraft-check",
        "--package",
        "labcraft-ir",
        "--test",
        "stack",
        "--",
        "--nocapture",
    ];
    let (variable, value) = NOT_OPTIMIZED;
    let what = format!("{variable}={value} cargo {}", args.join(" "));
    eprintln!("$ {what}");
    let status = cargo().args(args).env(variable, value).status().map_err(|error| format!("{what}: {error}"))?;
    if status.success() { Ok(()) } else { Err(format!("{what}: {status}")) }
}

/// Scenario 4, point 3, in release: the crates of the workspace are only lightly optimized in tests
/// (`tests/harness/tests/bounds.rs`).
fn bounds() -> Result<(), String> {
    run(&[
        "test",
        "--locked",
        "--release",
        "--package",
        "labcraft-harness",
        "--test",
        "bounds",
        "--",
        "--ignored",
        "--exact",
        "every_case_stays_within_the_bounds",
        "--nocapture",
    ])
}

/// 60 frames/s with 1,000 nodes and 2,000 wires, by hand (`docs/architecture.md`, 11.6): the function of `bounds` written
/// into `target/frames/`, and the viewer, in release, opened on it with `LABCRAFT_FRAMES`, until its window closes.
fn frames() -> Result<(), String> {
    let folder = root().join("target").join("frames");
    std::fs::create_dir_all(&folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    let file = folder.join(frames_case::FILE);
    std::fs::write(&file, frames_case::nodes_1000_wires_2000()).map_err(|error| format!("{}: {error}", file.display()))?;
    run(&["build", "--locked", "--release", "--package", "labcraft"])?;
    let viewer = root().join("target").join("release").join(format!("labcraft{}", std::env::consts::EXE_SUFFIX));
    eprintln!("$ LABCRAFT_FRAMES=1 {} {}", viewer.display(), folder.display());
    let status = Command::new(&viewer)
        .arg("--")
        .arg(&folder)
        .env("LABCRAFT_FRAMES", "1")
        // A measure, not a use: it asks GitHub for nothing (ide.md 2).
        .env("LABCRAFT_NO_UPDATE_CHECK", "1")
        .status()
        .map_err(|error| format!("{}: {error}", viewer.display()))?;
    if status.success() { Ok(()) } else { Err(format!("{}: {status}", viewer.display())) }
}

/// The figures of the viewer (`docs/visual-notation.md`, 2.1 and 7), on standard output and nothing else, so that CI can
/// add them to its summary: the test writes its table to a file, its own output goes to standard error. With `against`,
/// a table of figures written once by the code of a tag: a figure of stability worse than there fails (scenario 5 of
/// `docs/acceptance-m1.md`, point 2).
fn figures(against: Option<&Path>) -> Result<(), String> {
    let path = root().join("target").join("figures.md");
    let args = [
        "test",
        "--locked",
        "--release",
        "--package",
        "labcraft-harness",
        "--test",
        "figures",
        "--",
        "--ignored",
        "--exact",
        "the_figures_of_the_examples",
    ];
    let what = format!("cargo {}", args.join(" "));
    // A table left by an earlier run is never printed for this one.
    if path.exists() {
        std::fs::remove_file(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    }
    eprintln!("$ {what}");
    let output = cargo().args(args).env("LABCRAFT_FIGURES", &path).stderr(Stdio::inherit()).output().map_err(|error| format!("{what}: {error}"))?;
    eprint!("{}", String::from_utf8_lossy(&output.stdout));
    if !output.status.success() {
        return Err(format!("{what}: {}", output.status));
    }
    let table = std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    print!("{table}");
    let Some(against) = against else { return Ok(()) };
    let file = if against.is_absolute() { against.to_path_buf() } else { root().join(against) };
    let then = std::fs::read_to_string(&file).map_err(|error| format!("{}: {error}", file.display()))?;
    let worse = worse_figures(&stability(&then), &stability(&table));
    eprintln!("figures: {} functions against {}", stability(&then).len(), against.display());
    if worse.is_empty() { Ok(()) } else { Err(format!("figures of stability worse than in {}:\n{}", against.display(), worse.join("\n"))) }
}

/// The figures of stability of a table of `figures`, by function: the nodes that move and those whose column changes,
/// each a mean and a most.
fn stability(table: &str) -> std::collections::BTreeMap<String, [f64; 4]> {
    let mut found = std::collections::BTreeMap::new();
    for line in table.lines().filter(|line| line.starts_with("| `")) {
        let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
        let (Some(name), Some(moved), Some(column)) = (cells.first(), cells.get(5), cells.get(6)) else { continue };
        let pair = |cell: &str| -> Option<(f64, f64)> {
            let (mean, most) = cell.split_once('/')?;
            // A function with no wire probed has `–` for its mean: nothing moves. Anything else reads, or the row does not.
            let mean = match mean.trim() {
                "–" => 0.0,
                mean => mean.parse::<f64>().ok()?,
            };
            Some((mean, most.trim().parse::<f64>().ok()?))
        };
        if let (Some(moved), Some(column)) = (pair(moved), pair(column)) {
            found.insert(name.trim_matches('`').to_owned(), [moved.0, moved.1, column.0, column.1]);
        }
    }
    found
}

/// Each function whose figures of stability are worse now than then; a function that is new has none to be worse than.
fn worse_figures(then: &std::collections::BTreeMap<String, [f64; 4]>, now: &std::collections::BTreeMap<String, [f64; 4]>) -> Vec<String> {
    const NAMES: [&str; 4] = ["moved (mean)", "moved (most)", "column changed (mean)", "column changed (most)"];
    let mut worse = Vec::new();
    for (function, before) in then {
        let Some(after) = now.get(function) else {
            worse.push(format!("  `{function}`: no figure now"));
            continue;
        };
        for ((name, was), is) in NAMES.iter().zip(before).zip(after) {
            if is > was {
                worse.push(format!("  `{function}`: {name} {is} against {was}"));
            }
        }
    }
    worse
}

fn check_layers() -> Result<(), String> {
    let crates = layers::from_metadata(&metadata(false)?)?;
    report("layers", crates.len(), "packages", layers::check(&crates))?;
    let resolved = metadata(true)?;
    let count = resolved["packages"].as_array().map_or(0, Vec::len);
    report("fonts", count, "packages", layers::default_fonts(&resolved)?)
}

fn check_licences() -> Result<(), String> {
    let packages = licences::from_metadata(&metadata(true)?)?;
    report("licences", packages.len(), "packages", licences::check(&packages))
}

/// `fuzz/` is a workspace of its own, which `cargo metadata` at the root does not see. `--locked` also refuses a
/// stale `fuzz/Cargo.lock`.
fn check_fuzz_licences() -> Result<(), String> {
    let mut command = cargo();
    command.args(["metadata", "--format-version", "1", "--locked", "--manifest-path", "fuzz/Cargo.toml"]);
    let packages = licences::from_metadata(&metadata_of(command)?)?;
    report("fuzz-licences", packages.len(), "packages", licences::check(&packages))
}

/// The notices of a release for `target` (`notices.rs`), from the metadata of the workspace filtered for it.
fn write_notices(target: &str, out: &Path) -> Result<(), String> {
    let mut command = cargo();
    command.args(["metadata", "--format-version", "1", "--locked", "--filter-platform", target]);
    let crates = notices::reached(&metadata_of(command)?, notices::roots(target))?;
    let mut with_texts = Vec::new();
    for krate in crates {
        let mut texts = Vec::new();
        for file in notices::files_of(&krate) {
            let bytes = std::fs::read(&file).map_err(|error| format!("{}: {error}", file.display()))?;
            let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            texts.push((name, String::from_utf8_lossy(&bytes).replace("\r\n", "\n")));
        }
        with_texts.push((krate, texts));
    }
    let text = notices::render(target, &with_texts);
    std::fs::write(out, &text).map_err(|error| format!("{}: {error}", out.display()))?;
    let bare = with_texts.iter().filter(|(_, texts)| texts.is_empty()).count();
    println!("notices: {} crates for {target}, {} without a licence file, {} bytes in {}", with_texts.len(), bare, text.len(), out.display());
    Ok(())
}

fn check_libs() -> Result<(), String> {
    let metadata = metadata(false)?;
    let root = metadata["workspace_root"].as_str().ok_or("metadata: no workspace_root")?;
    let packages = libs::from_metadata(&metadata)?;
    let mut violations = libs::check(Path::new(root), &packages);
    violations.extend(libs::embeddings(&libs::sources(Path::new(root))?));
    report("libs", packages.len(), "packages", violations)
}

fn check_codes() -> Result<(), String> {
    let path = root().join("docs").join("cli.md");
    let document = std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let in_code = codes::in_code();
    report("codes", in_code.len(), "codes", codes::check(&codes::from_document(&document)?, &in_code, "docs/cli.md", "the enumeration Code"))?;
    // The codes of each library with native bodies equal the table of its document (`docs/architecture.md`, 10.6).
    for library in codes::LIBRARIES {
        let path = root().join(library.document);
        let document = std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        report(&format!("codes of {}", library.name), library.codes.len(), "codes", library.violations(&document)?)?;
    }
    let path = root().join("docs").join("cli.md");
    let document = std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    report("codes of the simulation file", labcraft_runtime::simulation::CODES.len(), "codes", codes::of_the_simulation_file(&document))
}

fn check_commands() -> Result<(), String> {
    let path = root().join("docs").join("commands.md");
    let document = std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let registered = commands::in_registry();
    report("commands", registered.len(), "commands", commands::check(&commands::from_document(&document)?, &registered))
}

fn check_assets() -> Result<(), String> {
    let root = root();
    let path = root.join("ATTRIBUTION.md");
    let attribution = std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let files = assets::files(&root)?;
    report("assets", files.len(), "assets", assets::check(&root, &files, &attribution))
}

fn wasm() -> Result<(), String> {
    let runner = Command::new(WASM_RUNNER).arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status();
    if runner.is_err() {
        let version = wasm_bindgen_version(&metadata(true)?).unwrap_or("<the version of wasm-bindgen in Cargo.lock>".to_owned());
        return Err(format!("{WASM_RUNNER} is missing; install it with\n  cargo install wasm-bindgen-cli --version {version} --locked"));
    }
    let cargo = cargo_of("wasm");
    let build = [
        "build",
        "--locked",
        "--target",
        WASM_TARGET,
        "--package",
        "labcraft-format",
        "--package",
        "labcraft-check",
        "--package",
        "labcraft-trace",
        "--package",
        "labcraft-ir",
        "--package",
        "labcraft-runtime",
        "--package",
        "labcraft-console",
        "--package",
        "labcraft-file",
        "--package",
        "labcraft-net",
        "--package",
        "labcraft-serial",
        "--package",
        "labcraft-visa",
        "--package",
        "labcraft-results-log",
        "--package",
        "labcraft-diagram",
        "--package",
        "labcraft-edit",
        "--package",
        "labcraft-engine",
        "--package",
        "labcraft-editor",
        "--package",
        "labcraft-panel",
        "--package",
        "labcraft-ide",
        "--package",
        "kit-shell",
        "--package",
        "labcraft-web",
    ];
    run_on(cargo(), &build)?;
    wasm_tests(cargo)
}

/// The tests run here only through an attribute that the harness imports for WASM: without it, the runner
/// finds no test and succeeds. So some test must have passed.
fn wasm_tests(cargo: impl Fn() -> Command) -> Result<(), String> {
    // Each package on its own, so that each must have run some test.
    wasm_tests_of(&cargo, "labcraft-harness")?;
    wasm_tests_of(&cargo, "labcraft-web")
}

/// Without optimization, which takes the most stack: these tests watch that a file nested to the ceiling fits in a worker.
fn wasm_tests_of(cargo: impl Fn() -> Command, package: &str) -> Result<(), String> {
    let args = ["test", "--locked", "--target", WASM_TARGET, "--package", package, "--lib"];
    let (variable, value) = NOT_OPTIMIZED;
    let what = format!("{variable}={value} cargo {}", args.join(" "));
    eprintln!("$ {what}");
    let output = cargo()
        .args(args)
        .env(variable, value)
        .env("NODE_ARGS", WASM_ENGINE_STACK)
        .stderr(Stdio::inherit())
        .output()
        .map_err(|error| format!("{what}: {error}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    print!("{stdout}");
    if !output.status.success() {
        return Err(format!("{what}: {}", output.status));
    }
    match passed_tests(&stdout) {
        0 => Err(format!("{what}: no test ran")),
        _ => Ok(()),
    }
}

/// The tests passed, from the lines `test result: ok. 6 passed; 0 failed; …`.
fn passed_tests(output: &str) -> usize {
    output
        .lines()
        .filter(|line| line.contains("test result:"))
        .filter_map(|line| line.split(" passed").next()?.rsplit(' ').next()?.parse::<usize>().ok())
        .sum()
}

/// The runner must have the same version as the library that the tests link.
fn wasm_bindgen_version(metadata: &Value) -> Option<String> {
    let packages = metadata["packages"].as_array()?;
    let package = packages.iter().find(|package| package["name"] == "wasm-bindgen")?;
    Some(package["version"].as_str()?.to_owned())
}

fn report<V: std::fmt::Display>(check: &str, count: usize, what: &str, violations: Vec<V>) -> Result<(), String> {
    if violations.is_empty() {
        println!("{check}: {count} {what}, no violation");
        return Ok(());
    }
    for violation in &violations {
        eprintln!("{check}: {violation}");
    }
    Err(format!("{check}: {} violation(s)", violations.len()))
}

fn run(args: &[&str]) -> Result<(), String> {
    run_on(cargo(), args)
}

fn run_on(mut cargo: Command, args: &[&str]) -> Result<(), String> {
    let what = format!("cargo {}", args.join(" "));
    eprintln!("$ {what}");
    let status = cargo.args(args).status().map_err(|error| format!("{what}: {error}"))?;
    if status.success() { Ok(()) } else { Err(format!("{what}: {status}")) }
}

/// The `cargo()` of `step`, `test`, `fast` or `wasm`; when it runs without the wrapper, the step says so here, once.
fn cargo_of(step: &str) -> impl Fn() -> Command {
    let (note, cargo) = without_wrapper(step, cfg!(windows), std::env::var_os("RUSTC_WRAPPER"));
    if let Some(note) = note {
        eprintln!("{note}");
    }
    cargo
}

/// Under Windows, the commands of `step` run without the `wrapper` of `RUSTC_WRAPPER` (sccache), and the step says so:
/// cargo alone keeps the hundreds of `--cfg` of `web-sys`, and of `-L` of `labcraft`, under the limit of a command line,
/// and the command that a wrapper starts again goes over it (issue 176).
fn without_wrapper(step: &str, windows: bool, wrapper: Option<OsString>) -> (Option<String>, impl Fn() -> Command) {
    let note = wrapper.filter(|wrapper| windows && !wrapper.is_empty()).map(|wrapper| {
        format!(
            "{step}: RUSTC_WRAPPER is `{}`: this step runs without it, since through a wrapper some command lines go over the limit of Windows",
            wrapper.display()
        )
    });
    let off = note.is_some();
    let cargo = move || {
        let mut command = cargo();
        if off {
            // Empty and not removed: without the variable, cargo takes `build.rustc-wrapper` of a config.toml.
            command.env("RUSTC_WRAPPER", "");
        }
        command
    };
    (note, cargo)
}

fn metadata(with_dependencies: bool) -> Result<Value, String> {
    let mut command = cargo();
    command.args(["metadata", "--format-version", "1", "--locked"]);
    if !with_dependencies {
        command.arg("--no-deps");
    }
    metadata_of(command)
}

fn metadata_of(mut command: Command) -> Result<Value, String> {
    let output = command.output().map_err(|error| format!("cargo metadata: {error}"))?;
    if !output.status.success() {
        return Err(format!("cargo metadata:\n{}", String::from_utf8_lossy(&output.stderr)));
    }
    serde_json::from_slice(&output.stdout).map_err(|error| format!("cargo metadata: {error}"))
}

fn cargo() -> Command {
    let mut command = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    command.current_dir(root());
    command
}

fn root() -> PathBuf {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest.parent().unwrap_or(manifest).to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::passed_tests;

    /// `ci --changed` asks `.github/scripts/code-changed.sh`, which alone holds the rule of what is prose, and reads its
    /// answer: only prose runs the lint of the documents, and code runs the whole gate (issue 458).
    #[test]
    fn only_prose_is_the_answer_of_the_script_of_the_workflow() {
        use super::{Why, changes_code, root};
        let script = root().join(".github/scripts/code-changed.sh");
        match changes_code(&script, &["docs/vision.md".to_owned()]) {
            Ok(prose) => {
                assert!(!prose, "a Markdown document that no Rust string names is prose");
                let code = |file: &str| changes_code(&script, &[file.to_owned()]).map_err(|why| why.to_string());
                assert_eq!(code("crates/ide/src/lib.rs"), Ok(true), "a Rust file is code");
                assert_eq!(code("docs/visual-notation.md"), Ok(true), "a document a test reads is code");
            }
            // No `bash` is the machine, not the branch: the whole gate runs, and there is nothing to ask here.
            Err(Why::NoBash(why)) => eprintln!("no `bash`: the whole gate runs, as the command says ({why})"),
            Err(Why::Unusable(why)) => panic!("`{}` did not answer: {why}", script.display()),
        }
    }

    /// A script that fails, one that gives no answer and one that is not there each mean the whole gate (issue 458).
    #[test]
    fn a_script_that_fails_or_says_nothing_means_the_whole_gate() {
        use super::changes_code;
        let dir = std::env::temp_dir().join(format!("xtask-code-changed-{}", std::process::id()));
        let failing = dir.join("failing.sh");
        let silent = dir.join("silent.sh");
        if std::fs::create_dir_all(&dir).is_err()
            || std::fs::write(&failing, "#!/usr/bin/env bash\necho 'code=false' >> \"$GITHUB_OUTPUT\"\nexit 3\n").is_err()
            || std::fs::write(&silent, "#!/usr/bin/env bash\nexit 0\n").is_err()
        {
            return;
        }
        let files = ["docs/ide.md".to_owned()];
        /// The script, and not the machine, is what the whole gate is for here: a missing `bash` would make this test
        /// pass on a machine that cannot ask the script at all.
        fn unusable(result: Result<bool, super::Why>, what: &str) {
            match result {
                Err(super::Why::Unusable(_)) => {}
                Err(super::Why::NoBash(why)) => panic!("{what}: there is no `bash` here: {why}"),
                Ok(answer) => panic!("{what}: the whole gate should run, not `{answer}`"),
            }
        }
        unusable(changes_code(&failing, &files), "a script that fails");
        unusable(changes_code(&silent, &files), "a script that says nothing");
        unusable(changes_code(&dir.join("missing.sh"), &files), "a script that is not there");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The `bash` of Git for Windows is three levels above what `git --exec-path` names: `…/Git/mingw64/libexec/git-core`
    /// gives `…/Git/bin/bash.exe` (the review of #505).
    #[test]
    fn the_bash_of_git_for_windows_is_three_levels_above_the_exec_path() {
        use super::bash_of_git;
        assert_eq!(bash_of_git("C:/Program Files/Git/mingw64/libexec/git-core"), Some(std::path::PathBuf::from("C:/Program Files/Git/bin/bash.exe")));
        assert_eq!(bash_of_git("git-core"), None, "a path with no `bin` three levels above it");
    }

    /// `ci` takes nothing or `--changed`, and refuses the rest instead of ignoring it: `ci --changed extra` used to run
    /// as if `extra` were not there (the review of #505).
    #[test]
    fn ci_refuses_an_argument_it_does_not_know() {
        use super::ci;
        let unknown = [vec!["--changed".to_owned(), "extra".to_owned()], vec!["--nope".to_owned()], vec!["extra".to_owned()]];
        for flags in unknown {
            assert!(ci(&flags).is_err(), "`ci {}` is refused", flags.join(" "));
        }
    }

    #[test]
    fn the_passed_tests_add_up_over_the_results() {
        let output = "running 6 tests\ntest result: ok. 6 passed; 0 failed; 0 ignored\n\ntest result: ok. 1 passed; 0 failed\n";
        assert_eq!(passed_tests(output), 7);
    }

    #[test]
    fn no_result_or_no_test_is_nothing_passed() {
        assert_eq!(passed_tests("no tests to run!\n"), 0);
        assert_eq!(passed_tests("test result: ok. 0 passed; 0 failed\n"), 0);
    }

    #[test]
    fn colours_do_not_hide_the_count() {
        assert_eq!(passed_tests("test result: \u{1b}[32mok\u{1b}[0m. 6 passed; 0 failed\n"), 6);
    }

    /// Under Windows a step with a wrapper runs its commands with `RUSTC_WRAPPER` empty, and says so; with no wrapper,
    /// or on another host, nothing changes (issue 176).
    #[test]
    fn only_under_windows_a_step_runs_without_the_wrapper() {
        use super::without_wrapper;
        use std::ffi::{OsStr, OsString};
        let said =
            "test: RUSTC_WRAPPER is `sccache`: this step runs without it, since through a wrapper some command lines go over the limit of Windows";
        let states = [(true, Some("sccache"), true), (true, Some(""), false), (true, None, false), (false, Some("sccache"), false)];
        for (windows, wrapper, off) in states {
            let (note, cargo) = without_wrapper("test", windows, wrapper.map(OsString::from));
            assert_eq!(note.as_deref(), off.then_some(said), "windows: {windows}, wrapper: {wrapper:?}");
            let envs = if off { vec![(OsStr::new("RUSTC_WRAPPER"), Some(OsStr::new("")))] } else { Vec::new() };
            assert_eq!(cargo().get_envs().collect::<Vec<_>>(), envs, "windows: {windows}, wrapper: {wrapper:?}");
        }
    }

    /// A wrapper whose path is not Unicode is turned off as any other (issue 176).
    #[cfg(unix)]
    #[test]
    fn a_wrapper_that_is_not_unicode_is_turned_off_too() {
        use std::os::unix::ffi::OsStringExt;
        let (note, _) = super::without_wrapper("wasm", true, Some(super::OsString::from_vec(b"/opt/\xff/sccache".to_vec())));
        assert!(note.is_some_and(|note| note.starts_with("wasm: ") && note.contains("/sccache`")));
    }

    #[test]
    fn a_figure_of_stability_worse_than_then_fails() {
        use super::{stability, worse_figures};
        let a = "| `a` | 3 | 10 × 10 | 100 % | 2 | 1.5 / 2 | 0.5 / 1 |\n";
        let b = "| `b` | 1 | 5 × 5 | 100 % | 0 | – / 0 | – / 0 |\n";
        let then = stability(&format!("| Function | Nodes |\n{a}{b}"));
        assert_eq!(then.get("a"), Some(&[1.5, 2.0, 0.5, 1.0]));
        assert_eq!(then.get("b"), Some(&[0.0, 0.0, 0.0, 0.0]));
        // The same, and a function that is new: nothing worse.
        let same = stability(&format!("{a}{b}| `c` | 9 | 1 × 1 | 1 % | 9 | 9.0 / 9 | 9.0 / 9 |\n"));
        assert_eq!(worse_figures(&then, &same), Vec::<String>::new());
        let worse = stability("| `a` | 3 | 10 × 10 | 100 % | 2 | 1.0 / 3 | 0.5 / 1 |\n");
        assert_eq!(worse_figures(&then, &worse), ["  `a`: moved (most) 3 against 2", "  `b`: no figure now"]);
    }
}
