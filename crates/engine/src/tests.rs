//! The session on a project in memory: each command of 6a, the kept check, the errors an agent fixes its call from, and
//! the last resort. The expected values are written by hand from `docs/commands.md` and the files given.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use labcraft_runtime::native::{Described, LibraryCode, LibraryDiagnostic, LibraryRun, NativeLibrary, Section, Simulation, Start};
use labcraft_types::Limits;
use serde_json::{Value, json};

use crate::view::export::{Export, Format, Png};
use crate::workspace::{Entry, Metadata, Read};
use crate::{Config, Memory, Session, Shipped, Workspace};

const MAIN: &str = "labcraft 1\n\nuse core\n\n/// Doubles a number.\n/// Second line.\nfn double(x: f64) -> (y: f64) {\n    y = core.mul(x, 2)\n}\n";
const VERDICT: &str = "labcraft 1\n\ntype Verdict = enum { Pass, Fail }\n";
const BROKEN: &str = "labcraft 1\n\nfn broken() -> (y: f64) {\n    y = nowhere(1)\n}\n";

/// A library that simulates, as `visa` does, with a key `instrument` that it reads as a resource name.
struct Fake;

impl NativeLibrary for Fake {
    fn name(&self) -> &str {
        "fake"
    }

    fn codes(&self) -> &'static [LibraryCode] {
        &[]
    }

    fn simulates(&self) -> bool {
        true
    }

    fn simulate(&self, section: &Section<'_>) -> Result<Simulation, Vec<LibraryDiagnostic>> {
        match section.value.get_ref() {
            toml::de::DeValue::Table(table) => {
                let resource = table.iter().find(|(key, _)| key.get_ref().as_ref() == "instrument").and_then(|(_, value)| match value.get_ref() {
                    toml::de::DeValue::String(text) => Some(text.to_string()),
                    _ => None,
                });
                match resource {
                    Some(resource) => Ok(Box::new(resource)),
                    None => Err(vec![LibraryDiagnostic {
                        code: "fake:S001",
                        severity: labcraft_types::Severity::Error,
                        message: "no instrument".to_owned(),
                        span: None,
                        fix: None,
                    }]),
                }
            }
            _ => Err(Vec::new()),
        }
    }

    fn describe(&self, simulation: &Simulation) -> Option<Described> {
        let resource = simulation.downcast_ref::<String>()?;
        Some(Described::Map(vec![("resource".to_owned(), Described::Text(resource.clone())), ("latency_ms".to_owned(), Described::Number(0.5))]))
    }

    fn resources(&self, simulation: &Simulation) -> Vec<String> {
        simulation.downcast_ref::<String>().cloned().into_iter().collect()
    }

    fn start_run(&self, _: Start<'_>) -> Box<dyn LibraryRun> {
        unimplemented_run()
    }
}

/// A second library that simulates as `Fake` does, under another name, so that one file can hold two parts.
struct Other;

impl NativeLibrary for Other {
    fn name(&self) -> &str {
        "other"
    }

    fn codes(&self) -> &'static [LibraryCode] {
        &[]
    }

    fn simulates(&self) -> bool {
        true
    }

    fn simulate(&self, section: &Section<'_>) -> Result<Simulation, Vec<LibraryDiagnostic>> {
        Fake.simulate(section)
    }

    fn describe(&self, simulation: &Simulation) -> Option<Described> {
        Fake.describe(simulation)
    }

    fn resources(&self, simulation: &Simulation) -> Vec<String> {
        Fake.resources(simulation)
    }

    fn start_run(&self, _: Start<'_>) -> Box<dyn LibraryRun> {
        unimplemented_run()
    }
}

#[allow(clippy::panic)]
fn unimplemented_run() -> Box<dyn LibraryRun> {
    panic!("no run in these tests")
}

/// The memory, counting the files read, and panicking on the one named.
struct Counting {
    memory: Memory,
    reads: AtomicUsize,
    panic_on: Option<PathBuf>,
}

impl Workspace for Counting {
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        self.memory.canonicalize(path)
    }
    fn absolute(&self, path: &Path) -> io::Result<PathBuf> {
        self.memory.absolute(path)
    }
    fn current(&self) -> Option<PathBuf> {
        self.memory.current()
    }
    fn metadata(&self, path: &Path) -> io::Result<Metadata> {
        self.memory.metadata(path)
    }
    fn link_metadata(&self, path: &Path) -> io::Result<Metadata> {
        self.memory.link_metadata(path)
    }
    fn read_dir(&self, path: &Path, each: &mut dyn FnMut(io::Result<Entry>)) -> io::Result<()> {
        self.memory.read_dir(path, each)
    }
    #[allow(clippy::panic)]
    fn read(&self, path: &Path, max: u64) -> io::Result<Read> {
        if self.panic_on.as_deref() == Some(path) {
            panic!("a bug planted in the test");
        }
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.memory.read(path, max)
    }
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.memory.write(path, bytes)
    }
    fn create_folders(&self, path: &Path) -> io::Result<()> {
        self.memory.create_folders(path)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.memory.rename(from, to)
    }
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        self.memory.remove_file(path)
    }
    fn open(&self, path: &Path, offset: u64) -> io::Result<Box<dyn io::Read + Send>> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.memory.open(path, offset)
    }
    fn create(&self, path: &Path) -> io::Result<Box<dyn io::Write + Send>> {
        self.memory.create(path)
    }
    fn try_lock(&self, path: &Path) -> io::Result<Option<crate::workspace::Held>> {
        self.memory.try_lock(path)
    }
}

fn project() -> Memory {
    let memory = Memory::new();
    memory.put("/p/double.lcf", MAIN);
    memory.put("/p/Verdict.lct", VERDICT);
    memory.put("/p/bench.toml", "[fake]\ninstrument = \"SIM::X\"\n");
    memory.put("/p/Cargo.toml", "[package]\nname = \"x\"\n");
    memory
}

/// The clock of these sessions: still, as `Still`, but a long time after the times of the files of `Memory`, so that a file
/// not written again is not read again to tell an external write (architecture 12.5), and the reads count the checks.
struct Later;

impl crate::Clock for Later {
    fn real_ns(&self) -> u64 {
        0
    }
    fn utc_ns(&self) -> i64 {
        1_000_000_000_000_000
    }
    fn moves(&self) -> bool {
        false
    }
}

fn session_on(ws: Arc<dyn Workspace>) -> Session {
    session_at(ws, "/p")
}

fn session_at(ws: Arc<dyn Workspace>, root: &str) -> Session {
    let config = Config {
        root: PathBuf::from(root),
        lib_paths: Vec::new(),
        limits: Limits::default(),
        shipped: Shipped::default(),
        natives: vec![Arc::new(Fake)],
        clock: Arc::new(Later),
        process: 0,
    };
    Session::new(ws, config, false).unwrap()
}

/// A session whose first command has read each file of the project once, to follow it (architecture 12.5): the reads are
/// counted from there.
fn session() -> (Session, Arc<Counting>) {
    let counting = Arc::new(Counting { memory: project(), reads: AtomicUsize::new(0), panic_on: None });
    let mut session = session_on(counting.clone());
    let _ = session.execute("commands.list", &json!({}));
    counting.reads.store(0, Ordering::SeqCst);
    (session, counting)
}

/// The tab of a function.
fn tab(function: &str) -> crate::view::Opened {
    crate::view::Opened::Function(function.to_owned())
}

fn ok(session: &mut Session, id: &str, params: Value) -> Value {
    match session.execute(id, &params) {
        Ok(value) => value,
        Err(error) => unreachable_error(id, &error.to_json()),
    }
}

#[allow(clippy::panic)]
fn unreachable_error(id: &str, error: &Value) -> Value {
    panic!("{id}: {error}")
}

fn error(session: &mut Session, id: &str, params: Value) -> crate::CommandError {
    session.execute(id, &params).unwrap_err()
}

#[test]
fn library_check_gives_the_report_of_labcraft_cli_check_and_keeps_it() {
    let (mut session, counting) = session();
    let report = ok(&mut session, "library.check", json!({}));
    assert_eq!(report["schema"], "labcraft-check/1");
    assert_eq!(report["status"], "ok", "{report}");
    assert_eq!(report["summary"]["functions"], 1);
    assert_eq!(report["summary"]["types"], 1);
    assert_eq!(counting.reads.load(Ordering::SeqCst), 2, "the two program files");
    assert_eq!(ok(&mut session, "library.check", json!({ "folder": "." })), report);
    // Nothing changed: each file is read once more, to compare it with what the check read, and not again for a check.
    assert_eq!(counting.reads.load(Ordering::SeqCst), 4);
}

/// #138: the manifest of a folder is read as its files are, and a change of it is seen too (`docs/cli.md`, section 3).
#[test]
fn a_manifest_that_appears_or_changes_is_seen_by_the_next_check() {
    let (mut session, counting) = session();
    assert_eq!(ok(&mut session, "library.check", json!({}))["status"], "ok");
    counting.memory.put("/p/labcraft.toml", "nonsense".to_owned());
    let report = ok(&mut session, "library.check", json!({}));
    assert_eq!(report["diagnostics"][0]["code"], "LC0106", "{report}");
    assert_eq!(report["diagnostics"][0]["file"], "labcraft.toml");
    counting.memory.put("/p/labcraft.toml", "name = \"p\"\n".to_owned());
    assert_eq!(ok(&mut session, "library.check", json!({}))["diagnostics"], json!([]));
    // The manifest of a sub-folder, shown as its files are.
    counting.memory.put("/p/sub/b.lcf", MAIN.replace("double", "b"));
    counting.memory.put("/p/sub/labcraft.toml", "name = \"other\"\n".to_owned());
    let report = ok(&mut session, "library.check", json!({}));
    assert_eq!((&report["diagnostics"][0]["code"], &report["diagnostics"][0]["file"]), (&json!("LC0105"), &json!("sub/labcraft.toml")), "{report}");
    counting.memory.put("/p/sub/labcraft.toml", "name = \"sub\"\n".to_owned());
    assert_eq!(ok(&mut session, "library.check", json!({}))["diagnostics"], json!([]));
}

/// `LC0106` for a manifest that the host cannot read: not UTF-8, or over `--max-file-size` (`docs/cli.md`, section 3).
#[test]
fn a_manifest_that_does_not_read_is_lc0106() {
    let memory = project();
    let mut limits = Limits::default();
    limits.max_file_size = 4096;
    let counting = Arc::new(Counting { memory, reads: AtomicUsize::new(0), panic_on: None });
    let config = Config { limits, ..config_on_p() };
    let mut session = Session::new(counting.clone(), config, false).unwrap();
    for bytes in [vec![0xFF, 0xFE, b'x'], vec![b'#'; 4097]] {
        counting.memory.put("/p/labcraft.toml", bytes);
        let report = ok(&mut session, "library.check", json!({}));
        assert_eq!(report["status"], "ok", "a warning: {report}");
        assert_eq!((&report["diagnostics"][0]["code"], &report["diagnostics"][0]["file"]), (&json!("LC0106"), &json!("labcraft.toml")));
    }
}

fn config_on_p() -> Config {
    Config {
        root: PathBuf::from("/p"),
        lib_paths: Vec::new(),
        limits: Limits::default(),
        shipped: Shipped::default(),
        natives: vec![Arc::new(Fake)],
        clock: Arc::new(crate::Still),
        process: 0,
    }
}

#[test]
fn a_file_changed_by_the_client_s_own_tools_is_seen_by_the_next_check() {
    let (mut session, counting) = session();
    ok(&mut session, "library.check", json!({}));
    counting.memory.put("/p/broken.lcf", BROKEN);
    let report = ok(&mut session, "library.check", json!({}));
    assert_eq!(report["status"], "error");
    assert_eq!(report["diagnostics"][0]["file"], "broken.lcf");
    counting.memory.put("/p/broken.lcf", MAIN.replace("double", "broken"));
    assert_eq!(ok(&mut session, "library.check", json!({}))["status"], "ok", "a change of content is a change of stamp");
}

#[test]
fn the_check_of_a_folder_under_the_root_is_kept_too() {
    let (mut session, counting) = session();
    counting.memory.put("/p/sub/b.lcf", MAIN.replace("double", "b"));
    // A file that appears is read once to be followed, an external write (architecture 12.5): counted from there.
    let _ = session.execute("commands.list", &json!({}));
    counting.reads.store(0, Ordering::SeqCst);
    let report = ok(&mut session, "library.check", json!({ "folder": "sub" }));
    assert_eq!(report["summary"]["functions"], 1);
    assert_eq!(counting.reads.load(Ordering::SeqCst), 1);
    assert_eq!(ok(&mut session, "library.check", json!({ "folder": "sub" })), report);
    assert_eq!(counting.reads.load(Ordering::SeqCst), 2, "read once more to compare, and not checked again");
}

/// The case the clock of a file system cannot tell: a file rewritten with the same size, at the same time.
#[test]
fn a_rewrite_of_the_same_size_at_the_same_time_is_seen() {
    let (mut session, counting) = session();
    let good = MAIN.replace("double", "same");
    let bad = good.replace("core.mul(x, 2)", "core.mux(x, 2)");
    assert_eq!(good.len(), bad.len());
    counting.memory.put("/p/same.lcf", good.clone());
    assert_eq!(ok(&mut session, "library.check", json!({}))["status"], "ok");
    counting.memory.put_keeping_time("/p/same.lcf", bad.clone());
    assert_eq!(ok(&mut session, "library.check", json!({}))["status"], "error", "seen by its content");
    ok(&mut session, "file.write", json!({ "path": "same.lcf", "text": good, "check": false }));
    counting.memory.put_keeping_time("/p/same.lcf", bad);
    assert_eq!(ok(&mut session, "library.check", json!({}))["status"], "error");
}

#[test]
fn a_library_under_lib_path_that_appears_or_changes_is_seen() {
    let memory = project();
    memory.put("/p/uses.lcf", "labcraft 1\n\nuse helpers\n\nfn uses(x: f64) -> (y: f64) {\n    y = helpers.twice(x)\n}\n");
    let counting = Arc::new(Counting { memory, reads: AtomicUsize::new(0), panic_on: None });
    let config = Config {
        root: PathBuf::from("/p"),
        lib_paths: vec![PathBuf::from("/libs")],
        limits: Limits::default(),
        shipped: Shipped::default(),
        natives: vec![Arc::new(Fake)],
        clock: Arc::new(crate::Still),
        process: 0,
    };
    let mut session = Session::new(counting.clone(), config, false).unwrap();
    let missing = ok(&mut session, "library.check", json!({}));
    assert_eq!(missing["status"], "error", "neither `/libs` nor `helpers` exist");
    counting.memory.put("/libs/helpers/twice.lcf", MAIN.replace("double", "twice"));
    assert_eq!(ok(&mut session, "library.check", json!({}))["status"], "ok");
    // A dependency is read for what it declares: a signature that `uses` cannot call, of the same size and time.
    let twice = MAIN.replace("double", "twice");
    counting.memory.put_keeping_time("/libs/helpers/twice.lcf", twice.replace("(x: f64)", "(x: str)"));
    assert_eq!(twice.len(), twice.replace("(x: f64)", "(x: str)").len());
    assert_eq!(ok(&mut session, "library.check", json!({}))["status"], "error");
    // Its manifest is read too (#138), and a change of it is seen.
    counting.memory.put("/libs/helpers/twice.lcf", twice);
    assert_eq!(ok(&mut session, "library.check", json!({}))["status"], "ok");
    counting.memory.put("/libs/helpers/labcraft.toml", "name = \"other\"\n".to_owned());
    let report = ok(&mut session, "library.check", json!({}));
    assert_eq!((&report["status"], &report["diagnostics"][0]["code"]), (&json!("error"), &json!("LC0105")), "{report}");
    counting.memory.put("/libs/helpers/labcraft.toml", "name = \"helpers\"\n".to_owned());
    assert_eq!(ok(&mut session, "library.check", json!({}))["status"], "ok");
}

#[test]
fn warnings_count_under_deny_warnings_and_a_folder_must_exist() {
    let (mut session, _) = session();
    let missing = error(&mut session, "library.check", json!({ "folder": "nowhere" }));
    assert_eq!((missing.code, missing.parameter.as_deref()), ("path.not_found", Some("folder")));
    let outside = error(&mut session, "library.check", json!({ "folder": "../q" }));
    assert_eq!(outside.code, "path.outside_project");
}

#[test]
fn file_write_writes_lf_and_returns_the_check_of_the_root() {
    let (mut session, counting) = session();
    let report = ok(&mut session, "file.write", json!({ "path": "lib/broken.lcf", "text": BROKEN.replace('\n', "\r\n") }));
    assert_eq!(report["schema"], "labcraft-check/1");
    assert_eq!(report["status"], "error");
    assert_eq!(report["diagnostics"][0]["file"], "lib/broken.lcf");
    assert_eq!(counting.memory.get("/p/lib/broken.lcf").unwrap(), BROKEN.as_bytes(), "CR LF became LF, and nothing else changed");
    let written = ok(&mut session, "file.write", json!({ "path": "lib/broken.lcf", "text": MAIN.replace("double", "broken"), "check": false }));
    assert_eq!(written, json!({ "written": "lib/broken.lcf" }));
}

#[test]
fn file_write_refuses_what_commands_never_reach() {
    let (mut session, _) = session();
    let cases = [
        (json!({ "path": "../out.lcf", "text": MAIN }), "path.outside_project"),
        (json!({ "path": ".git/x.lcf", "text": MAIN }), "path.outside_project"),
        (json!({ "path": "notes.txt", "text": "x" }), "path.invalid"),
        (json!({ "path": "nul.lcf", "text": MAIN }), "path.invalid"),
        (json!({ "path": "DOUBLE.lcf", "text": MAIN }), "path.invalid"),
        (json!({ "path": "<labcraft>/visa/open.lcf", "text": MAIN }), "path.outside_project"),
        (json!({ "path": "labcraft.toml", "text": "" }), "path.outside_project"),
        (json!({ "path": "Cargo.toml", "text": "[fake]\ninstrument = \"SIM::Y\"\n" }), "file.not_simulation"),
        (json!({ "path": "new.toml", "text": "[package]\n" }), "file.not_simulation"),
        (json!({ "path": "new.toml", "text": "[fake\n" }), "file.not_simulation"),
        (json!({ "path": "a.lcf", "text": "x".repeat(4 << 20 | 1) }), "file.too_large"),
    ];
    for (params, code) in cases {
        assert_eq!(error(&mut session, "file.write", params.clone()).code, code, "{params}");
    }
    let why = error(&mut session, "file.write", json!({ "path": "new.toml", "text": "[package]\n" }));
    assert!(why.message.contains("`package` names no library that simulates (fake)"), "{}", why.message);
    assert_eq!(why.parameter.as_deref(), Some("text"));
    ok(&mut session, "file.write", json!({ "path": "new.toml", "text": "", "check": false }));
}

#[test]
fn file_read_reads_from_a_line_and_says_how_many() {
    let (mut session, _) = session();
    let read = ok(&mut session, "file.read", json!({ "path": "double.lcf", "from": 5, "lines": 2 }));
    assert_eq!(
        read,
        json!({ "file": "double.lcf", "text": "/// Doubles a number.\n/// Second line.\n", "from": 5, "lines": 2, "lines_total": 9, "truncated": false })
    );
    let past = ok(&mut session, "file.read", json!({ "path": "double.lcf", "from": 20 }));
    assert_eq!((past["text"].as_str(), past["lines"].as_u64()), (Some(""), Some(0)));
    assert_eq!(error(&mut session, "file.read", json!({ "path": "Cargo.toml" })).code, "file.not_simulation");
    assert_eq!(error(&mut session, "file.read", json!({ "path": "gone.lcf" })).code, "path.not_found");
    assert_eq!(ok(&mut session, "file.read", json!({ "path": "bench.toml" }))["lines"], 2);
}

#[test]
fn file_read_cuts_at_the_end_of_a_line_past_one_mebibyte() {
    let memory = project();
    let line = format!("// {}\n", "x".repeat(1000));
    memory.put("/p/long.lcf", line.repeat(2000));
    let mut session = session_on(Arc::new(memory));
    let read = ok(&mut session, "file.read", json!({ "path": "long.lcf" }));
    // A line is 1,005 bytes as JSON writes it (its line feed takes two): 1,043 of them are 1,048,215 bytes, within 1,048,576, and
    // 1,044 would be 1,049,220.
    assert_eq!((read["lines"].as_u64(), read["truncated"].as_bool()), (Some(1043), Some(true)));
    let next = ok(&mut session, "file.read", json!({ "path": "long.lcf", "from": 1044 }));
    assert_eq!((next["lines"].as_u64(), next["truncated"].as_bool()), (Some(957), Some(false)));
}

/// The cases of the review of 6a: a text whose JSON is six times its size, and documentation of 100 kB a line.
#[test]
fn results_stay_within_their_bounds_as_json_writes_them() {
    let memory = project();
    memory.put("/p/controls.lcf", "\u{1}".repeat(2_000_000));
    for index in 0..60 {
        let name = format!("f{index}");
        memory.put(format!("/p/{name}.lcf"), format!("labcraft 1\n\n/// {}\nfn {name}() -> (y: f64) {{\n    y = 1.0\n}}\n", "d".repeat(100_000)));
    }
    let mut session = session_on(Arc::new(memory));
    let read = ok(&mut session, "file.read", json!({ "path": "controls.lcf" }));
    let text = serde_json::to_string(&read["text"]).unwrap();
    assert!(text.len() <= (1 << 20) + 2, "{}", text.len());
    assert_eq!(read["truncated"], true);
    let listed = ok(&mut session, "functions.list", json!({ "filter": "f" }));
    let size = serde_json::to_string(&listed).unwrap().len();
    assert!(size < 1 << 20, "{size}");
    let doc = listed["entries"].as_array().unwrap().iter().find(|entry| entry["name"] == "f7").unwrap()["doc"].as_str().unwrap().chars().count();
    assert!(doc <= 1001, "{doc}");
}

#[test]
fn file_rename_changes_a_case_alone_and_refuses_to_replace_a_file() {
    let (mut session, counting) = session();
    ok(&mut session, "file.write", json!({ "path": "Gain.lcf", "text": MAIN.replace("double", "gain"), "check": false }));
    let report = ok(&mut session, "file.rename", json!({ "from": "Gain.lcf", "to": "gain.lcf" }));
    assert_eq!(report["status"], "ok", "{report}");
    assert!(counting.memory.get("/p/gain.lcf").is_some() && counting.memory.get("/p/Gain.lcf").is_none());
    assert_eq!(error(&mut session, "file.rename", json!({ "from": "gain.lcf", "to": "double.lcf" })).code, "path.invalid");
    assert_eq!(error(&mut session, "file.rename", json!({ "from": "gain.lcf", "to": "gain.toml" })).code, "path.invalid");
    assert_eq!(error(&mut session, "file.rename", json!({ "from": "Cargo.toml", "to": "c.toml" })).code, "file.not_simulation");
    ok(&mut session, "file.rename", json!({ "from": "gain.lcf", "to": "sub/gain.lcf/." }));
    assert!(counting.memory.get("/p/sub/gain.lcf").is_some(), "`.` and a final `/` name no file");
}

#[test]
fn file_delete_deletes_then_checks() {
    let (mut session, counting) = session();
    let report = ok(&mut session, "file.delete", json!({ "path": "Verdict.lct" }));
    assert_eq!(report["summary"]["types"], 0);
    assert!(counting.memory.get("/p/Verdict.lct").is_none());
    assert_eq!(error(&mut session, "file.delete", json!({ "path": "Cargo.toml" })).code, "file.not_simulation");
    assert!(counting.memory.get("/p/Cargo.toml").is_some());
}

#[test]
fn file_format_gives_the_report_of_labcraft_cli_fmt() {
    let (mut session, counting) = session();
    counting.memory.put("/p/loose.lcf", "labcraft 1\nfn loose() -> (y: f64) {\n  y = 1.0\n}\n");
    let checked = ok(&mut session, "file.format", json!({ "path": ".", "check_only": true }));
    assert_eq!(checked["schema"], "labcraft-fmt/1");
    assert_eq!(checked["status"], "error", "{checked}");
    assert_eq!(checked["diagnostics"][0]["code"], "LC6001");
    assert_eq!(checked["diagnostics"][0]["file"], "loose.lcf");
    let formatted = ok(&mut session, "file.format", json!({ "path": "loose.lcf" }));
    assert_eq!(formatted["summary"]["changed"], 1, "{formatted}");
    assert_eq!(counting.memory.get("/p/loose.lcf").unwrap(), b"labcraft 1\n\nfn loose() -> (y: f64) {\n    y = 1.0\n}\n");
}

#[test]
fn an_unknown_command_or_parameter_names_the_nearest() {
    let (mut session, _) = session();
    let unknown = error(&mut session, "library.chek", json!({}));
    assert_eq!((unknown.code, unknown.expected.as_slice()), ("command.unknown", ["library.check".to_owned()].as_slice()));
    let parameter = error(&mut session, "library.check", json!({ "deny_warning": true }));
    assert_eq!((parameter.code, parameter.parameter.as_deref()), ("params.unknown", Some("deny_warning")));
    assert!(parameter.message.contains("did you mean `deny_warnings`"));
}

#[test]
fn a_planned_command_is_listed_greyed_with_its_reason_and_refused() {
    let (mut session, _) = session();
    // A command of a later step says why it is not enabled. None is planned now: one made for the test.
    let planned = crate::registry::Command { planned: Some("M1 step 8"), ..crate::registry::command("settings.get").unwrap().clone() };
    assert_eq!(session.not_enabled(&planned).as_deref(), Some("it is planned, and comes with M1 step 8"));
    let listed = ok(&mut session, "commands.list", json!({ "filter": "run." }));
    let commands = listed["commands"].as_array().unwrap();
    let of = |id: &str| commands.iter().find(|command| command["id"] == id).unwrap();
    assert_eq!((of("run.start")["enabled"].as_bool(), of("run.start")["long"].as_bool()), (Some(true), Some(true)));
    assert_eq!(of("run.set_element")["enabled"], true, "in real time (step 8)");
    let described = ok(&mut session, "commands.describe", json!({ "id": "file.write" }));
    assert_eq!(described["enabled"], true);
    assert_eq!(described["effects"], json!(["files"]));
    assert_eq!(described["params"]["required"], json!(["path", "text"]));
    assert_eq!(error(&mut session, "commands.describe", json!({ "id": "file.wrte" })).code, "command.unknown");
}

#[test]
fn a_panic_in_a_command_is_internal_and_the_session_goes_on() {
    let counting = Arc::new(Counting { memory: project(), reads: AtomicUsize::new(0), panic_on: Some(PathBuf::from("/p/double.lcf")) });
    let mut session = session_on(counting.clone());
    let internal = error(&mut session, "file.read", json!({ "path": "double.lcf" }));
    assert_eq!(internal.code, "internal");
    assert!(internal.message.contains("`file.read`"), "{}", internal.message);
    assert_eq!(ok(&mut session, "file.read", json!({ "path": "Verdict.lct" }))["lines"], 3, "the session goes on");
}

#[test]
fn project_describe_lists_libraries_files_simulations_and_the_summary() {
    let (mut session, counting) = session();
    counting.memory.put("/p/sub/b.lcf", MAIN.replace("double", "b"));
    let described = ok(&mut session, "project.describe", json!({}));
    assert_eq!(described["root"], "p");
    assert_eq!(
        described["libraries"],
        json!([
            { "library": "", "folder": ".", "files": [{ "file": "Verdict.lct", "declares": { "type": "Verdict" } }, { "file": "double.lcf", "declares": { "function": "double" } }] },
            { "library": "sub", "folder": "sub", "files": [{ "file": "sub/b.lcf", "declares": { "function": "b" } }] },
        ])
    );
    assert_eq!(
        described["simulations"],
        json!([{ "file": "bench.toml", "resources": ["SIM::X"], "valid": true }]),
        "Cargo.toml is no simulation file"
    );
    assert_eq!(described["summary"]["functions"], 2);
    assert_eq!(described["truncated"], false);
}

/// A file that a run refuses, because a library refused its part, defines no resource for that run:
/// `project.describe` lists it with none, whatever the other parts define.
#[test]
fn project_describe_lists_no_resource_for_a_file_that_is_not_valid() {
    let counting = Arc::new(Counting { memory: project(), reads: AtomicUsize::new(0), panic_on: None });
    counting.memory.put("/p/refused.toml", "[fake]\ninstrument = \"SIM::A\"\n\n[other]\nkey = 1\n");
    counting.memory.put("/p/both.toml", "[fake]\ninstrument = \"SIM::C\"\n\n[other]\ninstrument = \"SIM::D\"\n");
    let config = Config {
        root: PathBuf::from("/p"),
        lib_paths: Vec::new(),
        limits: Limits::default(),
        shipped: Shipped::default(),
        natives: vec![Arc::new(Fake), Arc::new(Other)],
        clock: Arc::new(Later),
        process: 0,
    };
    let mut session = Session::new(counting, config, false).unwrap();
    let described = ok(&mut session, "project.describe", json!({}));
    let simulations = described["simulations"].as_array().cloned().unwrap_or_default();
    let listed = |file: &str| simulations.iter().find(|listed| listed["file"] == file).cloned().unwrap_or_default();
    assert_eq!(listed("refused.toml"), json!({ "file": "refused.toml", "resources": [], "valid": false }));
    assert_eq!(listed("both.toml"), json!({ "file": "both.toml", "resources": ["SIM::C", "SIM::D"], "valid": true }));
}

#[test]
fn simulation_describe_gives_each_part_or_its_diagnostics() {
    let (mut session, counting) = session();
    let described = ok(&mut session, "simulation.describe", json!({ "path": "bench.toml" }));
    assert_eq!(
        described,
        json!({ "file": "bench.toml", "parts": [{ "library": "fake", "description": { "resource": "SIM::X", "latency_ms": 0.5 } }] })
    );
    counting.memory.put("/p/bad.toml", "[fake]\nother = 1\n");
    let bad = ok(&mut session, "simulation.describe", json!({ "path": "bad.toml" }));
    assert_eq!(bad["diagnostics"][0]["code"], "fake:S001");
    assert_eq!(error(&mut session, "simulation.describe", json!({ "path": "Cargo.toml" })).code, "file.not_simulation");
    assert_eq!(error(&mut session, "simulation.describe", json!({ "path": "double.lcf" })).code, "path.invalid");
}

#[test]
fn functions_list_gives_primitives_then_the_project_as_signatures() {
    let (mut session, _) = session();
    let listed = ok(&mut session, "functions.list", json!({ "filter": "double" }));
    assert_eq!(
        listed["entries"],
        json!([{
            "name": "double",
            "library": "",
            "kind": "function",
            "file": "double.lcf",
            "signature": "fn double(x: f64) -> (y: f64)",
            "inputs": [{ "name": "x", "type": "f64", "fit": { "number": "f64" }, "required": true }],
            "outputs": [{ "name": "y", "type": "f64", "fit": { "number": "f64" } }],
            "doc": "Doubles a number."
        }])
    );
    let documented = ok(&mut session, "functions.list", json!({ "filter": "double", "docs": true }));
    assert_eq!(documented["entries"][0]["doc"], "Doubles a number.\nSecond line.");
    let get = ok(&mut session, "functions.list", json!({ "library": "array", "filter": "get" }));
    assert_eq!(get["entries"][0]["signature"], "fn array.get<T>(array: [T], index: i32, err: error = none) -> (item: T, err: error)");
    assert_eq!(get["entries"][0]["categories"], json!(["array.index_out_of_range"]));
    // The categories of `bytes`, from spec appendix A.2: `slice`, `read_…` and the `from_…` of an integer fail with
    // `bytes.out_of_range`, `to_string` with `bytes.invalid_text`.
    for (name, category) in
        [("slice", "bytes.out_of_range"), ("read_f32", "bytes.out_of_range"), ("from_i16", "bytes.out_of_range"), ("to_string", "bytes.invalid_text")]
    {
        let listed = ok(&mut session, "functions.list", json!({ "library": "bytes", "filter": format!("bytes.{name}") }));
        assert_eq!(listed["entries"][0]["categories"], json!([category]), "{name}");
    }
    let types = ok(&mut session, "functions.list", json!({ "filter": "Verdict" }));
    assert_eq!(types["entries"][0]["signature"], "type Verdict = enum { Pass, Fail }");
}

#[test]
fn functions_list_gives_the_documentation_of_primitives() {
    let (mut session, _) = session();
    let ge = ok(&mut session, "functions.list", json!({ "filter": "core.ge" }));
    assert_eq!(ge["entries"][0]["doc"], "Whether `a` is above or equal to `b`.");

    let format_short = ok(&mut session, "functions.list", json!({ "filter": "string.format" }));
    assert_eq!(
        format_short["entries"][0]["doc"],
        "The template with each field `{name}` replaced by the value of its input (spec 5.4); an input per field,"
    );
    let format_full = ok(&mut session, "functions.list", json!({ "filter": "string.format", "docs": true }));
    assert_eq!(
        format_full["entries"][0]["doc"],
        "The template with each field `{name}` replaced by the value of its input (spec 5.4); an input per field,\nwhich no signature writes."
    );

    let all = ok(&mut session, "functions.list", json!({ "docs": true }));
    let entries = all["entries"].as_array().unwrap();
    for entry in entries {
        if let Some(doc) = entry["doc"].as_str() {
            assert!(!doc.contains("The block of a primitive"), "{entry}");
        }
    }
    for &(library, name, _) in labcraft_check::primitive_blocks::FILES {
        let full = format!("{}.{name}", library.as_str());
        let entry = entries.iter().find(|entry| entry["name"] == full).unwrap_or_else(|| panic!("{full}: missing"));
        assert!(entry["doc"].as_str().is_some_and(|doc| !doc.is_empty()), "{full}: missing doc");
    }
}

/// A function of a library of the project with a `terminals` section and an icon, for `functions.block`.
const CELL: &str = "labcraft 1\n\nuse core\n\nfn cell(x: f64, gain: f64 = 1) -> (y: f64) {\n    y = core.mul(x, gain)\n}\n\nterminals {\n    top 3\n    left 3\n}\n\nicon 32 {\n    path \"M4 4l24 24\" width 2\n}\n";

/// A terminal of a block: its caption, whether it is an input, where it is in units from the corner of the block.
type Terminal = (String, bool, i64, i64);

/// What `functions.block` gives for `name`, in `double.lcf`, read as the IDE reads it; none for `null`.
fn call_block(session: &mut Session, name: &str) -> Option<labcraft_diagram::CallBlock> {
    let answer = ok(session, "functions.block", json!({ "name": name, "file": "double.lcf" }));
    match &answer["block"] {
        Value::Null => None,
        // It decodes, or the test fails: nothing swallows an error here.
        block => Some(serde_json::from_value(block.clone()).unwrap()),
    }
}

/// The size of the node of a drawing in units, and each terminal of it by its caption, in units from its corner.
fn node_of(drawing: &labcraft_diagram::Drawing) -> ((i64, i64), Vec<Terminal>) {
    let placed = &drawing.placed[0];
    let ports = drawing
        .ports
        .iter()
        .filter(|port| port.placed == Some(0) && !port.order)
        .map(|port| (port.caption.clone(), port.input, (port.x - placed.x) / 100, (port.y - placed.y) / 100))
        .collect();
    ((placed.width / 100, placed.height / 100), ports)
}

/// The pills dashed in `select.stroke` among `shapes`, in hundredths: `(x, y, width, height)`.
fn holes_of<'s>(shapes: impl IntoIterator<Item = &'s labcraft_diagram::Shape>) -> Vec<(i64, i64, i64, i64)> {
    shapes
        .into_iter()
        .filter_map(|shape| match shape {
            labcraft_diagram::Shape::Rect { x, y, width, height, paint, .. } if paint.dashed && paint.stroke_token() == Some("select.stroke") => {
                Some((*x, *y, *width, *height))
            }
            _ => None,
        })
        .collect()
}

/// `functions.block` draws one call alone as the canvas draws it once added. The expected values are worked out from the
/// documents, not read from the output: spec 11.2 and visual notation 3.2 make a compact block (N + 1) × 8 wide for `top N`
/// and as high for `left N`, its terminals on places 8 apart from its corner, `middle` the middle place of a side, `last`
/// its last one, and a terminal that no line names on the first free place of its default side, inputs left and outputs
/// right.
#[test]
fn functions_block_draws_one_call_alone_as_the_canvas_draws_it() {
    let (mut session, counting) = session();
    counting.memory.put("/p/lab/cell.lcf", CELL);
    // No folder open: the command says so.
    assert_eq!(error(&mut session, "functions.block", json!({ "name": "core.add", "file": "double.lcf" })).code, "params.invalid");
    ok(&mut session, "view.open", json!({ "folder": "." }));
    assert_eq!(error(&mut session, "functions.block", json!({ "name": "core.add", "file": "nowhere.lcf" })).code, "params.invalid");
    // `core.add` (libs/core/add.lcf): `top 1`, `left 3`, `a` on place 1, `b` on the last, `result` in the middle; 16 × 32.
    let add = call_block(&mut session, "core.add").unwrap();
    let (size, ports) = node_of(&add.drawing);
    assert_eq!(size, (16, 32));
    assert_eq!(ports, [("a".to_owned(), true, 0, 8), ("b".to_owned(), true, 0, 24), ("result".to_owned(), false, 16, 16)]);
    // Each parameter by its terminal, in the order of the signature, not by its caption.
    let caption = |port: Option<usize>| port.and_then(|port| add.drawing.ports.get(port)).map(|port| port.caption.clone());
    assert_eq!(add.inputs.iter().map(|&port| caption(port)).collect::<Vec<_>>(), [Some("a".to_owned()), Some("b".to_owned())]);
    assert_eq!(add.outputs.len(), 1);
    // `lab.cell`: `top 3`, `left 3`, 32 × 32; `x` then `gain` on the first places of the left side, `y` on the first of the
    // right.
    let cell = call_block(&mut session, "lab.cell").unwrap();
    let (size, ports) = node_of(&cell.drawing);
    assert_eq!(size, (32, 32));
    assert_eq!(ports, [("x".to_owned(), true, 0, 8), ("gain".to_owned(), true, 0, 16), ("y".to_owned(), false, 32, 8)]);
    assert_eq!(cell.drawing.icons.len(), 1, "its icon");
    // The view of a node follows the setting that shows every node in standard view: 112 wide at least (notation 10,
    // `standard.width`).
    ok(&mut session, "view.set_standard_view", json!({ "on": true }));
    let (size, _) = node_of(&call_block(&mut session, "core.add").unwrap().drawing);
    assert!(size.0 >= 112, "{size:?}");
    ok(&mut session, "view.set_standard_view", json!({ "on": false }));
    // A type, or a name that is not there, gives no block.
    for name in ["Verdict", "core.nowhere", "nowhere"] {
        assert!(call_block(&mut session, name).is_none(), "{name}");
    }
    assert_eq!(error(&mut session, "functions.block", json!({ "file": "double.lcf" })).code, "params.missing");
}

/// `functions.block` with `names` (commands.md 6.1): for each name, once however often it is given, the drawing of its
/// call alone, the `drawing` that `name` gives alone, `null` for one that gives none; `name` and `names` together are
/// `params.invalid`, more than 256 names too, and `names` that is no array of strings.
#[test]
fn functions_block_with_names_gives_the_drawing_of_each_once() {
    let (mut session, counting) = session();
    counting.memory.put("/p/lab/cell.lcf", CELL);
    ok(&mut session, "view.open", json!({ "folder": "." }));
    let names = ["core.add", "Verdict", "lab.cell", "string.format", "core.add"];
    let answer = ok(&mut session, "functions.block", json!({ "names": names, "file": "double.lcf" }));
    let drawings = answer["drawings"].as_object().unwrap().clone();
    let mut keys: Vec<&str> = drawings.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["Verdict", "core.add", "lab.cell", "string.format"], "each name once");
    for (name, drawing) in &drawings {
        let alone = ok(&mut session, "functions.block", json!({ "name": name, "file": "double.lcf" }));
        let expected = if alone["block"].is_null() { Value::Null } else { alone["block"]["drawing"].clone() };
        assert_eq!(*drawing, expected, "{name}");
    }
    assert!(drawings["Verdict"].is_null(), "a type gives no block");
    let both = json!({ "name": "core.add", "names": ["core.add"], "file": "double.lcf" });
    assert_eq!(error(&mut session, "functions.block", both).code, "params.invalid");
    let many = vec!["core.add"; 257];
    assert_eq!(error(&mut session, "functions.block", json!({ "names": many, "file": "double.lcf" })).code, "params.invalid");
    let most = vec!["core.add"; 256];
    assert_eq!(ok(&mut session, "functions.block", json!({ "names": most, "file": "double.lcf" }))["drawings"].as_object().unwrap().len(), 1);
    for wrong in [json!("core.add"), json!([1]), json!([null])] {
        assert_eq!(error(&mut session, "functions.block", json!({ "names": wrong, "file": "double.lcf" })).code, "params.invalid", "{wrong}");
    }
    assert_eq!(ok(&mut session, "functions.block", json!({ "names": [], "file": "double.lcf" }))["drawings"], json!({}));
}

/// A name alone is a function of the library of `file`, as in its text, and has the block that a file of the project draws for
/// `meas.to_volts`; one that the library does not have is of the project.
#[test]
fn functions_block_reads_a_name_alone_in_the_library_of_its_file() {
    let (mut session, counting) = session();
    counting.memory.put("/p/meas/to_volts.lcf", "labcraft 1\n\nfn to_volts(raw: f64) -> (volts: f64) {\n    volts = raw\n}\n");
    ok(&mut session, "view.open", json!({ "folder": "." }));
    let mut block = |name: &str, file: &str, outside: bool| {
        ok(&mut session, "functions.block", json!({ "names": [name], "file": file, "outside": outside }))["drawings"][name].clone()
    };
    let outside = block("to_volts", "meas/to_volts.lcf", true);
    let mut drawn = |name: &str, file: &str| block(name, file, false);
    let own = drawn("to_volts", "meas/to_volts.lcf");
    assert!(own.is_object(), "{own}");
    let of_the_project = drawn("meas.to_volts", "double.lcf");
    assert_eq!(own["placed"][0]["callee"], json!("meas/to_volts.lcf"));
    // The band is for the others: `outside` draws the block that they see.
    assert!(outside == of_the_project && own != of_the_project, "{outside}");
    // The palette lists those of the project over a function of `meas` too.
    assert_eq!(drawn("double", "meas/to_volts.lcf")["placed"], drawn("double", "double.lcf")["placed"]);
}

/// Over a wire, the required inputs that the insertion leaves unwired are holes, placed as the block places a constant
/// of that input (notation 2.5, 3.2): left of a left input, its right end one step of the grid (8) before the dot of the
/// terminal (6 across, `node.terminal`), 3 + 8 = 11 left of the terminal, 12 high (2.7), centred on it; above a terminal
/// of the top side, its bottom 8 above the edge. The input that takes the wire is no hole, an optional
/// one neither, and the template of `string.format`, which `node.add` writes empty, is none either. Two pills that would
/// overlap step outward, as two constants do.
#[test]
fn functions_block_draws_the_holes_an_insertion_leaves_where_a_constant_would_sit() {
    let (mut session, counting) = session();
    let three = "labcraft 1\n\nfn three(a: f64, b: f64, c: f64, d: f64 = 1) -> (y: f64) {\n    y = a\n}\n";
    let top = "labcraft 1\n\nfn up(a: f64, b: f64) -> (y: f64) {\n    y = a\n}\n\nterminals {\n    top 3\n    top 2 b\n}\n";
    counting.memory.put("/p/three.lcf", three);
    counting.memory.put("/p/up.lcf", top);
    ok(&mut session, "view.open", json!({ "folder": "." }));
    let block = call_block(&mut session, "three").unwrap();
    let shapes = |drawing: &labcraft_diagram::Drawing| drawing.groups.iter().flat_map(|group| &group.shapes).cloned().collect::<Vec<_>>();
    assert!(holes_of(&shapes(&block.drawing)).is_empty(), "no hole on the empty canvas");
    // Into `a`: `b` and `c` are holes, `d` has its default; the holes apart from the drawing.
    let into = block.into[0].as_ref().unwrap();
    assert!(holes_of(&shapes(&into.drawing)).is_empty(), "the holes are apart");
    let terminal = |port: Option<usize>| port.and_then(|port| into.drawing.ports.get(port)).map(|port| (port.x, port.y)).unwrap();
    let mut holes = holes_of(&into.holes);
    holes.sort_by_key(|hole| hole.1);
    assert_eq!(holes.len(), 2, "{holes:?}");
    // `b`, 11 left of its terminal, centred on it; `c`, on the next place, 8 lower, would overlap it (12 high): it steps
    // outward, its right end one step of the grid (8) left of the start of the pill of `b` (notation 3.2, "their pills
    // step outward").
    let ((bx, by), (_, cy)) = (terminal(block.inputs[1]), terminal(block.inputs[2]));
    assert_eq!((holes[0].0 + holes[0].2, holes[0].1 + holes[0].3 / 2, holes[0].3), (bx - 1100, by, 1200), "the hole of `b`");
    assert_eq!((holes[1].0 + holes[1].2, holes[1].1 + holes[1].3 / 2, holes[1].3), (holes[0].0 - 800, cy, 1200), "the hole of `c`");
    // Into `b`: `a` and `c`.
    assert_eq!(holes_of(&block.into[1].as_ref().unwrap().holes).len(), 2);
    // A terminal of the top side: its hole above it.
    let up = call_block(&mut session, "up").unwrap();
    let into = up.into[0].as_ref().unwrap();
    let edge = into.drawing.placed[0].y;
    let holes = holes_of(&into.holes);
    assert_eq!(holes.len(), 1, "{holes:?}");
    assert_eq!(holes[0].1 + holes[0].3, edge - 800, "its bottom 8 above the edge");
    // `string.format`: its template takes no wire and is no hole; its values are variadic.
    let format = call_block(&mut session, "string.format").unwrap();
    assert!(format.into.iter().all(Option::is_none), "no input of `string.format` takes a wire into it");
    assert!(holes_of(&shapes(&format.drawing)).is_empty());
}

/// A library that the project does not use yet, shipped with LabCraft, is found as `node.add` finds it, which adds its
/// `use`: its call is drawn, with the band of its library.
#[test]
fn functions_block_finds_a_shipped_library_that_the_folder_does_not_use_yet() {
    let memory = project();
    let shipped = Shipped::new(vec![crate::ShippedLibrary {
        name: "tool",
        manifest: "name = \"tool\"\n",
        files: vec![crate::ShippedFile { name: "f.lcf", bytes: b"labcraft 1\n\nfn f(x: f64) -> (y: f64) {\n    y = x\n}\n" }],
        simulations: Vec::new(),
    }]);
    let config = Config {
        root: PathBuf::from("/p"),
        lib_paths: Vec::new(),
        limits: Limits::default(),
        shipped,
        natives: Vec::new(),
        clock: Arc::new(Later),
        process: 0,
    };
    let mut session = Session::new(Arc::new(memory), config, false).unwrap();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    let block = call_block(&mut session, "tool.f").unwrap();
    let (_, ports) = node_of(&block.drawing);
    assert_eq!(ports.iter().map(|port| port.0.as_str()).collect::<Vec<_>>(), ["x", "y"]);
    let band = block
        .drawing
        .groups
        .iter()
        .flat_map(|group| &group.shapes)
        .any(|shape| matches!(shape, labcraft_diagram::Shape::Text { runs, .. } if runs.iter().any(|run| run.text == "tool")));
    assert!(band, "the band of its library");
}

/// A session on [`project`] with one shipped library, `tool`, that the folder does not use: `f`, whose body calls
/// `g` and `tool.sub.h` of its sub-library, `g`, an `extern`, and the type `Unit` (#697).
fn session_with_tool() -> Session {
    const F: &[u8] = b"labcraft 1\n\nuse tool.sub\n\nfn f(x: f64) -> (y: f64) {\n    z = g(x)\n    y = tool.sub.h(z)\n}\n";
    const H: &[u8] = b"labcraft 1\n\nfn h(x: f64) -> (y: f64) {\n    y = x\n}\n";
    const G: &[u8] = b"labcraft 1\n\nextern rust(crate: \"tool\", function: \"g\")\nfn g(x: f64) -> (y: f64)\n";
    let shipped = Shipped::new(vec![
        crate::ShippedLibrary {
            name: "tool",
            manifest: "name = \"tool\"\n",
            files: vec![
                crate::ShippedFile { name: "f.lcf", bytes: F },
                crate::ShippedFile { name: "g.lcf", bytes: G },
                crate::ShippedFile { name: "Unit.lct", bytes: b"labcraft 1\n\ntype Unit = struct { x: f64 }\n" },
            ],
            simulations: Vec::new(),
        },
        crate::ShippedLibrary {
            name: "tool.sub",
            manifest: "name = \"tool.sub\"\n",
            files: vec![crate::ShippedFile { name: "h.lcf", bytes: H }],
            simulations: Vec::new(),
        },
    ]);
    let config = Config {
        root: PathBuf::from("/p"),
        lib_paths: Vec::new(),
        limits: Limits::default(),
        shipped,
        natives: Vec::new(),
        clock: Arc::new(Later),
        process: 0,
    };
    Session::new(Arc::new(project()), config, false).unwrap()
}

/// #697: each entry of `functions.list` gives its file as reports show it, `<labcraft>/…` for a shipped library, and a
/// primitive none (commands.md 6.1).
#[test]
fn functions_list_gives_the_file_of_each_entry() {
    let mut session = session_with_tool();
    let listed = ok(&mut session, "functions.list", json!({}));
    let file_of = |name: &str| {
        let entries = listed["entries"].as_array().unwrap();
        entries.iter().find(|entry| entry["name"] == name).map(|entry| entry["file"].clone()).unwrap_or_else(|| unreachable_error(name, &listed))
    };
    assert_eq!(file_of("tool.f"), json!("<labcraft>/tool/f.lcf"));
    assert_eq!(file_of("tool.Unit"), json!("<labcraft>/tool/Unit.lct"));
    assert_eq!(file_of("double"), json!("double.lcf"));
    assert_eq!(file_of("Verdict"), json!("Verdict.lct"));
    assert_eq!(file_of("core.add"), Value::Null, "a primitive has no file");
}

/// A node of a function of a shipped library is copied, though nothing there is edited: the `use` that it needs comes with
/// it, and its last argument, wired from outside, is left out (9.1). Worked out by hand from commands.md 6.7.
#[test]
fn a_node_of_a_shipped_library_is_copied_and_not_deleted() {
    let mut session = session_with_tool();
    let params = |node: &str| json!({ "file": "<labcraft>/tool/f.lcf", "nodes": [node] });
    let copied = ok(&mut session, "fragment.copy", params("y"));
    let fragment = "labcraft 1\n\nuse tool.sub\n\nfn clipboard() -> () {\n    y = tool.sub.h()\n}\n\nlayout {\n    node y at (0, 0)\n}\n";
    assert_eq!(copied, json!({ "text": fragment }));
    // What the library declares is named bare in its files, and by the library elsewhere.
    let copied = ok(&mut session, "fragment.copy", params("z"));
    let fragment = "labcraft 1\n\nuse tool\n\nfn clipboard() -> () {\n    z = tool.g()\n}\n\nlayout {\n    node z at (0, 0)\n}\n";
    assert_eq!(copied, json!({ "text": fragment }));
    assert_eq!(session.execute("node.delete", &params("y")).unwrap_err().code, "path.outside_project");
    let missing = json!({ "file": "<labcraft>/tool/none.lcf", "nodes": ["y"] });
    assert_eq!(session.execute("fragment.copy", &missing).unwrap_err().code, "path.not_found");
}

/// A node of a function of a shipped library is selected in the window that shows it, as its canvas and `Inspector` read it
/// (ide.md 4); a name that it does not have is refused, as in a file of the project.
#[test]
fn a_node_of_a_shipped_function_is_selected() {
    let mut session = session_with_tool();
    session.with_window();
    ok(&mut session, "view.show_function", json!({ "function": "tool.f" }));
    assert_eq!(ok(&mut session, "view.select", json!({ "function": "tool.f", "nodes": ["y"] })), json!({ "selected": 1 }));
    assert_eq!(session.view().main.selection.nodes, ["y"]);
    let refused = session.execute("view.select", &json!({ "function": "tool.f", "nodes": ["none"] })).unwrap_err();
    assert_eq!(refused.parameter.as_deref(), Some("nodes"), "{refused:?}");
}

/// #697: a function or a type of a shipped library that the folder does not use opens in its tab, the function drawn from
/// its file, read only: a command that edits it is refused, and it stays when the folder is read again.
#[test]
fn a_function_of_a_shipped_library_opens_in_its_tab_read_only() {
    let mut session = session_with_tool();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    assert!(session.view().shipped.is_empty(), "no shipped library is checked before one is asked for");
    let entry = ok(&mut session, "view.show_function", json!({ "function": "tool.f" }));
    assert_eq!(
        (entry["function"].as_str(), entry["file"].as_str(), entry["drawn"].as_bool()),
        (Some("tool.f"), Some("<labcraft>/tool/f.lcf"), Some(true))
    );
    let view = session.view();
    assert_eq!(view.main.function.as_deref(), Some("tool.f"));
    assert!(view.main.drawing.is_some() && !view.main.kept);
    assert!(view.opened.contains(&tab("tool.f")));
    let shipped: Vec<(&str, &str)> = view.shipped.iter().map(|listed| (listed.function.as_str(), listed.file.as_str())).collect();
    // Its own files, not those of its sub-library, which it uses.
    assert_eq!(shipped, [("tool.f", "<labcraft>/tool/f.lcf"), ("tool.g", "<labcraft>/tool/g.lcf")]);
    assert!(view.shipped[1].external, "`g` is an extern");
    assert_eq!(view.shipped_types.iter().map(|listed| listed.file.as_str()).collect::<Vec<_>>(), ["<labcraft>/tool/Unit.lct"]);
    // The same by its file, and its type in its tab.
    let entry = ok(&mut session, "view.show_file", json!({ "file": "<labcraft>/tool/g.lcf" }));
    assert_eq!(entry["function"], "tool.g");
    let typed = ok(&mut session, "view.show_file", json!({ "file": "<labcraft>/tool/Unit.lct" }));
    assert_eq!(typed, json!({ "type": "tool.Unit", "file": "<labcraft>/tool/Unit.lct" }));
    // Its sub-library, once, when asked for.
    let entry = ok(&mut session, "view.show_function", json!({ "function": "tool.sub.h" }));
    assert_eq!((entry["file"].as_str(), entry["drawn"].as_bool()), (Some("<labcraft>/tool/sub/h.lcf"), Some(true)));
    let shipped: Vec<String> = session.view().shipped.iter().map(|listed| listed.function.clone()).collect();
    assert_eq!(shipped, ["tool.f", "tool.g", "tool.sub.h"]);
    // Read only: a shipped library is never written (commands.md 9.2).
    let refused = error(&mut session, "node.add", json!({ "file": "<labcraft>/tool/f.lcf", "call": "core.add" }));
    assert_eq!(refused.code, "path.outside_project");
    // No run starts at it: no operator window.
    assert_eq!(error(&mut session, "view.operator_window", json!({ "function": "tool.f" })).code, "params.invalid");
    // A file of the folder written: its tabs stay.
    ok(&mut session, "file.write", json!({ "path": "double.lcf", "text": DOUBLE_BROKEN }));
    ok(&mut session, "view.show_function", json!({ "function": "tool.f" }));
    let view = session.view();
    assert!(view.opened.contains(&tab("tool.f")) && view.opened.contains(&crate::view::Opened::Type("<labcraft>/tool/Unit.lct".to_owned())));
    assert!(view.main.drawing.is_some() && !view.main.kept);
    // A name that is no function of the folder nor of a shipped library is still unknown.
    assert_eq!(error(&mut session, "view.show_function", json!({ "function": "tool.h" })).code, "params.invalid");
    assert_eq!(error(&mut session, "view.show_file", json!({ "file": "<labcraft>/tool/h.lcf" })).code, "params.invalid");
}

/// #697: a function of a shipped library that does not resolve shows its error, as a function of the folder does, and
/// the folder's counts stay its own. `x` is defined twice, `LC2012`, which keeps it from being drawn (cli.md 7.1).
#[test]
fn a_shipped_function_that_does_not_resolve_says_why_and_leaves_the_folder_clean() {
    let shipped = Shipped::new(vec![crate::ShippedLibrary {
        name: "broken",
        manifest: "name = \"broken\"\n",
        files: vec![crate::ShippedFile { name: "f.lcf", bytes: b"labcraft 1\n\nfn f(x: f64) -> (y: f64) {\n    y = x\n    x = 1.0\n}\n" }],
        simulations: Vec::new(),
    }]);
    let config = Config {
        root: PathBuf::from("/p"),
        lib_paths: Vec::new(),
        limits: Limits::default(),
        shipped,
        natives: Vec::new(),
        clock: Arc::new(Later),
        process: 0,
    };
    let mut session = Session::new(Arc::new(project()), config, false).unwrap();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    let errors = session.view().errors;
    let entry = ok(&mut session, "view.show_function", json!({ "function": "broken.f" }));
    assert_eq!((entry["drawn"].as_bool(), &entry["codes"]), (Some(false), &json!(["LC2012"])), "{entry}");
    let view = session.view();
    assert_eq!((view.shipped[0].drawable, view.shipped[0].errors), (false, 1));
    assert_eq!(view.errors, errors, "the folder's counts stay its own");
}

/// The inputs and outputs of each entry, as commands.md 6.1 writes them. Each expected value is read by hand from the
/// signature: of the primitive in spec appendix A, or of the file written here.
#[test]
fn functions_list_gives_the_inputs_and_outputs_of_each_entry() {
    let (mut session, _) = session();
    let types = "labcraft 1\n\ntype Volts = f64[mV]\n";
    let probe = "labcraft 1\n\ntype Probe = struct { gain: Volts, names: [string] }\n";
    let reading = "labcraft 1\n\ntype Reading = enum { Value(f64[V]), Missing }\n";
    let join = "labcraft 1\n\nfn join(parts: string..., gap: f64[V] = 0 V) -> (level: Volts) {\n    level = gap\n}\n";
    let pick = "labcraft 1\n\nfn pick<N: Number>(a: N) -> (b: N) {\n    b = a\n}\n";
    for (path, text) in [("Volts.lct", types), ("Probe.lct", probe), ("Reading.lct", reading), ("join.lcf", join), ("pick.lcf", pick)] {
        ok(&mut session, "file.write", json!({ "path": path, "text": text, "check": false }));
    }
    let entry = |session: &mut Session, name: &str| {
        let listed = ok(session, "functions.list", json!({ "filter": name }));
        listed["entries"].as_array().unwrap().iter().find(|entry| entry["name"] == name).cloned().unwrap()
    };
    let mul = entry(&mut session, "core.mul");
    assert_eq!(mul["inputs"][0], json!({ "name": "a", "type": "A", "fit": { "variable": "A", "bound": "Number" }, "required": true }));
    assert_eq!(mul["outputs"], json!([{ "name": "result", "type": "A·B", "fit": { "numbers": ["A", "B"] } }]));
    let with_unit = entry(&mut session, "core.with_unit");
    assert_eq!(with_unit["inputs"][1], json!({ "name": "unit", "type": "kind unit", "required": true, "literal": true }));
    let format = entry(&mut session, "string.format");
    assert_eq!(format["inputs"], json!([{ "name": "template", "type": "string", "required": true, "literal": true }]));
    let concat = entry(&mut session, "string.concat");
    assert_eq!(concat["inputs"], json!([{ "name": "parts", "type": "string", "fit": { "base": "string" }, "variadic": true }]));
    let get = entry(&mut session, "array.get");
    assert_eq!(get["inputs"][0], json!({ "name": "array", "type": "[T]", "fit": { "array": { "variable": "T" } }, "required": true }));
    assert_eq!(get["inputs"][2], json!({ "name": "err", "type": "error", "fit": { "base": "error" } }));
    // The project's own: a parameter with a default after a variadic one is wired by name only (R-11), and an alias is
    // followed to what it names.
    let join = entry(&mut session, "join");
    assert_eq!(
        join["inputs"],
        json!([
            { "name": "parts", "type": "string", "fit": { "base": "string" }, "variadic": true },
            { "name": "gap", "type": "f64[V]", "fit": { "number": "f64", "unit": "V" }, "named_only": true }
        ])
    );
    assert_eq!(join["outputs"][0], json!({ "name": "level", "type": "Volts", "fit": { "number": "f64", "unit": "mV" } }));
    let pick = entry(&mut session, "pick");
    assert_eq!(pick["inputs"][0], json!({ "name": "a", "type": "N", "fit": { "variable": "N", "bound": "Number" }, "required": true }));
    assert_eq!(entry(&mut session, "Volts")["is"], json!({ "type": "f64[mV]", "fit": { "number": "f64", "unit": "mV" } }));
    let probe = entry(&mut session, "Probe");
    assert_eq!(
        probe["fields"],
        json!([
            { "name": "gain", "type": "Volts", "fit": { "number": "f64", "unit": "mV" } },
            { "name": "names", "type": "[string]", "fit": { "shape": "[string]" } }
        ])
    );
    assert_eq!(
        entry(&mut session, "Reading")["variants"],
        json!([{ "name": "Value", "values": [{ "type": "f64[V]", "fit": { "number": "f64", "unit": "V" } }] }, { "name": "Missing" }])
    );
    assert!(entry(&mut session, "Verdict").get("inputs").is_none());
}

/// A type of a library names its own types by the library, whatever the root names so: `c: cell` in `lab` is the
/// `f64[V]` of `lab.cell`, not the `string` of the root's `cell`.
#[test]
fn functions_list_reads_a_type_of_a_library_in_its_library() {
    let (mut session, _) = session();
    for (path, text) in [
        ("cell.lct", "labcraft 1\n\ntype cell = string\n"),
        ("lab/cell.lct", "labcraft 1\n\ntype cell = f64[V]\n"),
        ("lab/probe.lct", "labcraft 1\n\ntype probe = struct { c: cell }\n"),
    ] {
        ok(&mut session, "file.write", json!({ "path": path, "text": text, "check": false }));
    }
    let listed = ok(&mut session, "functions.list", json!({ "filter": "probe" }));
    let probe = listed["entries"].as_array().unwrap().iter().find(|entry| entry["name"] == "lab.probe").cloned().unwrap();
    assert_eq!(probe["signature"], "type lab.probe = struct { c: cell }");
    assert_eq!(probe["fields"], json!([{ "name": "c", "type": "lab.cell", "fit": { "number": "f64", "unit": "V" } }]));
}

/// An alias of a long type named by many fields is not copied into each past the budget of an entry
/// (`functions::MAX_TYPED`): the rest is left out, and the entry says `truncated`. An array of a type variable in more than
/// 16 arrays is a `shape`, as a whole.
#[test]
fn functions_list_bounds_the_typed_parts_of_an_entry() {
    let (mut session, _) = session();
    let long = format!("labcraft 1\n\ntype Long = fn({}f64[V]) -> (f64)\n", "f64[V], ".repeat(120));
    let fields: Vec<String> = (0..100).map(|index| format!("a{index}: Long")).collect();
    let wide = format!("labcraft 1\n\ntype Wide = struct {{ {} }}\n", fields.join(", "));
    let deep = format!("labcraft 1\n\nfn deep<T>(a: {}T{}) -> (n: i32) {{\n    n = 0\n}}\n", "[".repeat(20), "]".repeat(20));
    for (path, text) in [("Long.lct", long.as_str()), ("Wide.lct", wide.as_str()), ("deep.lcf", deep.as_str())] {
        ok(&mut session, "file.write", json!({ "path": path, "text": text, "check": false }));
    }
    let listed = ok(&mut session, "functions.list", json!({ "filter": "Wide" }));
    let entry = listed["entries"].as_array().unwrap().iter().find(|entry| entry["name"] == "Wide").cloned().unwrap();
    assert_eq!(entry["truncated"], true);
    let kept = entry["fields"].as_array().unwrap();
    assert!(!kept.is_empty() && kept.len() < 100, "{}", kept.len());
    assert!(kept.iter().all(|field| field["fit"]["shape"].as_str().is_some_and(|shape| shape.starts_with("fn(f64[V], "))));
    assert!(serde_json::to_string(&entry).unwrap().len() < 2 * crate::functions::MAX_TYPED);
    let listed = ok(&mut session, "functions.list", json!({ "filter": "deep" }));
    let deep = listed["entries"].as_array().unwrap().iter().find(|entry| entry["name"] == "deep").cloned().unwrap();
    assert_eq!(deep["inputs"][0]["fit"], json!({ "shape": format!("{}T{}", "[".repeat(20), "]".repeat(20)), "variables": ["T"] }));
}

/// A `shape` names the type variables that it writes (commands.md 6.1): those of the channels, from appendix A.5.
#[test]
fn functions_list_names_the_type_variables_of_a_shape() {
    let (mut session, _) = session();
    let mut fit = |name: &str, slots: &str| {
        let listed = ok(&mut session, "functions.list", json!({ "filter": name }));
        let entry = listed["entries"].as_array().unwrap().iter().find(|entry| entry["name"] == name).cloned().unwrap();
        entry[slots][0]["fit"].clone()
    };
    assert_eq!(fit("queue.close", "inputs"), json!({ "shape": "queue<T>", "variables": ["T"] }));
    assert_eq!(fit("queue.new", "outputs"), json!({ "shape": "queue<T>", "variables": ["T"] }));
    assert_eq!(fit("notifier.send", "inputs"), json!({ "shape": "notifier<T>", "variables": ["T"] }));
}

/// Every declaration of appendix A, sections A.1 and A.2, is the signature that `functions.list` gives of its primitive,
/// once its lines are joined and its comments taken off. A block that does not start with `fn` holds no signature.
#[test]
fn the_signature_of_each_primitive_is_that_of_appendix_a() {
    let spec = include_str!("../../../docs/language-spec-v0.md");
    let (_, after) = spec.split_once("## Appendix A. Library signatures").unwrap();
    let (section, _) = after.split_once("### A.3").unwrap();
    let written: Vec<String> = labcraft_check::primitives::PRIMITIVES.iter().map(crate::functions::primitive_signature).collect();
    let mut found = 0;
    for block in section.split("```text").skip(1) {
        let (block, _) = block.split_once("```").unwrap();
        // The blocks of the primitives (A.1, M1) hold `terminals` and `outline` sections, not signatures.
        if !block.trim_start().starts_with("fn ") {
            continue;
        }
        let joined: String = block.lines().map(|line| line.split("//").next().unwrap().trim()).collect::<Vec<_>>().join(" ");
        for declaration in joined.split("fn ").filter(|text| !text.trim().is_empty()) {
            let declaration = format!("fn {}", declaration.split_whitespace().collect::<Vec<_>>().join(" ")).replace("( ", "(");
            assert!(written.contains(&declaration), "appendix A: `{declaration}` is not what functions.list writes");
            found += 1;
        }
    }
    assert!(found >= 40, "{found}");
}

// The viewer and `diagram.svg` (`docs/commands.md`, 6.5; decisions of the owner, 2026-11-11). The expected values come
// from the files of `project()`: one function, `double`, drawable; `Verdict.lct` is a type and gets no entry.

const DOUBLE_BROKEN: &str = "labcraft 1\n\nfn double(x: f64) -> (y: f64) {\n    y = x\n    x = 1.0\n}\n";

#[test]
fn diagram_svg_gives_the_svg_of_each_function_in_image_and_writes_nothing() {
    let (mut session, counting) = session();
    let before = counting.memory.get("/p/double.lcf");
    let report = ok(&mut session, "diagram.svg", json!({ "folder": "." }));
    assert_eq!((report["schema"].as_str(), report["status"].as_str()), (Some("labcraft-diagram/1"), Some("ok")), "{report}");
    assert_eq!(report["summary"], json!({ "functions": 1, "drawn": 1, "not_drawn": 0 }));
    let entry = &report["diagrams"][0];
    assert_eq!((entry["function"].as_str(), entry["file"].as_str(), entry["drawn"].as_bool()), (Some("double"), Some("double.lcf"), Some(true)));
    // No file is written: the SVG is in `image`, and `svg`, the path of a file written, is absent.
    assert!(entry.get("svg").is_none(), "{entry}");
    let image = entry["image"].as_str().unwrap();
    assert!(image.starts_with("<svg"), "{image}");
    // Both themes by default: the dark one under `prefers-color-scheme` (`docs/cli.md`, 7.2); `light` alone has none.
    assert!(image.contains("prefers-color-scheme: dark"));
    let light = ok(&mut session, "diagram.svg", json!({ "folder": ".", "theme": "light" }));
    assert!(!light["diagrams"][0]["image"].as_str().unwrap().contains("prefers-color-scheme"));
    assert_eq!(counting.memory.get("/p/double.lcf"), before);
    assert!(counting.memory.get("/p/double.svg").is_none());
}

#[test]
fn diagram_svg_names_an_unknown_function_and_refuses_a_folder_out_of_reach() {
    let (mut session, _) = session();
    let report = ok(&mut session, "diagram.svg", json!({ "folder": ".", "functions": ["doubel"] }));
    assert_eq!(report["status"], "error");
    assert_eq!(report["diagrams"], json!([{ "function": "doubel", "drawn": false, "codes": ["LC7001"] }]));
    let diagnostic = &report["check"]["diagnostics"][0];
    assert_eq!(diagnostic["code"], "LC7001");
    // `doubel` is two edits from `double`, within a third of 6.
    assert_eq!(diagnostic["fixes"][0]["title"], "did you mean `double`?");
    assert_eq!(error(&mut session, "diagram.svg", json!({ "folder": "nowhere" })).code, "path.not_found");
    assert_eq!(error(&mut session, "diagram.svg", json!({ "folder": "../q" })).code, "path.outside_project");
    assert_eq!(error(&mut session, "diagram.svg", json!({})).code, "params.missing");
    // An empty name between two dots is no name, wrong usage on the command line (cli.md 7).
    let empty = error(&mut session, "diagram.svg", json!({ "folder": ".", "functions": ["a..b"] }));
    assert_eq!((empty.code, empty.parameter.as_deref()), ("params.invalid", Some("functions")));
}

/// `trace` and `max_trace_size` of `diagram.svg` (commands.md 6.5, cli.md 7.3 and 7.4), reached through the registry as an
/// agent reaches them. By hand: `double` gives `x * 2`, so 5.0 for 2.5; the trace holds `call`, `ran` and `end`.
#[test]
fn diagram_svg_draws_the_values_of_a_run_of_the_project() {
    let (mut session, counting) = session();
    let report = ok(&mut session, "run.start", json!({ "function": "double", "args": { "x": 2.5 } }));
    assert_eq!(report["status"], "ok", "{report}");
    let file = ".labcraft/runs/double.trace.jsonl";
    let written = counting.memory.get("/p/.labcraft/runs/double.trace.jsonl").unwrap();
    let drawn = ok(&mut session, "diagram.svg", json!({ "folder": ".", "functions": ["double"], "trace": file }));
    assert_eq!(drawn["status"], "ok", "{drawn}");
    assert_eq!(drawn["trace"], json!({ "file": file, "events": 3, "status": "ok", "cut": false, "stale": [], "ignored": 0 }));
    let image = drawn["diagrams"][0]["image"].as_str().unwrap();
    assert!(image.contains("<g data-value=\"y\"><title>5.0</title>"), "{image}");
    assert!(image.contains("<g data-value=\"x\"><title>2.5</title>"), "{image}");
    // Read up to the middle of the second line: the first line whole, no value, `LC7103` (cli.md 7.4).
    let header = written.iter().position(|byte| *byte == b'\n').unwrap() as u64 + 1;
    let short = ok(&mut session, "diagram.svg", json!({ "folder": ".", "functions": ["double"], "trace": file, "max_trace_size": header + 10 }));
    let codes: Vec<&str> = short["check"]["diagnostics"].as_array().unwrap().iter().filter_map(|d| d["code"].as_str()).collect();
    assert_eq!(codes, ["LC7103"], "{short}");
    assert_eq!((&short["trace"]["events"], &short["trace"]["cut"]), (&json!(0), &json!(true)), "{short}");
    assert!(!short["diagrams"][0]["image"].as_str().unwrap().contains("data-value=\"y\""));
    // One function, exactly: given twice, it is one, as on the command line (cli.md 7); two are wrong usage.
    let twice = ok(&mut session, "diagram.svg", json!({ "folder": ".", "functions": ["double", "double"], "trace": file }));
    assert_eq!(twice["summary"]["functions"], 1, "{twice}");
    assert!(twice["diagrams"][0]["image"].as_str().unwrap().contains("<g data-value=\"y\"><title>5.0</title>"));
    counting.memory.put("/p/half.lcf", MAIN.replace("double", "half"));
    let none = error(&mut session, "diagram.svg", json!({ "folder": ".", "trace": file }));
    assert_eq!((none.code, none.parameter.as_deref()), ("params.invalid", Some("trace")));
    let two = error(&mut session, "diagram.svg", json!({ "folder": ".", "functions": ["double", "half"], "trace": file }));
    assert_eq!((two.code, two.parameter.as_deref()), ("params.invalid", Some("trace")));
    // A trace of the project.
    for outside in ["../t.jsonl", "<labcraft>/visa/t.jsonl"] {
        let refused = error(&mut session, "diagram.svg", json!({ "folder": ".", "functions": ["double"], "trace": outside }));
        assert_eq!((refused.code, refused.parameter.as_deref()), ("path.outside_project", Some("trace")), "{outside}");
    }
    let number = error(&mut session, "diagram.svg", json!({ "folder": ".", "trace": 1 }));
    assert_eq!((number.code, number.parameter.as_deref()), ("params.invalid", Some("trace")));
    // A size from 1 to 4 GiB, 512 MiB by default (cli.md 7.4).
    for size in [0_u64, (4 << 30) + 1] {
        let wrong = error(&mut session, "diagram.svg", json!({ "folder": ".", "functions": ["double"], "trace": file, "max_trace_size": size }));
        assert_eq!((wrong.code, wrong.parameter.as_deref()), ("params.invalid", Some("max_trace_size")), "{size}");
    }
    let most = ok(&mut session, "diagram.svg", json!({ "folder": ".", "functions": ["double"], "trace": file, "max_trace_size": 4_u64 << 30 }));
    assert_eq!(most["trace"]["events"], 3, "{most}");
    let schema =
        crate::registry::command("diagram.svg").unwrap().params.properties.iter().find(|(name, _)| *name == "max_trace_size").unwrap().1.clone();
    assert_eq!((&schema["default"], &schema["maximum"]), (&json!(536_870_912_u64), &json!(4_294_967_296_u64)));
}

/// The tags of an SVG after its style, each without its colours and without the hash that names an icon.
fn shapes_of(svg: &str) -> Vec<&str> {
    let (_, body) = svg.split_once("</style>").unwrap();
    body.split('<').map(|tag| tag.split(" style=").next().unwrap().split("icon-").next().unwrap()).collect()
}

/// `diagram.export` (commands.md 6.5): every arm of a function whose arms are in tabs on the canvas, in one theme with its colours
/// as values, and as the settings of the reader draw it.
#[test]
fn diagram_export_writes_the_whole_function_as_the_reader_has_set_the_canvas() {
    let (mut session, counting) = session();
    counting.memory.put(
        "/p/pick.lcf",
        "labcraft 1\n\nfn pick(n: i64) -> (y: f64) {\n    y = match n {\n        0 => yield 11.0\n        _ => yield 22.0\n    }\n}\n",
    );
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_function", json!({ "function": "pick" }));
    assert!(!session.view().main.drawing.as_ref().unwrap().arms.is_empty(), "its arms are in tabs on the canvas");
    let export = |session: &mut Session, params: Value| {
        let path = params["path"].as_str().unwrap().to_owned();
        assert_eq!(ok(session, "diagram.export", params), json!({ "written": path }));
        String::from_utf8(counting.memory.get(format!("/p/{path}")).unwrap()).unwrap()
    };
    let light = export(&mut session, json!({ "function": "pick", "path": "doc/pick.svg" }));
    let dark = export(&mut session, json!({ "function": "pick", "path": "dark.svg", "theme": "dark" }));
    assert_eq!(shapes_of(&light), shapes_of(&dark));
    assert_ne!(light, dark);
    for svg in [&light, &dark] {
        assert!(svg.contains(">11.0<") && svg.contains(">22.0<"), "both arms: {svg}");
        assert!(!svg.contains("var(") && !svg.contains("@media"), "{svg}");
    }
    // The shapes are those of `diagram.svg`, in one ink with the colours by type off.
    let drawn = |session: &mut Session, one_ink: bool| {
        let report = ok(session, "diagram.svg", json!({ "folder": ".", "functions": ["pick"], "theme": "light", "one_ink": one_ink }));
        report["diagrams"][0]["image"].as_str().unwrap().to_owned()
    };
    let coloured = drawn(&mut session, false);
    assert_eq!(shapes_of(&light), shapes_of(&coloured));
    ok(&mut session, "settings.set", json!({ "key": "appearance.color_by_type", "value": false }));
    let plain = export(&mut session, json!({ "function": "pick", "path": "doc/pick.svg" }));
    let one_ink = drawn(&mut session, true);
    assert_eq!(shapes_of(&plain), shapes_of(&one_ink));
    // `diagram.svg` reads no setting: its colours are those of before (notation 4.3, `type.number` for `n` and `y`).
    assert_eq!(drawn(&mut session, false), coloured);
    assert!(coloured.contains("var(--type-number)") && !one_ink.contains("--type-"), "{coloured}\n{one_ink}");
    // The function need not be the one shown, and the standard view counts.
    let compact = export(&mut session, json!({ "function": "double", "path": "double.svg" }));
    ok(&mut session, "view.set_standard_view", json!({ "on": true }));
    let standard = export(&mut session, json!({ "function": "double", "path": "double.svg" }));
    assert_ne!(shapes_of(&compact), shapes_of(&standard));
}

/// `diagram.export` with `arms: tabs` (commands.md 6.5): the arm that the window shows, the one that the run took or the one
/// picked, and a structure unfolded there has both; the first arm of a function that no window has shown.
#[test]
fn diagram_export_in_tabs_has_the_arms_that_the_window_shows() {
    let (mut session, counting) = session();
    let pick = |name: &str| {
        format!(
            "labcraft 1\n\nuse core\n\nfn {name}(n: i32, x: f64) -> (y: f64) {{\n    y = match n {{\n        0 => {{\n            a = core.neg(x)\n            yield a\n        }}\n        _ => {{\n            b = core.abs(x)\n            yield b\n        }}\n    }}\n}}\n"
        )
    };
    counting.memory.put("/p/pick.lcf", pick("pick"));
    counting.memory.put("/p/other.lcf", pick("other"));
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_function", json!({ "function": "pick" }));
    let export = |session: &mut Session, params: Value| {
        let mut all = json!({ "function": "pick", "path": "picture.svg", "arms": "tabs" });
        all.as_object_mut().unwrap().extend(params.as_object().unwrap().clone());
        ok(session, "diagram.export", all);
        let svg = String::from_utf8(counting.memory.get("/p/picture.svg").unwrap()).unwrap();
        assert!(svg.contains(">0</text>") && svg.contains(">other</text>"), "{svg}");
        ["a", "b"].map(|node| svg.contains(&format!("<g data-node=\"{node}\">")))
    };
    let set = |session: &mut Session, state: Value| ok(session, "view.set_state", json!({ "function": "pick", "state": state }));
    assert_eq!(export(&mut session, json!({})), [true, false]);
    // 7 is no 0: the run takes the second arm, which the window then shows, whether the picture has the values or not.
    ok(&mut session, "run.start", json!({ "function": "pick", "args": { "n": 7, "x": 2.0 } }));
    session.look_at_trace();
    for values in [false, true] {
        assert_eq!(export(&mut session, json!({ "values": values })), [false, true], "values: {values}");
    }
    assert_eq!(export(&mut session, json!({ "arms": "all" })), [true, true]);
    let key = session.view().main.drawing.as_ref().unwrap().arms[0].structure.clone();
    set(&mut session, json!({ "arms": { key.as_str(): 0 } }));
    assert_eq!(export(&mut session, json!({})), [true, false]);
    set(&mut session, json!({ "unfolded": { key.as_str(): true } }));
    assert_eq!(export(&mut session, json!({})), [true, true]);
    assert_eq!(export(&mut session, json!({ "function": "other" })), [true, false]);
}

/// What `diagram.export` refuses writes nothing: it is no step of the history, so a file that is no export stays as it is.
#[test]
fn diagram_export_refuses_what_it_cannot_draw_or_would_lose() {
    let (mut session, counting) = session();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    counting.memory.put("/p/logo.svg", "<svg xmlns=\"http://www.w3.org/2000/svg\"/>");
    let to = |function: &str, path: &str| json!({ "function": function, "path": path });
    let with_values = json!({ "function": "double", "path": "new.svg", "values": true });
    let refused = [
        (to("dobule", "new.svg"), "params.invalid"),
        (to("double", "new.gif"), "path.invalid"),
        (to("double", "new.png"), "params.invalid"),
        (to("double", "../new.svg"), "path.outside_project"),
        (to("double", "logo.svg"), "path.exists"),
        (with_values.clone(), "params.invalid"),
    ];
    for (params, code) in refused {
        assert_eq!(error(&mut session, "diagram.export", params.clone()).code, code, "{params}");
    }
    assert_eq!(counting.memory.get("/p/logo.svg").as_deref(), Some(b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>".as_slice()));
    assert!(counting.memory.get("/p/new.svg").is_none());
    // The values of the run that the window shows.
    counting.memory.put("/p/.labcraft/runs/double.trace.jsonl", trace_of("double", &[("double.lcf", MAIN)], 4.0, 8.0));
    assert!(session.look_at_trace());
    ok(&mut session, "diagram.export", with_values);
    let written = counting.memory.get("/p/new.svg").unwrap();
    assert!(String::from_utf8_lossy(&written).contains(">8.0<"));
    // The canvas keeps the last drawing of a function that no longer draws; an export never gives it.
    counting.memory.put("/p/double.lcf", DOUBLE_BROKEN);
    session.files_changed();
    assert!(session.view().main.kept);
    let kept = error(&mut session, "diagram.export", to("double", "new.svg"));
    assert!(kept.code == "params.invalid" && kept.message.contains("does not draw now"), "{}", kept.message);
    assert_eq!(counting.memory.get("/p/new.svg"), Some(written));
}

/// `diagram.export` writes a function of a shipped library that no window has shown, as `docs/commands.md` 6.5 says, and
/// the window shows nothing of it.
#[test]
fn diagram_export_writes_a_function_of_a_shipped_library_that_no_window_has_shown() {
    let mut session = session_with_tool();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    let shown = |session: &Session| (session.view().main.function.clone(), session.view().opened.clone());
    let before = shown(&session);
    let export = |session: &mut Session, function: &str, path: &str| {
        session.execute("diagram.export", &json!({ "function": function, "path": path })).map_err(|error| (error.code, error.message))
    };
    assert_eq!(export(&mut session, "tool.f", "first.svg"), Ok(json!({ "written": "first.svg" })));
    assert_eq!(shown(&session), before);
    // A name that the library does not have, and one of no library.
    for name in ["tool.none", "none.f"] {
        let unknown = format!("unknown function `{name}`: not a function of the folder open nor of a library it can read");
        assert_eq!(export(&mut session, name, "none.svg"), Err(("params.invalid", unknown)));
    }
    // The picture is the one that it gives once the window shows the function.
    ok(&mut session, "view.show_function", json!({ "function": "tool.f" }));
    assert_eq!(export(&mut session, "tool.f", "then.svg"), Ok(json!({ "written": "then.svg" })));
    let picture = |path: &str| std::io::read_to_string(session.workspace().open(Path::new(path), 0).unwrap()).unwrap();
    assert_eq!(picture("/p/first.svg"), picture("/p/then.svg"));
}

/// The save dialog of the window gives a path anywhere on the disk; one that cannot be written says so.
#[test]
fn a_picture_goes_where_the_window_says() {
    let (mut session, counting) = session();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    let export = Export { format: Format::Svg, ..Export::default() };
    assert_eq!(session.export_at("double", Path::new("/elsewhere/d.svg"), export).unwrap(), json!({ "written": "/elsewhere/d.svg" }));
    assert!(counting.memory.get("/elsewhere/d.svg").unwrap().starts_with(b"<svg"));
    assert_eq!(session.export_at("double", Path::new("/p/double.lcf/d.svg"), export).unwrap_err().code, "file.unwritable");
    // A PNG is what the window draws from the SVG, or why it did not.
    let png = Export { format: Format::Png, ..export };
    session.with_png(|svg| Ok(Png { bytes: svg.as_bytes().to_vec(), scale: 0.5 }));
    let written = json!({ "written": "/elsewhere/d.png", "scale": 0.5 });
    assert_eq!(session.export_at("double", Path::new("/elsewhere/d.png"), png).unwrap(), written);
    assert_eq!(counting.memory.get("/elsewhere/d.png"), counting.memory.get("/elsewhere/d.svg"));
    session.with_png(|_| Err("no".to_owned()));
    let refused = session.export_at("double", Path::new("/elsewhere/d.png"), png).unwrap_err();
    assert_eq!((refused.code, refused.message.as_str()), ("file.unwritable", "`/elsewhere/d.png` cannot be drawn: no"));
}

#[test]
fn the_viewer_opens_a_folder_of_the_project_and_shows_its_first_function() {
    let (mut session, _) = session();
    let shown = error(&mut session, "view.show_function", json!({ "function": "double" }));
    assert_eq!(shown.code, "params.invalid");
    assert!(shown.message.contains("no folder is open"), "{}", shown.message);
    // The libraries are those of the session (decision of the owner, 2026-11-11).
    assert_eq!(error(&mut session, "view.open", json!({ "folder": ".", "lib_path": [] })).code, "params.unknown");
    let opened = ok(&mut session, "view.open", json!({ "folder": "." }));
    assert_eq!(opened["functions"], json!([{ "function": "double", "file": "double.lcf", "drawable": true }]));
    assert_eq!(opened["check"]["schema"], "labcraft-check/1");
    let view = session.view();
    assert_eq!(
        (view.folder.as_deref(), view.main.function.as_deref(), view.opened.as_slice()),
        (Some("."), Some("double"), [tab("double")].as_slice())
    );
    assert!(view.main.drawing.is_some() && !view.main.kept);
    let entry = ok(&mut session, "view.show_function", json!({ "function": "double" }));
    assert_eq!((entry["function"].as_str(), entry["drawn"].as_bool()), (Some("double"), Some(true)));
    assert_eq!(ok(&mut session, "view.set_standard_view", json!({ "on": true })), json!({ "before": false }));
    assert_eq!(ok(&mut session, "view.set_standard_view", json!({ "on": false })), json!({ "before": true }));
    let unknown = error(&mut session, "view.show_function", json!({ "function": "dobule" }));
    assert_eq!((unknown.code, unknown.expected.as_slice()), ("params.invalid", ["double".to_owned()].as_slice()));
    assert_eq!(error(&mut session, "view.set_state", json!({ "function": "double", "state": { "colour": { "a": 1 } } })).code, "params.invalid");
    assert_eq!(error(&mut session, "view.open", json!({ "folder": "nowhere" })).code, "path.not_found");
    assert_eq!(error(&mut session, "view.open_trace", json!({ "file": "../t.jsonl" })).code, "path.outside_project");
}

#[test]
fn a_file_written_by_a_command_is_read_again_by_the_next_command_of_the_viewer() {
    let (mut session, _) = session();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    let drawn = session.view().main.drawing.clone().unwrap();
    ok(&mut session, "file.write", json!({ "path": "double.lcf", "text": DOUBLE_BROKEN }));
    // `x` is defined twice, `LC2012`: not drawable (`docs/cli.md`, 7.1). The last drawing stays.
    let entry = ok(&mut session, "view.show_function", json!({ "function": "double" }));
    assert_eq!((entry["drawn"].as_bool(), &entry["codes"]), (Some(false), &json!(["LC2012"])), "{entry}");
    let view = session.view();
    assert!(view.main.kept);
    assert!(Arc::ptr_eq(view.main.drawing.as_ref().unwrap(), &drawn));
    assert_eq!(view.errors, 1);
}

/// A project whose `main` calls `tinted`, which writes its own `color`: the block of the call is painted as written, unless the
/// reader asks for neutral blocks (spec 11.2).
fn tinted_project() -> (Session, Arc<Counting>) {
    let (session, counting) = session();
    counting.memory.put("/p/tinted.lcf", "labcraft 1\n\nfn tinted(x: f64) -> (y: f64) {\n    y = x\n}\n\nterminals {\n    color \"#2F6F9F\"\n}\n");
    counting.memory.put("/p/main.lcf", "labcraft 1\n\nfn main(x: f64) -> (y: f64) {\n    y = tinted(x)\n}\n");
    (session, counting)
}

/// The tint that the body of a block takes from `color "#2F6F9F"` in the light theme: `node.fill`, `#FFFFFF`, mixed with
/// it at 16 % (visual notation 8, the tint of the body): 255 - 208 * 0.16 = 221.72 -> 222, 255 - 144 * 0.16 = 231.96 ->
/// 232, 255 - 96 * 0.16 = 239.64 -> 240, that is 0xDEE8F0, as the drawing holds it: 222 * 65536 + 232 * 256 + 240.
const TINT: &str = "14608624";

/// Whether a drawing paints a block in [`TINT`].
fn tinted(drawing: &labcraft_diagram::Drawing) -> bool {
    format!("{drawing:?}").contains(TINT)
}

#[test]
fn a_drawing_kept_for_a_file_that_no_longer_draws_follows_block_fill() {
    let (mut session, counting) = tinted_project();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    let entry = ok(&mut session, "view.show_function", json!({ "function": "main" }));
    let drawn = session.view().main.drawing.clone().unwrap();
    assert!(tinted(&drawn), "the colour the file writes {entry} {}", session.view().errors);
    counting.memory.put("/p/main.lcf", "labcraft 1\n\nfn main(x: f64) -> (y: f64) {\n    y = x\n    x = 1.0\n}\n");
    let entry = ok(&mut session, "view.show_function", json!({ "function": "main" }));
    assert_eq!(entry["drawn"].as_bool(), Some(false), "{entry}");
    assert!(session.view().main.kept);
    ok(&mut session, "settings.set", json!({ "key": "appearance.block_fill", "value": "neutral" }));
    let view = session.view();
    assert!(view.main.kept, "still the drawing of the last good file");
    let shown = view.main.drawing.clone().unwrap();
    assert!(!tinted(&shown), "neutral: no colour of the file");
    assert!(view.errors > 0, "the diagnostics of the file stay");
    // And back: the colour the file writes again.
    ok(&mut session, "settings.set", json!({ "key": "appearance.block_fill", "value": "code" }));
    let shown = session.view().main.drawing.clone().unwrap();
    assert!(session.view().main.kept && tinted(&shown));
}

#[test]
fn a_drawing_kept_for_a_file_that_no_longer_draws_follows_color_by_type() {
    let (mut session, counting) = session();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    // By default the wires are coloured by type.
    assert!(session.view().main.drawing.clone().unwrap().by_type);
    counting.memory.put("/p/double.lcf", DOUBLE_BROKEN);
    let entry = ok(&mut session, "view.show_function", json!({ "function": "double" }));
    assert_eq!(entry["drawn"].as_bool(), Some(false), "{entry}");
    ok(&mut session, "settings.set", json!({ "key": "appearance.color_by_type", "value": false }));
    let view = session.view();
    assert!(view.main.kept && !view.main.drawing.as_ref().unwrap().by_type);
    ok(&mut session, "settings.set", json!({ "key": "appearance.color_by_type", "value": true }));
    let view = session.view();
    assert!(view.main.kept && view.main.drawing.as_ref().unwrap().by_type);
}

/// `appearance.channel_color` draws again, the colour in the style of the drawing; `null` gives the theme's back
/// (commands.md 9.10). A dark red that holds 4.5:1 on every light ground is kept as written there.
#[test]
fn the_channel_color_draws_again() {
    let (mut session, _) = session();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    let channel = |session: &Session| session.view().main.drawing.as_ref().and_then(|drawing| drawing.style.color("wire.channel", false));
    assert_eq!(channel(&session), Some(0x0B_6B57));
    ok(&mut session, "settings.set", json!({ "key": "appearance.channel_color", "value": "#8B1A1A" }));
    assert_eq!(channel(&session), Some(0x8B_1A1A));
    ok(&mut session, "settings.set", json!({ "key": "appearance.channel_color", "value": null }));
    assert_eq!(channel(&session), Some(0x0B_6B57));
}

#[test]
fn a_function_skipped_is_shown_without_a_drawing() {
    let (mut session, _) = session();
    session.skip_drawing(["double".to_owned()].into());
    ok(&mut session, "view.open", json!({ "folder": "." }));
    let view = session.view();
    assert_eq!(view.main.function.as_deref(), Some("double"));
    assert!(view.main.drawing.is_none() && !view.main.kept);
    session.skip_drawing(Default::default());
    ok(&mut session, "view.show_function", json!({ "function": "double" }));
    assert!(session.view().main.drawing.is_some());
}

/// The function that the app asks for is the only one `view.open` draws and opens; one that the folder lacks gives way
/// to the first.
#[test]
fn view_open_shows_the_function_asked_for_and_draws_no_other() {
    for (asked, shown) in [(Some("double"), "double"), (Some("nowhere"), "b"), (None, "b")] {
        let (mut session, counting) = session();
        counting.memory.put("/p/b.lcf", MAIN.replace("double", "b"));
        ANNOUNCED.with_borrow_mut(Vec::clear);
        session.before_drawing(Some(|name| ANNOUNCED.with_borrow_mut(|announced| announced.push(name.to_owned()))));
        session.open_on(asked.map(str::to_owned));
        ok(&mut session, "view.open", json!({ "folder": "." }));
        let view = session.view();
        assert_eq!((view.main.function.as_deref(), view.opened.clone()), (Some(shown), vec![tab(shown)]), "{asked:?}");
        assert_eq!(view.main.drawing.as_ref().map(|drawing| drawing.function.as_str()), Some(shown));
        assert_eq!(ANNOUNCED.with_borrow(Clone::clone), [shown], "{asked:?}");
        // Asked once: the next `view.open` shows the first function.
        ok(&mut session, "view.open", json!({ "folder": "." }));
        assert_eq!(session.view().main.function.as_deref(), Some("b"), "{asked:?}");
    }
}

thread_local! {
    static ANNOUNCED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[test]
fn each_drawing_is_announced_before_it_is_made() {
    fn announce(name: &str) {
        ANNOUNCED.with_borrow_mut(|announced| announced.push(name.to_owned()));
    }
    let (mut session, _) = session();
    session.before_drawing(Some(announce));
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_function", json!({ "function": "double" }));
    session.skip_drawing(["double".to_owned()].into());
    ok(&mut session, "view.show_function", json!({ "function": "double" }));
    assert_eq!(ANNOUNCED.with_borrow(Clone::clone), ["double", "double"], "a function skipped is not drawn, so not announced");
}

#[test]
fn a_change_that_the_app_sees_is_drawn_again_and_glides() {
    let (mut session, counting) = session();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    let before = session.view().main.drawing_generation;
    assert!(!session.view().main.glide);
    counting.memory.put("/p/double.lcf", "labcraft 1\n\nuse core\n\nfn double(x: f64) -> (y: f64) {\n    y = core.add(x, x)\n}\n");
    session.files_changed();
    let view = session.view();
    assert!(view.main.drawing_generation > before && view.main.glide && !view.main.kept && view.errors == 0);
    // The file gone: nothing shown, nothing listed.
    counting.memory.remove_file(Path::new("/p/double.lcf")).unwrap();
    session.files_changed();
    let view = session.view();
    assert!(view.functions.is_empty() && view.main.function.is_none() && view.main.drawing.is_none() && view.opened.is_empty());
}

#[test]
fn a_session_on_a_read_only_workspace_writes_nothing() {
    let memory = Arc::new(project());
    let mut session = session_on(Arc::new(crate::ReadOnly(memory.clone())));
    let refused = error(&mut session, "file.write", json!({ "path": "double.lcf", "text": DOUBLE_BROKEN }));
    assert_eq!(refused.code, "file.unwritable", "{}", refused.message);
    assert_eq!(memory.get("/p/double.lcf").as_deref(), Some(MAIN.as_bytes()));
    assert_eq!(error(&mut session, "file.delete", json!({ "path": "double.lcf" })).code, "file.unwritable");
    assert!(memory.get("/p/double.lcf").is_some());
}

#[test]
fn guide_read_lists_the_skills_then_gives_the_one_that_writes_a_program() {
    let (mut session, _) = session();
    let first = ok(&mut session, "guide.read", json!({}));
    let names: Vec<&str> = first["skills"].as_array().unwrap().iter().map(|skill| skill["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["labcraft-debugging", "labcraft-testing", "labcraft-writing"]);
    let writing = first["skills"].as_array().unwrap().iter().find(|skill| skill["name"] == "labcraft-writing").unwrap();
    assert!(writing["description"].as_str().unwrap().starts_with("Use when writing"), "{writing}");
    assert_eq!(writing["files"], json!(["SKILL.md", "reference.md"]));
    assert_eq!((first["skill"].as_str(), first["file"].as_str()), (Some("labcraft-writing"), Some("SKILL.md")));
    assert!(first["text"].as_str().unwrap().starts_with("---\nname: labcraft-writing\n"));
    // The same text as the file a client that supports skills installs.
    let installed = include_str!("../../../skills/labcraft-writing/reference.md");
    let reference = ok(&mut session, "guide.read", json!({ "skill": "labcraft-writing", "file": "reference.md" }));
    assert_eq!(reference, json!({ "skill": "labcraft-writing", "file": "reference.md", "text": installed }));
    let debugging = ok(&mut session, "guide.read", json!({ "skill": "labcraft-debugging" }));
    assert_eq!(debugging["file"], "SKILL.md");
}

#[test]
fn guide_read_refuses_what_it_does_not_hold_with_the_choices() {
    let (mut session, _) = session();
    let skill = error(&mut session, "guide.read", json!({ "skill": "labcraft-writng" }));
    assert_eq!((skill.code, skill.parameter.as_deref()), ("params.invalid", Some("skill")));
    // The schema lists the skills (`enum`), so the agent sees them before it calls, and the error gives them.
    assert!(skill.message.contains("`labcraft-writing`"), "{}", skill.message);
    let described = ok(&mut session, "commands.describe", json!({ "id": "guide.read" }));
    assert_eq!(described["params"]["properties"]["skill"]["enum"], json!(["labcraft-debugging", "labcraft-testing", "labcraft-writing"]));
    assert_eq!(skill.expected, ["labcraft-debugging", "labcraft-testing", "labcraft-writing"]);
    // Never a path: `..`, a folder or a file of the disk are names that no skill holds.
    for path in ["../SKILL.md", "/etc/passwd", "reference", "README.md", "labcraft-writing/SKILL.md"] {
        let file = error(&mut session, "guide.read", json!({ "skill": "labcraft-writing", "file": path }));
        assert_eq!((file.code, file.parameter.as_deref()), ("params.invalid", Some("file")), "{path}");
        assert_eq!(file.expected, ["SKILL.md", "reference.md"], "{path}");
    }
    let alone = error(&mut session, "guide.read", json!({ "file": "reference.md" }));
    assert_eq!((alone.code, alone.parameter.as_deref()), ("params.invalid", Some("skill")));
    assert_eq!(error(&mut session, "guide.read", json!({ "skill": 3 })).code, "params.invalid");
    assert_eq!(error(&mut session, "guide.read", json!({ "skil": "labcraft-writing" })).code, "params.unknown");
}

/// `LC7005` has no mark: the viewer lists it with the problems of the folder, for the function shown, and the report
/// of the check alone comes back with a function that adds nothing. `y` placed 4 units right of `ab`, both D 24 wide
/// (spec A.1), covers it.
#[test]
fn the_viewer_lists_the_warnings_of_the_drawing_shown() {
    let memory = Memory::new();
    memory.put(
        "/p/sum3.lcf",
        "labcraft 1\n\nuse core\n\nfn sum3(a: f64, b: f64, c: f64) -> (y: f64) {\n    ab = core.add(a, b)\n    y = core.add(ab, c)\n}\n\n\
         layout {\n    node ab at (100, 40)\n    node y at (104, 40)\n}\n",
    );
    memory.put("/p/double.lcf", MAIN);
    let mut session = session_on(Arc::new(memory));
    ok(&mut session, "view.open", json!({ "folder": "." }));
    // `double` comes first in code point order: nothing added.
    assert_eq!(session.view().main.function.as_deref(), Some("double"));
    assert_eq!(session.view().warnings, 0);
    ok(&mut session, "view.show_function", json!({ "function": "sum3" }));
    let view = session.view();
    assert_eq!(view.warnings, 1);
    let codes: Vec<&str> = view.report.as_ref().unwrap().diagnostics().iter().map(|diagnostic| diagnostic.code().as_str()).collect();
    assert_eq!(codes, ["LC7005"]);
    ok(&mut session, "view.show_function", json!({ "function": "double" }));
    assert_eq!(session.view().warnings, 0);
    assert!(session.view().report.as_ref().unwrap().diagnostics().is_empty());
}

/// A trace of `function` (`docs/commands.md`, 8), its files named as `names` gives them, each with the SHA-256 of its
/// text: `x` in, `y` out.
fn trace_of(function: &str, names: &[(&str, &str)], x: f64, y: f64) -> String {
    let files: Vec<Value> = names.iter().map(|(file, text)| json!({ "file": file, "sha256": labcraft_trace::sha256_hex(text.as_bytes()) })).collect();
    let header = json!({ "schema": "labcraft-trace/1", "run": "r1", "function": function, "mode": "deterministic", "files": files });
    let call = json!({ "seq": 1, "t_ms": 0.0, "event": "call", "frame": 0, "function": function,
        "in": [{ "name": "x", "type": "f64", "value": x }], "types": { "y": "f64" } });
    let ran = json!({ "seq": 2, "t_ms": 0.0, "event": "ran", "frame": 0, "node": "y", "out": { "y": y } });
    let end = json!({ "seq": 3, "t_ms": 0.0, "event": "end", "status": "ok" });
    format!("{header}\n{call}\n{ran}\n{end}\n")
}

/// The value that the viewer shows on the wire `wire`, whole.
fn value_on(session: &Session, wire: &str) -> Option<String> {
    let overlay = session.view().main.overlay.clone()?;
    overlay.bubbles.iter().find(|bubble| bubble.wire == wire).map(|bubble| bubble.title.clone())
}

fn codes_of(session: &Session) -> Vec<&'static str> {
    session
        .view()
        .report
        .as_ref()
        .map(|report| report.diagnostics().iter().map(|diagnostic| diagnostic.code().as_str()).collect())
        .unwrap_or_default()
}

fn text_of(shape: &labcraft_diagram::Shape) -> Option<String> {
    match shape {
        labcraft_diagram::Shape::Text { runs, .. } => Some(runs.iter().map(|run| run.text.as_str()).collect()),
        _ => None,
    }
}

#[test]
fn the_viewer_shows_the_last_run_of_the_function_and_reads_it_again_when_a_run_replaces_it() {
    let (mut session, counting) = session();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    // No trace: nothing to read, no values.
    assert!(session.look_at_trace(), "the drawing is new");
    assert!(session.view().main.overlay.is_none() && session.view().main.trace.is_none());
    assert!(!session.look_at_trace(), "nothing changed");
    // `labcraft-cli run p double` from the folder above: the files named from there.
    counting.memory.put("/p/.labcraft/runs/double.trace.jsonl", trace_of("double", &[("p/double.lcf", MAIN)], 2.0, 4.0));
    assert!(session.look_at_trace());
    let view = session.view();
    let part = view.main.trace.clone().unwrap();
    assert_eq!((part.file.as_str(), part.events, part.status.as_deref(), part.stale.len()), (".labcraft/runs/double.trace.jsonl", 3, Some("ok"), 0));
    assert!(!view.main.trace_opened && view.warnings == 0, "{:?}", codes_of(&session));
    assert_eq!(value_on(&session, "y").as_deref(), Some("4.0"));
    assert!(!session.look_at_trace());
    // A new run replaces it.
    counting.memory.put("/p/.labcraft/runs/double.trace.jsonl", trace_of("double", &[("p/double.lcf", MAIN)], 3.0, 6.0));
    assert!(session.look_at_trace());
    assert_eq!(value_on(&session, "y").as_deref(), Some("6.0"));
    // The file changed since the run: the banner names it, with the time of the trace.
    counting.memory.put("/p/double.lcf", MAIN.replace("Second line.", "Changed."));
    session.files_changed();
    assert!(session.view().main.overlay.is_none(), "the drawing is new: no values until its trace is read");
    assert!(session.look_at_trace());
    let view = session.view();
    assert_eq!(view.main.trace.as_ref().unwrap().stale, ["double.lcf"]);
    let banner: Vec<String> = view.main.overlay.as_ref().unwrap().banner.iter().filter_map(text_of).collect();
    assert!(banner.iter().any(|text| text.contains("has changed since this run (00:00Z)")), "{banner:?}");
}

#[test]
fn a_manifest_that_changed_since_the_run_does_not_make_its_trace_stale() {
    // The first line lists the manifests (commands.md 8), but the drawing compares only the files it draws.
    let (mut session, counting) = session();
    counting.memory.put("/p/labcraft.toml", "# Now.\n");
    ok(&mut session, "view.open", json!({ "folder": "." }));
    let files = [("p/double.lcf", MAIN), ("p/labcraft.toml", "# Then.\n"), ("<labcraft>/visa/labcraft.toml", "# Other.\n")];
    counting.memory.put("/p/.labcraft/runs/double.trace.jsonl", trace_of("double", &files, 2.0, 4.0));
    assert!(session.look_at_trace());
    assert_eq!(session.view().main.trace.as_ref().unwrap().stale, Vec::<String>::new());
}

#[test]
fn the_last_run_is_the_most_recent_in_the_folder_or_above_it() {
    let (mut session, counting) = session();
    counting.memory.put("/p/sub/double.lcf", MAIN);
    ok(&mut session, "view.open", json!({ "folder": "sub" }));
    // A session whose root is `/p` ran `double` of `sub`.
    counting.memory.put("/p/.labcraft/runs/sub/double.trace.jsonl", trace_of("double", &[("sub/double.lcf", MAIN)], 1.0, 2.0));
    session.look_at_trace();
    assert_eq!(session.view().main.trace.as_ref().unwrap().file, "../.labcraft/runs/sub/double.trace.jsonl");
    assert_eq!(value_on(&session, "y").as_deref(), Some("2.0"));
    // Then `labcraft-cli run sub double`, later: in the folder.
    counting.memory.put("/p/sub/.labcraft/runs/double.trace.jsonl", trace_of("double", &[("double.lcf", MAIN)], 5.0, 10.0));
    assert!(session.look_at_trace());
    assert_eq!(session.view().main.trace.as_ref().unwrap().file, ".labcraft/runs/double.trace.jsonl");
    assert_eq!(value_on(&session, "y").as_deref(), Some("10.0"));
    // The one above runs again: it is the most recent.
    counting.memory.put("/p/.labcraft/runs/sub/double.trace.jsonl", trace_of("double", &[("sub/double.lcf", MAIN)], 4.0, 8.0));
    assert!(session.look_at_trace());
    assert_eq!(value_on(&session, "y").as_deref(), Some("8.0"));
}

/// An agent whose session has its root above the folder names the function from that root (`run.start` with
/// `function: "sub.double"` and no `folder`, commands.md 8): the viewer open on the folder shows that run too.
#[test]
fn the_last_run_of_the_function_named_from_a_root_above_is_shown() {
    let (mut session, counting) = session();
    counting.memory.put("/p/sub/double.lcf", MAIN);
    ok(&mut session, "view.open", json!({ "folder": "sub" }));
    counting.memory.put("/p/.labcraft/runs/sub.double.trace.jsonl", trace_of("sub.double", &[("sub/double.lcf", MAIN)], 1.0, 2.0));
    session.look_at_trace();
    assert_eq!(session.view().main.trace.as_ref().unwrap().file, "../.labcraft/runs/sub.double.trace.jsonl");
    assert_eq!(value_on(&session, "y").as_deref(), Some("2.0"));
    assert!(codes_of(&session).is_empty(), "{:?}", codes_of(&session));
    // A run given `folder: "sub"`, later, is the most recent.
    counting.memory.put("/p/.labcraft/runs/sub/double.trace.jsonl", trace_of("double", &[("sub/double.lcf", MAIN)], 5.0, 10.0));
    assert!(session.look_at_trace());
    assert_eq!(value_on(&session, "y").as_deref(), Some("10.0"));
    // Opened by hand, the run named from the root is still of this function.
    counting.memory.put("/p/.labcraft/runs/sub.double.trace.jsonl", trace_of("sub.double", &[("sub/double.lcf", MAIN)], 7.0, 14.0));
    ok(&mut session, "view.open_trace", json!({ "file": ".labcraft/runs/sub.double.trace.jsonl" }));
    assert_eq!(value_on(&session, "y").as_deref(), Some("14.0"));
    ok(&mut session, "view.open_trace", json!({}));
    // A trace of another function with that file name is still another function: the name from above must name the
    // file from there too.
    counting.memory.put("/p/.labcraft/runs/sub.double.trace.jsonl", trace_of("other.double", &[("sub/double.lcf", MAIN)], 3.0, 6.0));
    assert!(session.look_at_trace());
    assert_eq!(codes_of(&session), ["LC7102"]);
}

/// Two folders below the root: the function named from there is `a.b.double`, its file `a/b/double.lcf`.
#[test]
fn the_last_run_named_from_a_root_two_folders_above_is_shown() {
    let (mut session, counting) = session();
    counting.memory.put("/p/a/b/double.lcf", MAIN);
    ok(&mut session, "view.open", json!({ "folder": "a/b" }));
    counting.memory.put("/p/.labcraft/runs/a.b.double.trace.jsonl", trace_of("a.b.double", &[("a/b/double.lcf", MAIN)], 1.5, 3.0));
    session.look_at_trace();
    assert_eq!(session.view().main.trace.as_ref().unwrap().file, "../../.labcraft/runs/a.b.double.trace.jsonl");
    assert_eq!(value_on(&session, "y").as_deref(), Some("3.0"));
    assert!(codes_of(&session).is_empty(), "{:?}", codes_of(&session));
}

#[test]
fn a_trace_opened_by_hand_stays_until_another_function_is_shown() {
    let (mut session, counting) = session();
    counting.memory.put("/p/half.lcf", "labcraft 1\n\nuse core\n\nfn half(x: f64) -> (y: f64) {\n    y = core.div(x, 2)\n}\n");
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_function", json!({ "function": "double" }));
    assert_eq!(error(&mut session, "view.open_trace", json!({ "file": 1 })).code, "params.invalid");
    counting.memory.put("/p/.labcraft/runs/double.trace.jsonl", trace_of("double", &[("double.lcf", MAIN)], 2.0, 4.0));
    counting.memory.put("/p/kept/r7.jsonl", trace_of("double", &[("double.lcf", MAIN)], 7.0, 14.0));
    let part = ok(&mut session, "view.open_trace", json!({ "file": "kept/r7.jsonl" }));
    assert_eq!((part["file"].as_str(), part["events"].as_u64()), (Some("kept/r7.jsonl"), Some(3)));
    assert!(session.view().main.trace_opened);
    assert_eq!(value_on(&session, "y").as_deref(), Some("14.0"));
    // A new run does not replace it.
    counting.memory.put("/p/.labcraft/runs/double.trace.jsonl", trace_of("double", &[("double.lcf", MAIN)], 3.0, 6.0));
    session.look_at_trace();
    assert_eq!(value_on(&session, "y").as_deref(), Some("14.0"));
    // Back to the last run; the folder of runs can be named, though its name is hidden (commands.md 2).
    assert_eq!(ok(&mut session, "view.open_trace", json!({}))["file"], ".labcraft/runs/double.trace.jsonl");
    assert_eq!(ok(&mut session, "view.open_trace", json!({ "file": ".labcraft/runs/double.trace.jsonl" }))["events"], 3);
    ok(&mut session, "view.open_trace", json!({}));
    assert_eq!(value_on(&session, "y").as_deref(), Some("6.0"));
    // Another function shown goes back to its last run, here none.
    ok(&mut session, "view.open_trace", json!({ "file": "kept/r7.jsonl" }));
    ok(&mut session, "view.show_function", json!({ "function": "half" }));
    session.look_at_trace();
    let view = session.view();
    assert!(!view.main.trace_opened && view.main.trace.is_none() && view.main.overlay.is_none());
    // A trace of another function: no values, `LC7102`, in Problems.
    let part = ok(&mut session, "view.open_trace", json!({ "file": "kept/r7.jsonl" }));
    assert_eq!(part["events"], 0);
    assert!(session.view().main.overlay.is_none());
    assert_eq!(codes_of(&session), ["LC7102"]);
    // A file that does not exist: `LC7101`, not an error of the command.
    ok(&mut session, "view.open_trace", json!({ "file": "nowhere.jsonl" }));
    assert_eq!(codes_of(&session), ["LC7101"]);
    // Anywhere on the disk, from the window.
    session.open_trace_at(None, PathBuf::from("/elsewhere/t.jsonl")).unwrap();
    assert_eq!(session.view().main.trace.as_ref().unwrap().file, "/elsewhere/t.jsonl");
}

/// Counts to `last`: at iteration `k`, from 0, the carry `i` is `k` and `m` is `k + 1`; the loop stops when `m` reaches
/// `last`, so it makes `last` iterations (worked out by hand from spec 6.3).
fn counting_to(last: u32) -> String {
    format!(
        "labcraft 1\n\nuse core\n\nfn spin() -> (n: f64) {{\n    n = loop carry i = 0.0 {{\n        m = core.add(i, 1.0)\n        \
         done = core.ge(m, {last}.0)\n        next i = m\n        until done\n    }}\n}}\n"
    )
}

/// Runs the function shown and reads its trace, as the app does after a run.
fn run_and_look(session: &mut Session, function: &str) {
    let report = ok(session, "run.start", json!({ "function": function }));
    assert_eq!(report["status"], "ok", "{report}");
    assert!(report["trace"]["file"].is_string(), "{}", report["trace"]);
    session.look_at_trace();
}

/// The value of the wire `wire` as a number: its value whole, as the trace wrote it.
fn number_on(session: &Session, wire: &str) -> Option<f64> {
    value_on(session, wire)?.parse().ok()
}

/// The loop of `spin` reached by the run: its key, its iterations, the one shown.
fn the_loop(session: &Session) -> (String, u64, u64) {
    let view = session.view();
    let overlay = view.main.overlay.clone().unwrap_or_else(|| panic!("no values: {:?} {:?}", view.main.trace, codes_of(session)));
    assert_eq!(overlay.loops.len(), 1, "{:?}", overlay.loops);
    overlay.loops[0].clone()
}

#[test]
fn an_iteration_chosen_shows_its_values_and_is_kept_across_runs_unless_it_is_the_last() {
    let (mut session, counting) = session();
    counting.memory.put("/p/spin.lcf", counting_to(5));
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_function", json!({ "function": "spin" }));
    run_and_look(&mut session, "spin");
    // By hand: 5 iterations, the last shown, where `i` is 4 and `m` 5.
    let (key, count, shown) = the_loop(&session);
    assert_eq!((count, shown), (5, 4));
    assert_eq!((number_on(&session, "i"), number_on(&session, "m")), (Some(4.0), Some(5.0)));
    let overlay = session.view().main.overlay.clone().unwrap();
    assert_eq!(overlay.selectors.len(), 1);
    assert_eq!((overlay.selectors[0].key.as_str(), overlay.selectors[0].count, overlay.selectors[0].shown), (key.as_str(), 5, 4));
    // The second iteration: `i` is 1, `m` 2; the trace is not read again for it.
    let reads = counting.reads.load(Ordering::SeqCst);
    ok(&mut session, "view.set_state", json!({ "function": "spin", "state": { "iterations": { key.as_str(): 1 } } }));
    assert_eq!(counting.reads.load(Ordering::SeqCst), reads, "the trace kept, not read again");
    assert_eq!(the_loop(&session).2, 1);
    assert_eq!((number_on(&session, "i"), number_on(&session, "m")), (Some(1.0), Some(2.0)));
    // The program changed and run again: the iteration chosen stays (decisions of the owner, 2026-11-13).
    counting.memory.put("/p/spin.lcf", counting_to(7));
    session.files_changed();
    run_and_look(&mut session, "spin");
    assert_eq!(the_loop(&session), (key.clone(), 7, 1));
    // The last chosen follows the last of the next runs.
    ok(&mut session, "view.set_state", json!({ "function": "spin", "state": { "iterations": { key.as_str(): 6 } } }));
    counting.memory.put("/p/spin.lcf", counting_to(9));
    session.files_changed();
    run_and_look(&mut session, "spin");
    assert_eq!(the_loop(&session), (key.clone(), 9, 8));
    // The seventh chosen, a run of 5 shows its last, and the next run of 9 the seventh again (decision of the owner,
    // 2026-11-13).
    ok(&mut session, "view.set_state", json!({ "function": "spin", "state": { "iterations": { key.as_str(): 6 } } }));
    for (last, count, shown) in [(5, 5, 4), (9, 9, 6)] {
        counting.memory.put("/p/spin.lcf", counting_to(last));
        session.files_changed();
        run_and_look(&mut session, "spin");
        assert_eq!(the_loop(&session), (key.clone(), count, shown), "a run of {count}");
    }
    // Past the last: the last.
    ok(&mut session, "view.set_state", json!({ "function": "spin", "state": { "iterations": { key.as_str(): 1000 } } }));
    assert_eq!(the_loop(&session).2, 8);
    // An iteration is a number from 0.
    let refused = error(&mut session, "view.set_state", json!({ "function": "spin", "state": { "iterations": { key.as_str(): -1 } } }));
    assert_eq!(refused.code, "params.invalid");
}

#[test]
fn the_values_of_a_wire_over_the_iterations_and_at_the_inputs_of_a_node_come_from_the_trace_kept() {
    let (mut session, counting) = session();
    counting.memory.put("/p/spin.lcf", counting_to(5));
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_function", json!({ "function": "spin" }));
    run_and_look(&mut session, "spin");
    let (key, _, _) = the_loop(&session);
    ok(&mut session, "view.set_state", json!({ "function": "spin", "state": { "iterations": { key.as_str(): 2 } } }));
    let view = session.view();
    let (drawing, overlay) = (view.main.drawing.clone().unwrap(), view.main.overlay.clone().unwrap());
    let (trace, choice) = view.main.run.clone().unwrap();
    let group = drawing.groups.iter().position(|group| group.wire.as_ref().is_some_and(|wire| wire.value == "m")).unwrap();
    // By hand: `m` is 1 to 5, a real number, its curve marks the third.
    let series = labcraft_diagram::series(&drawing, &trace, &choice, group).unwrap();
    assert_eq!((series.key.as_str(), series.count, series.shown, series.curve), (key.as_str(), 5, 2, true));
    let numbers: Vec<Option<f64>> = series.values.iter().map(|sample| sample.value.as_ref().and_then(|(_, number)| *number)).collect();
    assert_eq!(numbers, [1.0, 2.0, 3.0, 4.0, 5.0].map(Some));
    // A wire outside the loop has none.
    let n = drawing.groups.iter().position(|group| group.wire.as_ref().is_some_and(|wire| wire.value == "n")).unwrap();
    assert!(labcraft_diagram::series(&drawing, &trace, &choice, n).is_none());
    // `done` reads `m`, 3 at the third iteration, and a constant, whose pill shows already.
    let done = drawing.placed.iter().position(|placed| placed.key.ends_with("done")).unwrap();
    let texts: Vec<String> = labcraft_diagram::inputs_of(&drawing, &overlay, done).iter().filter_map(text_of).collect();
    assert_eq!(texts, ["3"]);
}

/// Two `for` one in the other: `v` is `i + j` (worked out by hand), 3 rows of 2.
const GRID: &str = "labcraft 1\n\nuse core\n\nfn grid() -> (out: [[i32]]) {\n    out = for i in 0..3 {\n        row = for j in 0..2 {\n            \
                    v = core.add(i, j)\n            collect v\n        }\n        collect row\n    }\n}\n";

#[test]
fn when_an_outer_loop_moves_the_inner_ones_go_to_their_last_iteration() {
    let (mut session, counting) = session();
    counting.memory.put("/p/grid.lcf", GRID);
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_function", json!({ "function": "grid" }));
    run_and_look(&mut session, "grid");
    let loops = session.view().main.overlay.clone().unwrap().loops.clone();
    assert_eq!(loops.iter().map(|(_, count, shown)| (*count, *shown)).collect::<Vec<_>>(), [(3, 2), (2, 1)], "outer, then inner");
    let (outer, inner) = (loops[0].0.clone(), loops[1].0.clone());
    let drawing = session.view().main.drawing.clone().unwrap();
    assert_eq!(labcraft_diagram::loops_inside(&drawing, &outer), std::slice::from_ref(&inner));
    assert!(labcraft_diagram::loops_inside(&drawing, &inner).is_empty());
    // By hand: at the last iterations, `v` is 2 + 1.
    assert_eq!(value_on(&session, "v").as_deref(), Some("3"));
    ok(&mut session, "view.set_state", json!({ "function": "grid", "state": { "iterations": { inner.as_str(): 0 } } }));
    assert_eq!(value_on(&session, "v").as_deref(), Some("2"));
    // The outer one moves: the inner one goes back to its last, `v` 1 + 1.
    ok(&mut session, "view.set_state", json!({ "function": "grid", "state": { "iterations": { outer.as_str(): 1 } } }));
    assert_eq!(value_on(&session, "v").as_deref(), Some("2"));
    let loops = session.view().main.overlay.clone().unwrap().loops.clone();
    assert_eq!(loops.iter().map(|(_, _, shown)| *shown).collect::<Vec<_>>(), [1, 1]);
    // Both in one call: each as given, `v` 1 + 0.
    ok(&mut session, "view.set_state", json!({ "function": "grid", "state": { "iterations": { outer.as_str(): 1, inner.as_str(): 0 } } }));
    assert_eq!(value_on(&session, "v").as_deref(), Some("1"));
    // The values of `v` over `j`, within `i` = 1: 1 and 2, an integer as a curve.
    let view = session.view();
    let (trace, choice) = view.main.run.clone().unwrap();
    let group = drawing.groups.iter().position(|group| group.wire.as_ref().is_some_and(|wire| wire.value == "v")).unwrap();
    let series = labcraft_diagram::series(&drawing, &trace, &choice, group).unwrap();
    let texts: Vec<&str> = series.values.iter().map(|sample| sample.value.as_ref().map_or("", |(text, _)| text.as_str())).collect();
    assert_eq!((series.key.as_str(), texts, series.curve), (inner.as_str(), vec!["1", "2"], true));
}

/// The height at which an SVG writes the text `text`, in hundredths, which it writes once.
fn height_of(svg: &str, text: &str) -> i64 {
    let lines: Vec<&str> = svg.lines().filter(|line| line.contains(&format!(">{text}<"))).collect();
    assert_eq!(lines.len(), 1, "`{text}` once: {svg}");
    let (_, y) = lines[0].split_once(" y=\"").unwrap();
    (y.split_once('"').unwrap().0.parse::<f64>().unwrap() * 100.0) as i64
}

/// ide.md 2: in a picture with values, each loop says which iteration it shows, `3/5`, the last one too, without the arrows of its
/// selector, which nobody can click there; one whose title fills its header says it over its frame.
#[test]
fn a_picture_with_values_says_which_iteration_of_each_loop_it_shows() {
    let (mut session, counting) = session();
    // The title is wider than what the loop holds, so its header has no room beside it. By hand: `v` is 0 to 2.
    let narrow = "labcraft 1\n\nuse core\n\nfn narrow(the_first_row_of_the_table: i32) -> (out: [i32]) {\n    \
                  out = for i in the_first_row_of_the_table..3 {\n        v = core.add(i, 0)\n        collect v\n    }\n}\n";
    for (path, text) in [("/p/spin.lcf", counting_to(5)), ("/p/grid.lcf", GRID.to_owned()), ("/p/narrow.lcf", narrow.to_owned())] {
        counting.memory.put(path, text);
    }
    ok(&mut session, "view.open", json!({ "folder": "." }));
    let run = |session: &mut Session, function: &str, args: Value| {
        ok(session, "view.show_function", json!({ "function": function }));
        assert_eq!(ok(session, "run.start", json!({ "function": function, "args": args }))["status"], "ok");
        session.look_at_trace();
        session.view().main.overlay.clone().unwrap().loops.iter().map(|(key, ..)| key.clone()).collect::<Vec<_>>()
    };
    let choose = |session: &mut Session, function: &str, iterations: Value| {
        ok(session, "view.set_state", json!({ "function": function, "state": { "iterations": iterations } }));
    };
    let export = |session: &mut Session, function: &str, values: bool| {
        ok(session, "diagram.export", json!({ "function": function, "path": "picture.svg", "values": values }));
        String::from_utf8(counting.memory.get("/p/picture.svg").unwrap()).unwrap()
    };
    // The last iteration, then the second: `m` is 5, then 2.
    let spin = run(&mut session, "spin", json!({}));
    let last = export(&mut session, "spin", true);
    choose(&mut session, "spin", json!({ spin[0].as_str(): 1 }));
    let second = export(&mut session, "spin", true);
    for (svg, said, m) in [(&last, "5/5", "5"), (&second, "2/5", "2")] {
        let canvas = session.view().main.drawing.clone().unwrap();
        let of = canvas.placed.iter().find(|placed| !placed.holds.is_empty()).unwrap();
        assert!((of.y..of.y + of.height).contains(&height_of(svg, said)), "in the header: {svg}");
        assert!(svg.contains(&format!("<g data-value=\"m\"><title>{m}.0</title>")), "{svg}");
        assert!(svg.contains(">\u{D7} 5<") && !svg.contains('\u{2039}') && !svg.contains('\u{203A}'), "{svg}");
    }
    // Without the values, the picture of the code.
    let plain = export(&mut session, "spin", false);
    assert!(!plain.contains("/5<") && !plain.contains('\u{D7}'), "{plain}");
    // Each of two loops, one in the other.
    let grid = run(&mut session, "grid", json!({}));
    choose(&mut session, "grid", json!({ grid[0].as_str(): 1, grid[1].as_str(): 0 }));
    let nested = export(&mut session, "grid", true);
    assert!(nested.contains(">2/3<") && nested.contains(">1/2<"), "{nested}");
    // No room in the header, for a selector on the canvas either.
    let long = run(&mut session, "narrow", json!({ "the_first_row_of_the_table": 0 }));
    choose(&mut session, "narrow", json!({ long[0].as_str(): 1 }));
    let canvas = session.view();
    assert!(canvas.main.overlay.as_ref().unwrap().selectors.is_empty());
    let top = canvas.main.drawing.as_ref().unwrap().placed.iter().find(|placed| !placed.holds.is_empty()).unwrap().y;
    let above = export(&mut session, "narrow", true);
    assert!(height_of(&above, "2/3") < top, "over the frame, whose top is {top}: {above}");
}

/// Notation 3.1 (#963): a construction shown with a hole stays its block when an agent writes the constant, until
/// `view.set_state` folds it, which does nothing while a hole is there; a `match` that takes its name is in its tabs.
#[test]
fn a_construction_shown_with_a_hole_stays_open_until_it_is_folded() {
    let (mut session, _) = session();
    ok(&mut session, "file.write", json!({ "path": "Pair.lct", "text": "labcraft 1\n\ntype Pair = struct { of: [f64], on: bool }\n" }));
    let write = |session: &mut Session, value: &str| {
        let text = format!("labcraft 1\n\nfn made(x: bool) -> (p: Pair) {{\n    p = {value}\n}}\n");
        ok(session, "file.write", json!({ "path": "made.lcf", "text": text }));
        ok(session, "view.show_function", json!({ "function": "made" }));
        session.view().main.drawing.clone().unwrap().placed[0].folded
    };
    let (holed, full) = ("Pair { of: [1.0, ?], on: true }", "Pair { of: [1.0, 2.0], on: true }");
    ok(&mut session, "view.open", json!({ "folder": "." }));
    assert_eq!(write(&mut session, full), Some(true), "complete from the start");
    assert_eq!(write(&mut session, holed), None, "nothing to fold");
    ok(&mut session, "view.set_state", json!({ "function": "made", "state": { "unfolded": { "p": false } } }));
    assert_eq!(write(&mut session, full), Some(false), "the hole filled");
    let tabs = "match x {\n        true => {\n            q = Pair { of: [1.0], on: true }\n            yield q\n        }\n        false => {\n            q = Pair { of: [2.0], on: true }\n            yield q\n        }\n    }";
    write(&mut session, tabs);
    let drawing = session.view().main.drawing.clone().unwrap();
    let shown: Vec<_> = drawing.arms.iter().map(|arms| arms.structure.as_str()).collect();
    assert_eq!(shown, ["p", "p"], "its two arms in tabs");
    assert_eq!(write(&mut session, full), Some(false));
    ok(&mut session, "view.set_state", json!({ "function": "made", "state": { "unfolded": { "p": false } } }));
    assert_eq!(write(&mut session, full), Some(true), "folded");
    write(&mut session, holed);
    ok(&mut session, "view.open", json!({ "folder": "." }));
    assert_eq!(write(&mut session, full), Some(true), "opened again");
}

/// Picks by `x`: `0` takes the first arm (worked out by hand from spec 6.2).
const PICK: &str = "labcraft 1\n\nuse core\n\nfn pick(x: i32) -> (y: f64) {\n    y = match x {\n        0 => yield 1.0\n        _ => {\n            \
                    z = core.add(2.0, 0.5)\n            yield z\n        }\n    }\n}\n";

#[test]
fn a_tab_picked_gives_way_to_the_arm_the_run_took_when_another_trace_arrives() {
    let (mut session, counting) = session();
    counting.memory.put("/p/pick.lcf", PICK);
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_function", json!({ "function": "pick" }));
    let report = ok(&mut session, "run.start", json!({ "function": "pick", "args": { "x": 0 } }));
    assert_eq!(report["status"], "ok", "{report}");
    session.look_at_trace();
    let taken = session.view().main.overlay.clone().unwrap().taken.clone();
    let (structure, arm) = taken.iter().next().map(|(structure, arm)| (structure.clone(), *arm)).unwrap();
    assert_eq!(arm, 0, "the first arm");
    assert_eq!(session.view().main.arms.get(&structure), Some(&0), "shown by default");
    // The developer picks the other tab: it wins, and stays when another function is shown and this one again.
    ok(&mut session, "view.set_state", json!({ "function": "pick", "state": { "arms": { structure.as_str(): 1 } } }));
    assert_eq!(session.view().main.arms.get(&structure), Some(&1));
    ok(&mut session, "view.show_function", json!({ "function": "double" }));
    session.look_at_trace();
    ok(&mut session, "view.show_function", json!({ "function": "pick" }));
    session.look_at_trace();
    assert_eq!(session.view().main.arms.get(&structure), Some(&1), "no new trace: the pick stays");
    // Another run, which takes the first arm again: the pick gives way to it.
    let report = ok(&mut session, "run.start", json!({ "function": "pick", "args": { "x": 0 } }));
    assert_eq!(report["status"], "ok", "{report}");
    session.look_at_trace();
    assert_eq!(session.view().main.arms.get(&structure), Some(&0), "a new trace: the arm the run took");
}

/// Close others, Close to the right, Close all and a tab moved (ide.md 3, commands.md 6.7): the tabs of the window of the
/// project; the tab named is shown when the tab shown went; a detached window stays. Expected values worked out by hand
/// from commands.md 6.7.
#[test]
fn close_others_to_the_right_and_all_and_move_tab_keep_the_tabs_of_the_window_of_the_project() {
    let (mut session, counting) = session();
    for name in ["b", "c", "d"] {
        counting.memory.put(format!("/p/{name}.lcf"), MAIN.replace("double", name));
    }
    session.with_window();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    let open_all = |session: &mut Session| {
        for name in ["b", "c", "d", "double"] {
            ok(session, "view.show_function", json!({ "function": name }));
        }
    };
    open_all(&mut session);
    assert_eq!(session.view().opened, ["b", "c", "d", "double"]);
    // Others: `c` stays, and is shown since `double`, shown, went.
    assert_eq!(ok(&mut session, "view.close_others", json!({ "function": "c" })), json!({ "shown": "c" }));
    assert_eq!(session.view().opened, ["c"]);
    // All: none is shown.
    assert_eq!(ok(&mut session, "view.close_all", json!({})), json!({ "shown": null }));
    assert!(session.view().opened.is_empty());
    // To the right of `c`, with `b` shown: `b` stays shown.
    open_all(&mut session);
    ok(&mut session, "view.show_function", json!({ "function": "b" }));
    assert_eq!(ok(&mut session, "view.close_to_the_right", json!({ "function": "c" })), json!({ "shown": "b" }));
    assert_eq!(session.view().opened, ["b", "c"]);
    // To the right of `b`, with `c` shown: `b` is shown.
    ok(&mut session, "view.show_function", json!({ "function": "c" }));
    assert_eq!(ok(&mut session, "view.close_to_the_right", json!({ "function": "b" })), json!({ "shown": "b" }));
    assert_eq!(session.view().opened, ["b"]);
    // A detached window is not among them.
    ok(&mut session, "view.show_function", json!({ "function": "d" }));
    ok(&mut session, "view.detach", json!({ "function": "d" }));
    assert_eq!(error(&mut session, "view.close_others", json!({ "function": "d" })).code, "params.invalid");
    assert_eq!(ok(&mut session, "view.close_all", json!({})), json!({ "shown": null }));
    assert!(session.view().opened.is_empty() && session.view().main.drawing.is_none());
    assert!(session.view().is_detached("d"));
    assert_eq!(error(&mut session, "view.close_to_the_right", json!({ "function": "b" })).code, "params.invalid");
    // A tab moved: the tabs between move by one, the tab shown stays shown; a place past the last tab is refused.
    open_all(&mut session);
    assert_eq!(session.view().opened, ["b", "c", "double"]);
    assert_eq!(ok(&mut session, "view.move_tab", json!({ "function": "double", "to": 0 })), json!({ "before": 2 }));
    assert_eq!(session.view().opened, ["double", "b", "c"]);
    assert_eq!(session.view().main.function.as_deref(), Some("double"));
    assert_eq!(ok(&mut session, "view.move_tab", json!({ "function": "b", "to": 2 })), json!({ "before": 1 }));
    assert_eq!(session.view().opened, ["double", "c", "b"]);
    assert_eq!(error(&mut session, "view.move_tab", json!({ "function": "b", "to": 3 })).code, "params.invalid");
    assert_eq!(error(&mut session, "view.move_tab", json!({ "function": "d", "to": 0 })).code, "params.invalid", "detached");
    // An attached agent: the window's alone.
    let agent = crate::Author::Agent("claude".to_owned());
    for id in ["view.close_others", "view.close_to_the_right", "view.close_all", "view.move_tab"] {
        assert_eq!(session.execute_as(&agent, id, &json!({})).unwrap_err().code, "agent.not_allowed", "{id}");
    }
}

/// The commands of the window (commands.md 6.7, "The window"): enabled only in a session that a window shows; the view
/// of a tab, the preview, closing a tab, the selection and the workspace, in what `view.get_state` returns.
#[test]
fn the_commands_of_the_window_keep_the_tabs_their_views_and_the_selection() {
    let (mut session, counting) = session();
    counting.memory.put("/p/b.lcf", MAIN.replace("double", "b"));
    counting.memory.put("/p/c.lcf", MAIN.replace("double", "c"));
    // Without a window, as in `labcraft-cli` and the MCP server alone.
    let headless = error(&mut session, "view.get_state", json!({}));
    assert_eq!(headless.code, "command.not_enabled");
    assert!(headless.message.contains("no window") || headless.message.contains("have none"), "{}", headless.message);
    session.with_window();
    // A project is opened by the app, and the layout of the panels is the window's.
    for (id, params) in [
        ("project.open", json!({ "folder": "/q" })),
        ("project.download", json!({})),
        ("view.toggle_panel", json!({ "panel": "run" })),
        ("view.move_panel", json!({ "panel": "run", "area": "left" })),
        ("view.toggle_area", json!({ "area": "left" })),
        ("view.toggle_icon", json!({ "panel": "run" })),
        ("view.collapse_project", json!({})),
        ("view.show_in_project", json!({})),
        ("view.toggle_help", json!({})),
        ("view.reset_bar", json!({})),
        ("view.reset_layout", json!({})),
    ] {
        assert_eq!(error(&mut session, id, params).code, "command.not_enabled", "{id}");
    }
    assert_eq!(error(&mut session, "view.detach", json!({ "function": "b" })).code, "params.invalid", "no folder is open");
    ok(&mut session, "view.open", json!({ "folder": "." }));
    let state = ok(&mut session, "view.get_state", json!({}));
    assert_eq!(
        state,
        json!({ "windows": [{ "tabs": [{ "kind": "function", "function": "b", "file": "b.lcf", "view": "diagram", "split": null, "divider": null }],
                "shown": 0, "selection": { "nodes": [], "wires": [], "terminals": [], "elements": [] }, "zoom": null }], "operator": null, "gesture": null, "truncated": false })
    );
    // A preview takes the place of the preview before it; shown without `preview`, it stays.
    ok(&mut session, "view.show_function", json!({ "function": "c", "preview": true }));
    ok(&mut session, "view.show_function", json!({ "function": "double", "preview": true }));
    assert_eq!((session.view().opened.clone(), session.view().preview.clone()), (vec![tab("b"), tab("double")], Some(tab("double"))));
    ok(&mut session, "view.show_function", json!({ "function": "double" }));
    assert_eq!(session.view().preview, None);
    ok(&mut session, "view.show_function", json!({ "function": "c", "preview": true }));
    assert_eq!(session.view().opened, ["b", "double", "c"]);
    // The view of a tab, and its split: `text` beside `diagram`, `block` or `panel`, or `panel` beside `diagram` (commands.md 9).
    assert_eq!(
        ok(&mut session, "view.set_view", json!({ "function": "c", "view": "text", "split": "diagram" })),
        json!({ "before": { "view": "diagram", "split": null, "divider": null } })
    );
    // `panel` beside `text`, and the diagram beside the panel: both are accepted now that M3 shipped (0.6.0).
    assert_eq!(
        ok(&mut session, "view.set_view", json!({ "function": "c", "view": "text", "split": "panel" })),
        json!({ "before": { "view": "text", "split": "diagram", "divider": 0.5 } })
    );
    assert_eq!(
        ok(&mut session, "view.set_view", json!({ "function": "c", "view": "diagram", "split": "panel" })),
        json!({ "before": { "view": "text", "split": "panel", "divider": 0.5 } })
    );
    // Back to `text` beside `diagram`, as the rest of this test expects.
    assert_eq!(
        ok(&mut session, "view.set_view", json!({ "function": "c", "view": "text", "split": "diagram" })),
        json!({ "before": { "view": "diagram", "split": "panel", "divider": 0.5 } })
    );
    // Where the line of the split stands (ide.md 3, #627): the halves until it is moved; the same split asked again keeps
    // it, another split or one view starts at the halves again.
    let set = |session: &mut Session, params: Value| ok(session, "view.set_view", params)["before"]["divider"].clone();
    assert_eq!(set(&mut session, json!({ "function": "c", "view": "text", "split": "diagram", "divider": 0.25 })), json!(0.5));
    assert_eq!(set(&mut session, json!({ "function": "c", "view": "text", "split": "diagram" })), json!(0.25));
    assert_eq!(set(&mut session, json!({ "function": "c", "view": "text", "split": "block" })), json!(0.25));
    assert_eq!(set(&mut session, json!({ "function": "c", "view": "text", "split": "diagram" })), json!(0.5));
    assert_eq!(set(&mut session, json!({ "function": "c", "view": "text", "split": "diagram", "divider": 0.75 })), json!(0.5));
    assert_eq!(set(&mut session, json!({ "function": "c", "view": "text" })), json!(0.75));
    assert_eq!(set(&mut session, json!({ "function": "c", "view": "text", "split": "diagram" })), json!(null));
    for divider in [json!(0), json!(1), json!(-0.5), json!(1.5)] {
        let refused = error(&mut session, "view.set_view", json!({ "function": "c", "view": "text", "split": "diagram", "divider": divider }));
        assert_eq!((refused.code, refused.parameter.as_deref()), ("params.invalid", Some("divider")), "{divider}");
    }
    let alone = error(&mut session, "view.set_view", json!({ "function": "c", "view": "text", "divider": 0.5 }));
    assert_eq!((alone.code, alone.parameter.as_deref()), ("params.invalid", Some("divider")));
    for (view, split, code) in [
        ("diagram", "block", "params.invalid"),
        ("text", "text", "params.invalid"),
        ("panel", "block", "params.invalid"),
        ("block", "panel", "params.invalid"),
    ] {
        let refused = error(&mut session, "view.set_view", json!({ "function": "c", "view": view, "split": split }));
        assert_eq!(refused.code, code, "{view} {split}");
    }
    assert_eq!(error(&mut session, "view.set_view", json!({ "function": "nowhere", "view": "text" })).code, "params.invalid");
    // The selection of the function shown.
    assert_eq!(ok(&mut session, "view.select", json!({ "function": "c", "nodes": ["y"] })), json!({ "selected": 1 }));
    session.set_zoom("c", 1.5);
    let state = ok(&mut session, "view.get_state", json!({}));
    let window = &state["windows"][0];
    assert_eq!((&window["shown"], &window["tabs"][2]["view"], &window["tabs"][2]["split"]), (&json!(2), &json!("text"), &json!("diagram")));
    assert_eq!((&window["tabs"][2]["divider"], &window["tabs"][0]["divider"]), (&json!(0.5), &json!(null)));
    assert_eq!((&window["selection"]["nodes"], &window["zoom"]), (&json!(["y"]), &json!(1.5)));
    assert_eq!(error(&mut session, "view.select", json!({ "function": "c", "wires": [1] })).code, "params.invalid");
    // Closing the tab shown shows the next one, else the one before; its view and its selection go with it.
    assert_eq!(ok(&mut session, "view.close_function", json!({ "function": "c" })), json!({ "shown": "double" }));
    assert!(session.view().tabs.is_empty() && session.view().main.selection.is_empty());
    assert_eq!(ok(&mut session, "view.close_function", json!({ "function": "b" })), json!({ "shown": "double" }));
    assert_eq!(ok(&mut session, "view.close_function", json!({ "function": "double" })), json!({ "shown": null }));
    assert!(session.view().main.drawing.is_none());
    assert_eq!(error(&mut session, "view.close_function", json!({ "function": "double" })).code, "params.invalid");
    // The window has no modes (ide.md 6): no command sets one, and its state names none.
    assert_eq!(error(&mut session, "view.set_workspace", json!({ "workspace": "edit" })).code, "command.unknown");
    assert_eq!(ok(&mut session, "view.get_state", json!({})).get("workspace"), None);
}

/// After the review of 1a (decisions of the owner, 2026-11-16): an agent only reads the window, the selection names what
/// the function shown has, a preview replaced takes its selection with it, the default view is no entry of `tabs`.
#[test]
fn the_window_refuses_an_agent_and_a_selection_of_nothing() {
    let (mut session, counting) = session();
    counting.memory.put("/p/b.lcf", MAIN.replace("double", "b"));
    counting.memory.put("/p/c.lcf", MAIN.replace("double", "c"));
    session.with_window();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_function", json!({ "function": "double" }));
    // An agent attached to the IDE reads the window, and changes nothing of what it shows (ide.md 8).
    let agent = crate::Author::Agent("claude-code".to_owned());
    assert!(session.execute_as(&agent, "view.get_state", &json!({})).is_ok());
    for (id, params) in [
        ("view.select", json!({ "function": "double", "nodes": ["y"] })),
        ("view.set_view", json!({ "function": "double", "view": "text" })),
        ("view.close_function", json!({ "function": "double" })),
        // Those the window runs itself too: an agent never changes its own policy, nor disconnects another (#298).
        ("agents.disconnect", json!({ "agent": "cursor" })),
        ("agents.set_policy", json!({ "policy": "all", "keep": true })),
        // Nor answers the question about what its own run reaches (mcp.md 6; #239).
        ("agents.answer_consent", json!({ "question": 1, "answer": "window" })),
        // Nor chooses the project it works on (mcp.md 6; #303).
        ("agents.answer_project", json!({ "question": 1, "answer": "here", "keep": true })),
        ("project.open", json!({ "folder": "/q" })),
    ] {
        let refused = session.execute_as(&agent, id, &params).unwrap_err();
        assert_eq!(refused.code, "agent.not_allowed", "{id}");
    }
    assert_eq!(session.view().opened, ["b", "double"], "nothing changed");
    // `y` is the line of `double`, `x` its input, `x -> y` the wire into it (MAIN).
    let selected = json!({ "function": "double", "nodes": ["y"], "wires": ["x -> y"], "terminals": ["input x", "output y"] });
    assert_eq!(ok(&mut session, "view.select", selected), json!({ "selected": 4 }));
    for (params, code, parameter) in [
        (json!({ "function": "b", "nodes": ["y"] }), "params.invalid", "function"),
        (json!({ "function": "double", "nodes": ["z"] }), "edit.unknown", "nodes"),
        (json!({ "function": "double", "wires": ["y -> x"] }), "edit.unknown", "wires"),
        (json!({ "function": "double", "terminals": ["input y"] }), "edit.unknown", "terminals"),
    ] {
        let refused = error(&mut session, "view.select", params.clone());
        assert_eq!((refused.code, refused.parameter.as_deref()), (code, Some(parameter)), "{params}");
    }
    // Over 1,000 items, the list that passes the bound is named.
    let many: Vec<String> = (0..1_001).map(|at| format!("v{at} -> y")).collect();
    let refused = error(&mut session, "view.select", json!({ "function": "double", "nodes": ["y"], "wires": many }));
    assert_eq!(refused.parameter.as_deref(), Some("wires"));
    // The default view is no entry of `tabs`.
    ok(&mut session, "view.set_view", json!({ "function": "double", "view": "text" }));
    ok(&mut session, "view.set_view", json!({ "function": "double", "view": "diagram" }));
    assert!(session.view().tabs.is_empty());
    // A preview replaced takes its selection with it.
    ok(&mut session, "view.close_function", json!({ "function": "double" }));
    ok(&mut session, "view.show_function", json!({ "function": "double", "preview": true }));
    ok(&mut session, "view.select", json!({ "function": "double", "nodes": ["y"] }));
    ok(&mut session, "view.show_function", json!({ "function": "c", "preview": true }));
    assert!(session.view().main.selection.is_empty());
    assert_eq!(session.view().opened, ["b", "c"]);
}

/// A node is also named by its line, `@N` (commands.md 9.2; decision of the owner, 2026-11-17), for a node with no name
/// or a name of several arms; it leaves the selection when its file changes, since the line may be another node's then.
#[test]
fn a_node_named_by_its_line_is_selected_and_leaves_the_selection_when_its_file_changes() {
    let (mut session, _) = session();
    session.with_window();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_function", json!({ "function": "double" }));
    // `y = core.mul(x, 2)` starts on line 8 of MAIN, by hand; `x` reaches it by one wire.
    let selected = json!({ "function": "double", "nodes": ["@8", "y"], "wires": ["x -> @8"] });
    assert_eq!(ok(&mut session, "view.select", selected), json!({ "selected": 3 }));
    for wrong in ["@9", "@0"] {
        let refused = error(&mut session, "view.select", json!({ "function": "double", "nodes": [wrong] }));
        assert_eq!((refused.code, refused.parameter.as_deref()), ("edit.unknown", Some("nodes")), "{wrong}");
    }
    // A line after it leaves its line to it: it stays selected, its key the same (by hand: `y` is still on line 8).
    let after = MAIN.replace(
        "    y = core.mul(x, 2)
",
        "    y = core.mul(x, 2)
    k = core.add(y, 1)
",
    );
    ok(&mut session, "file.write", json!({ "path": "double.lcf", "text": after }));
    // The view is drawn again when the app says that files changed, as its watch does.
    session.files_changed();
    assert_eq!(session.view().main.selection.nodes, ["@8", "y"]);
    // A line above it moves it to line 9: `@8` names another node now, so it leaves, with the wire into it.
    let above = after.replace(
        "fn double(x: f64) -> (y: f64) {
",
        "fn double(x: f64) -> (y: f64) {
    m = core.add(x, 1)
",
    );
    ok(&mut session, "file.write", json!({ "path": "double.lcf", "text": above }));
    session.files_changed();
    let selection = session.view().main.selection.clone();
    assert_eq!((selection.nodes.as_slice(), selection.wires.len()), (["y".to_owned()].as_slice(), 0));
}

/// The selection holds elements of the panel (spec 10; decision of the owner, 2026-12-05): named as `panel.*` names them,
/// counted with the others, returned by `view.get_state`; an element that the file no longer has, renamed or deleted,
/// leaves the selection (it does not follow a rename: a node does not either).
#[test]
fn an_element_of_the_panel_is_selected_and_leaves_the_selection_when_it_is_gone() {
    let (mut session, counting) = session();
    counting
        .memory
        .put("/p/g.lcf", "labcraft 1\n\nfn g(x: f64) -> (y: f64) {\n    y = x\n}\n\npanel {\n    control x: numeric\n    indicator led: led\n}\n");
    session.with_window();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_function", json!({ "function": "g" }));
    // By hand: two elements and the node `y` make three items.
    let selected = json!({ "function": "g", "nodes": ["y"], "elements": ["x", "led"] });
    assert_eq!(ok(&mut session, "view.select", selected), json!({ "selected": 3 }));
    let state = ok(&mut session, "view.get_state", json!({}));
    assert_eq!(state["windows"][0]["selection"], json!({ "nodes": ["y"], "wires": [], "terminals": [], "elements": ["x", "led"] }));
    // An element that the panel lacks is `edit.unknown`, on `elements`; a name that is not a text is `params.invalid`.
    let refused = error(&mut session, "view.select", json!({ "function": "g", "elements": ["ghost"] }));
    assert_eq!((refused.code, refused.parameter.as_deref()), ("edit.unknown", Some("elements")));
    let refused = error(&mut session, "view.select", json!({ "function": "g", "elements": [1] }));
    assert_eq!((refused.code, refused.parameter.as_deref()), ("params.invalid", Some("elements[0]")));
    // The count of the bound holds the elements too: 1,001 names are refused, on the list that passes it.
    let many: Vec<String> = (0..1_001).map(|at| format!("e{at}")).collect();
    let refused = error(&mut session, "view.select", json!({ "function": "g", "elements": many }));
    assert_eq!((refused.code, refused.parameter.as_deref()), ("params.invalid", Some("elements")));
    // A function with no panel has no element.
    ok(&mut session, "view.show_function", json!({ "function": "double" }));
    let refused = error(&mut session, "view.select", json!({ "function": "double", "elements": ["x"] }));
    assert_eq!((refused.code, refused.parameter.as_deref()), ("edit.unknown", Some("elements")));
    ok(&mut session, "view.show_function", json!({ "function": "g" }));
    ok(&mut session, "view.select", json!({ "function": "g", "elements": ["x", "led"] }));
    // `led` is renamed: `led` is gone, and `lamp` was never selected, so only `x` stays.
    ok(&mut session, "panel.rename", json!({ "file": "g.lcf", "element": "led", "name": "lamp" }));
    session.files_changed();
    assert_eq!(session.view().main.selection.elements, ["x"]);
    // `lamp` is selected, then deleted: it leaves; `x` and the node stay.
    ok(&mut session, "view.select", json!({ "function": "g", "nodes": ["y"], "elements": ["x", "lamp"] }));
    ok(&mut session, "panel.delete", json!({ "file": "g.lcf", "elements": ["lamp"] }));
    session.files_changed();
    let selection = session.view().main.selection.clone();
    assert_eq!((selection.nodes.as_slice(), selection.elements.as_slice()), (["y".to_owned()].as_slice(), ["x".to_owned()].as_slice()));
    // Nothing selected clears it.
    ok(&mut session, "view.select", json!({ "function": "g" }));
    assert!(session.view().main.selection.is_empty());
}

/// Step 1b (ide.md 9; decisions of the owner, 2026-11-16): a tab detaches into a window of its own with what it shows,
/// each window has its drawing, its selection and its zoom, closing the window closes the tab, and it docks back.
#[test]
fn a_tab_detaches_into_a_window_of_its_own_and_docks_back() {
    let (mut session, counting) = session();
    counting.memory.put("/p/b.lcf", MAIN.replace("double", "b"));
    counting.memory.put("/p/c.lcf", MAIN.replace("double", "c"));
    session.with_window();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_function", json!({ "function": "c" }));
    ok(&mut session, "view.show_function", json!({ "function": "double" }));
    assert_eq!(session.view().opened, ["b", "c", "double"]);
    ok(&mut session, "view.select", json!({ "function": "double", "nodes": ["y"] }));
    session.set_zoom("double", 2.0);
    let drawing = session.view().main.drawing.clone().unwrap();
    // The tab shown takes its window with it: its drawing, its selection, its zoom; the project shows the one before it.
    assert_eq!(ok(&mut session, "view.detach", json!({ "function": "double" })), json!({ "shown": "c" }));
    let view = session.view();
    assert_eq!((view.opened.clone(), view.main.function.clone()), (vec![tab("b"), tab("c")], Some("c".to_owned())));
    let detached = view.window_of("double").unwrap();
    assert!(view.is_detached("double") && Arc::ptr_eq(detached.drawing.as_ref().unwrap(), &drawing));
    assert!(view.main.drawing.is_some() && view.main.selection.is_empty());
    // The zoom is that of the canvas of each function: the project, which shows `c` now, has none until it gives one.
    let state = ok(&mut session, "view.get_state", json!({}));
    assert_eq!(state["windows"][0]["zoom"], Value::Null);
    session.set_zoom("c", 0.5);
    let state = ok(&mut session, "view.get_state", json!({}));
    assert_eq!((&state["windows"][0]["zoom"], state["windows"].as_array().map(Vec::len)), (&json!(0.5), Some(2)));
    assert_eq!(
        state["windows"][1],
        json!({ "tabs": [{ "kind": "function", "function": "double", "file": "double.lcf", "view": "diagram", "split": null, "divider": null }], "shown": 0,
                "selection": { "nodes": ["y"], "wires": [], "terminals": [], "elements": [] }, "zoom": 2.0 })
    );
    // Detached again, it stays; a function without a tab, or unknown, is refused.
    assert_eq!(ok(&mut session, "view.detach", json!({ "function": "double" })), json!({ "shown": "c" }));
    assert_eq!(error(&mut session, "view.detach", json!({ "function": "nowhere" })).code, "params.invalid");
    // A tab that is not shown gets a window of its own, drawn there; the project keeps the one it shows.
    assert_eq!(ok(&mut session, "view.detach", json!({ "function": "b" })), json!({ "shown": "c" }));
    assert!(session.view().window_of("b").is_some_and(|window| window.drawing.is_some()));
    assert_eq!(session.view().opened, ["c"]);
    // Each window has its selection; the view of a detached tab is set as any.
    ok(&mut session, "view.select", json!({ "function": "b", "nodes": ["y"] }));
    ok(&mut session, "view.select", json!({ "function": "c", "terminals": ["input x"] }));
    assert_eq!(session.view().window_of("b").map(|window| window.selection.nodes.clone()), Some(vec!["y".to_owned()]));
    ok(&mut session, "view.set_view", json!({ "function": "b", "view": "text" }));
    // Shown again, a detached function stays in its window and opens no tab.
    ok(&mut session, "view.show_function", json!({ "function": "b" }));
    assert_eq!((session.view().opened.clone(), session.view().main.function.clone()), (vec![tab("c")], Some("c".to_owned())));
    // The trace of a window is named by its function; a function in no window is refused.
    assert!(session.execute("view.open_trace", &json!({ "function": "b" })).is_ok());
    assert_eq!(error(&mut session, "view.open_trace", json!({ "function": "nowhere" })).code, "params.invalid");
    // Closing a detached window closes its tab, with its view.
    assert_eq!(ok(&mut session, "view.close_function", json!({ "function": "b" })), json!({ "shown": "c" }));
    assert!(!session.view().is_detached("b") && session.view().tabs.is_empty());
    // Docked, it is the last tab, shown with what its window showed.
    assert_eq!(ok(&mut session, "view.dock", json!({ "function": "double" })), json!({ "shown": "double" }));
    let view = session.view();
    assert_eq!(view.opened, ["c", "double"]);
    assert!(view.detached.is_empty() && Arc::ptr_eq(view.main.drawing.as_ref().unwrap(), &drawing));
    assert_eq!(view.main.selection.nodes, ["y"]);
    assert_eq!(ok(&mut session, "view.dock", json!({ "function": "double" })), json!({ "shown": "double" }));
    assert_eq!(error(&mut session, "view.dock", json!({ "function": "b" })).code, "params.invalid");
    // A file gone closes the window that shows its function.
    ok(&mut session, "view.detach", json!({ "function": "c" }));
    counting.memory.remove_file(Path::new("/p/c.lcf")).unwrap();
    session.files_changed();
    assert!(session.view().detached.is_empty() && session.view().opened == ["double"]);
}

/// Every function in its window (#472; ide.md 9): the setting gives each tab its window, and each function opened after; the
/// previews share one; a tab docked stays a tab until it is closed; turned off, the windows stay. Expected values worked out
/// by hand from ide.md 9.
#[test]
fn every_function_opens_in_its_window_while_the_setting_is_on() {
    let (mut session, counting) = session();
    for name in ["b", "c", "d"] {
        counting.memory.put(format!("/p/{name}.lcf"), MAIN.replace("double", name));
    }
    counting.memory.put("/p/Volts.lct", "labcraft 1\n\ntype Volts = f64[V]\n");
    let set = |session: &mut Session, on: bool| {
        ok(session, "settings.set", json!({ "key": "view.functions_in_windows", "value": on }));
    };
    let windows = |session: &Session| -> Vec<String> {
        session.view().detached.iter().filter_map(crate::view::Shown::tab).map(|tab| tab.name().to_owned()).collect()
    };
    let drawn = |session: &Session| session.view().detached.iter().all(|window| window.type_file.is_some() || window.drawing.is_some());
    session.with_window();
    // Where the window opens no window of the system, as on the web, the setting changes nothing.
    ok(&mut session, "view.open", json!({ "folder": "." }));
    set(&mut session, true);
    assert_eq!((session.view().in_windows, session.view().opened.clone()), (false, vec![tab("b")]));
    set(&mut session, false);
    session.with_windows();
    ok(&mut session, "view.show_function", json!({ "function": "c" }));
    ok(&mut session, "view.show_function", json!({ "function": "d", "preview": true }));
    ok(&mut session, "view.show_function", json!({ "function": "b" }));
    let drawing = session.view().main.drawing.clone().unwrap();
    // On: every tab, the one shown last, with what it showed; the window of the project shows none.
    set(&mut session, true);
    let view = session.view();
    assert!(view.in_windows && view.opened.is_empty() && view.main.tab().is_none() && drawn(&session));
    assert_eq!(windows(&session), ["c", "d", "b"]);
    assert!(Arc::ptr_eq(session.view().window_of("b").unwrap().drawing.as_ref().unwrap(), &drawing));
    // None is a preview any more, and `preview` changes nothing: each function has a window that stays, a type too.
    assert_eq!(session.view().preview, None);
    let shown = ok(&mut session, "view.show_function", json!({ "function": "double", "preview": true }));
    assert_eq!(shown["function"], "double", "its entry of `diagrams`");
    ok(&mut session, "view.show_file", json!({ "file": "Volts.lct", "preview": true }));
    assert_eq!((windows(&session).join(" "), drawn(&session), session.view().preview.clone()), ("c d b double Volts.lct".to_owned(), true, None));
    // Each has a number of its own.
    let numbers: Vec<u64> = session.view().detached.iter().map(|window| window.window).collect();
    assert!(numbers.iter().all(|number| *number != 0 && numbers.iter().filter(|other| *other == number).count() == 1), "{numbers:?}");
    for function in ["d", "double"] {
        ok(&mut session, "view.close_function", json!({ "function": function }));
    }
    // While it is on, none is docked alone, nor all of them.
    for (id, params) in [("view.dock", json!({ "function": "b" })), ("view.dock_all", json!({}))] {
        assert_eq!(error(&mut session, id, params).code, "command.not_enabled", "{id}");
    }
    assert_eq!((session.view().opened.len(), windows(&session).join(" ")), (0, "c b Volts.lct".to_owned()));
    // Off: every window is a tab again, in their order, the last one shown with its drawing.
    ok(&mut session, "view.show_function", json!({ "function": "d" }));
    let drawing = session.view().window_of("d").unwrap().drawing.clone().unwrap();
    set(&mut session, false);
    let names = |session: &Session| session.view().opened.iter().map(|tab| tab.name().to_owned()).collect::<Vec<_>>();
    assert_eq!((names(&session).join(" "), windows(&session).len()), ("c b Volts.lct d".to_owned(), 0));
    assert_eq!(session.view().main.tab(), Some(tab("d")));
    assert!(Arc::ptr_eq(session.view().main.drawing.as_ref().unwrap(), &drawing));
    // The window says where the user works: that one is shown, with what its window showed.
    set(&mut session, true);
    ok(&mut session, "view.select", json!({ "function": "b", "nodes": ["y"] }));
    let selected = session.view().window_of("b").unwrap().selection.clone();
    assert!(!selected.is_empty());
    session.set_working(Some(tab("b")));
    set(&mut session, false);
    assert_eq!((session.view().main.tab(), session.view().main.selection.clone()), (Some(tab("b")), selected));
    ok(&mut session, "view.show_function", json!({ "function": "d" }));
    // `view.dock_all` does the same without the mode; the tab shown stays shown.
    for function in ["b", "c"] {
        ok(&mut session, "view.detach", json!({ "function": function }));
    }
    assert_eq!(ok(&mut session, "view.dock_all", json!({})), json!({ "shown": "d" }));
    assert_eq!((names(&session).join(" "), windows(&session).len()), ("Volts.lct d b c".to_owned(), 0));
    assert_eq!(ok(&mut session, "view.dock_all", json!({})), json!({ "shown": "d" }), "none is left");
    // Opened again with the mode on: the first function in its window.
    set(&mut session, true);
    ok(&mut session, "view.open", json!({ "folder": "." }));
    assert_eq!((session.view().opened.len(), windows(&session)), (0, vec!["b".to_owned()]));
    assert!(drawn(&session));
}

/// The tab of a type (#360, #277; ide.md 3): `view.show_file` opens it on its form, the view `type`, or on `text` when its
/// file does not read; the view chosen stays while the tab is open; the commands of the window name it by its file, and it
/// closes when its file goes. Expected values worked out by hand from commands.md 6.7 and 9.11.
#[test]
fn a_type_opens_in_a_tab_of_its_own_named_by_its_file() {
    use crate::view::Opened;
    let (mut session, counting) = session();
    counting.memory.put("/p/Volts.lct", "labcraft 1\n\ntype Volts = f64[V]\n");
    counting.memory.put("/p/Other.lct", "labcraft 1\n\ntype Other = bool\n");
    session.with_window();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    let volts = || Opened::Type("Volts.lct".to_owned());
    let other = || Opened::Type("Other.lct".to_owned());
    // Shown: its tab after that of `double`, in the window of the project, with no drawing.
    assert_eq!(ok(&mut session, "view.show_file", json!({ "file": "Volts.lct" })), json!({ "type": "Volts", "file": "Volts.lct" }));
    let view = session.view();
    assert_eq!(view.opened, [tab("double"), volts()]);
    assert_eq!((view.main.function.as_deref(), view.main.type_file.as_deref()), (None, Some("Volts.lct")));
    assert!(view.main.drawing.is_none());
    let state = ok(&mut session, "view.get_state", json!({}));
    assert_eq!(
        state["windows"][0]["tabs"][1],
        json!({ "kind": "type", "function": null, "file": "Volts.lct", "view": "type", "split": null, "divider": null })
    );
    assert_eq!(state["windows"][0]["shown"], 1);
    // Its views are `type` and `text`, without a split.
    let refused = error(&mut session, "view.set_view", json!({ "file": "Volts.lct", "view": "diagram" }));
    assert_eq!((refused.code, refused.parameter.as_deref()), ("params.invalid", Some("view")));
    let refused = error(&mut session, "view.set_view", json!({ "file": "Volts.lct", "view": "text", "split": "diagram" }));
    assert_eq!((refused.code, refused.parameter.as_deref()), ("params.invalid", Some("split")));
    let refused = error(&mut session, "view.set_view", json!({ "file": "Volts.lct", "view": "type", "split": "text" }));
    assert_eq!((refused.code, refused.parameter.as_deref()), ("params.invalid", Some("split")));
    let before = json!({ "before": { "view": "type", "split": null, "divider": null } });
    assert_eq!(ok(&mut session, "view.set_view", json!({ "file": "Volts.lct", "view": "text" })), before);
    let state = ok(&mut session, "view.get_state", json!({}));
    assert_eq!(state["windows"][0]["tabs"][1]["view"], "text");
    // A function has no view `type`.
    let refused = error(&mut session, "view.set_view", json!({ "function": "double", "view": "type" }));
    assert_eq!((refused.code, refused.parameter.as_deref()), ("params.invalid", Some("view")));
    // A tab is named by `function` or by `file`, never both; a file of no function and no type is refused.
    let both = error(&mut session, "view.set_view", json!({ "function": "double", "file": "Volts.lct", "view": "text" }));
    assert_eq!(both.code, "params.invalid");
    assert_eq!(error(&mut session, "view.show_file", json!({ "file": "Nowhere.lct" })).code, "params.invalid");
    // The file of a function shows the function, in the tab it has.
    ok(&mut session, "view.show_file", json!({ "file": "double.lcf" }));
    assert_eq!((session.view().main.function.as_deref(), session.view().opened.len()), (Some("double"), 2));
    // In preview, the next preview takes its place (ide.md 3).
    ok(&mut session, "view.show_file", json!({ "file": "Other.lct", "preview": true }));
    assert_eq!((session.view().opened.clone(), session.view().preview.clone()), (vec![tab("double"), volts(), other()], Some(other())));
    // Detached and docked back, by its file: the last tab, shown.
    assert_eq!(ok(&mut session, "view.detach", json!({ "file": "Volts.lct" })), json!({ "shown": null }));
    let view = session.view();
    assert_eq!(view.opened, [tab("double"), other()]);
    assert_eq!(view.detached.iter().map(|shown| shown.type_file.as_deref()).collect::<Vec<_>>(), [Some("Volts.lct")]);
    assert!(view.has_type_tab("Volts.lct"));
    ok(&mut session, "view.dock", json!({ "file": "Volts.lct" }));
    let view = session.view();
    assert_eq!((view.opened.clone(), view.main.type_file.clone()), (vec![tab("double"), other(), volts()], Some("Volts.lct".to_owned())));
    assert!(view.detached.is_empty());
    // The view chosen went with it into its window and back.
    let state = ok(&mut session, "view.get_state", json!({}));
    assert_eq!(state["windows"][0]["tabs"][2]["view"], "text");
    // Closed by its file: `Other` was not shown, `Volts` stays shown.
    assert_eq!(ok(&mut session, "view.close_function", json!({ "file": "Other.lct" })), json!({ "shown": null }));
    assert_eq!(session.view().opened, [tab("double"), volts()]);
    // Closed and opened again, it opens on its form.
    ok(&mut session, "view.close_function", json!({ "file": "Volts.lct" }));
    ok(&mut session, "view.show_file", json!({ "file": "Volts.lct" }));
    let state = ok(&mut session, "view.get_state", json!({}));
    assert_eq!(state["windows"][0]["tabs"][1]["view"], "type");
    // A text that does not read keeps its tab, named after its file, so that its errors can be fixed there.
    counting.memory.put("/p/Volts.lct", "labcraft 1\n\ntype Volts =\n");
    session.files_changed();
    assert_eq!(session.view().opened, [tab("double"), volts()]);
    assert!(session.view().types.iter().any(|listed| listed.name == "Volts" && listed.file == "Volts.lct"));
    counting.memory.put("/p/Broken.lct", "labcraft 1\n\ntype\n");
    session.files_changed();
    assert_eq!(ok(&mut session, "view.show_file", json!({ "file": "Broken.lct" })), json!({ "type": "Broken", "file": "Broken.lct" }));
    // A file that does not read opens on its text.
    let state = ok(&mut session, "view.get_state", json!({}));
    assert_eq!(
        state["windows"][0]["tabs"][2],
        json!({ "kind": "type", "function": null, "file": "Broken.lct", "view": "text", "split": null, "divider": null })
    );
    // Fixed there, it stays on its text, which the user is typing in; it opens again on its form.
    counting.memory.put("/p/Broken.lct", "labcraft 1\n\ntype Broken = struct { x: f64 }\n");
    session.files_changed();
    assert_eq!(ok(&mut session, "view.get_state", json!({}))["windows"][0]["tabs"][2]["view"], "text");
    ok(&mut session, "view.close_function", json!({ "file": "Broken.lct" }));
    ok(&mut session, "view.show_file", json!({ "file": "Broken.lct" }));
    assert_eq!(ok(&mut session, "view.get_state", json!({}))["windows"][0]["tabs"][2]["view"], "type");
    ok(&mut session, "view.close_function", json!({ "file": "Broken.lct" }));
    // Its file gone, its tab closes, and the window of the project shows the first tab left.
    counting.memory.remove_file(Path::new("/p/Volts.lct")).unwrap();
    session.files_changed();
    let view = session.view();
    assert_eq!((view.opened.clone(), view.main.function.as_deref(), view.main.type_file.as_deref()), (vec![tab("double")], Some("double"), None));
}

/// commands.md 9.7: a change of a setting of the project keeps the comments of the file; a reset keeps the one above the key.
#[test]
fn a_setting_of_the_project_changed_or_reset_keeps_its_comments() {
    let memory = Arc::new(project());
    memory.put("/p/.labcraft/config.toml", "[editor]\n# the rule of the team\ndrag_pans = true # on\ndrag_between_frames = \"stay\"\n");
    let mut session = session_on(memory.clone());
    let file = || String::from_utf8(memory.get("/p/.labcraft/config.toml").unwrap()).unwrap();
    ok(&mut session, "settings.set", json!({ "key": "editor.drag_pans", "value": false, "scope": "project" }));
    assert_eq!(file(), "[editor]\n# the rule of the team\ndrag_pans = false # on\ndrag_between_frames = \"stay\"\n");
    ok(&mut session, "settings.set", json!({ "key": "editor.drag_pans", "value": null, "scope": "project" }));
    assert_eq!(file(), "[editor]\n# the rule of the team\ndrag_between_frames = \"stay\"\n");
}

/// `settings.get` and `settings.set` (commands.md 9.7): the project first for a key it may hold, `null` takes a key out,
/// a key of the user is refused to the project, and the project's file keeps what else it holds.
#[test]
fn the_settings_of_the_project_win_and_are_written_key_by_key() {
    let memory = Arc::new(project());
    memory.put("/p/.labcraft/config.toml", "# the team\n[editor]\ndrag_pans = true\n[appearance]\ntheme = \"dark\"\n");
    let mut session = session_on(memory.clone());
    let mut user = serde_json::Map::new();
    user.insert("editor.drag_pans".to_owned(), json!(false));
    user.insert("appearance.theme".to_owned(), json!("light"));
    session.set_user_settings(&user);
    let got = ok(&mut session, "settings.get", json!({ "key": "editor.drag_pans" }));
    assert_eq!(got, json!({ "settings": [{ "key": "editor.drag_pans", "value": true, "from": "project", "project": true }] }));
    // The theme is the user's: a project's file that writes it is not read.
    let got = ok(&mut session, "settings.get", json!({ "key": "appearance.theme" }));
    assert_eq!(got["settings"][0]["from"], "user");
    let all = ok(&mut session, "settings.get", json!({}));
    assert_eq!(all["settings"].as_array().map(Vec::len), Some(crate::settings::KEYS.len()));
    assert_eq!(all["settings"][0]["key"], "appearance.theme", "in the order of the table");
    let set = ok(&mut session, "settings.set", json!({ "key": "editor.fix_every_node", "value": true, "scope": "project" }));
    assert_eq!(set, json!({ "before": null, "scope": "project" }));
    let text = String::from_utf8(memory.get("/p/.labcraft/config.toml").unwrap()).unwrap();
    assert!(text.starts_with("# the team\n[editor]\ndrag_pans = true\n"), "{text}");
    assert!(text.contains("fix_every_node = true"), "{text}");
    assert_eq!(memory.get("/p/.labcraft/.gitignore").as_deref(), Some(crate::runs::LABCRAFT_GITIGNORE), "git sees `config.toml`");
    let reset = ok(&mut session, "settings.set", json!({ "key": "editor.drag_pans", "value": null, "scope": "project" }));
    assert_eq!(reset["before"], true);
    let text = String::from_utf8(memory.get("/p/.labcraft/config.toml").unwrap()).unwrap();
    assert!(!text.contains("drag_pans"), "{text}");
    assert_eq!(ok(&mut session, "settings.get", json!({ "key": "editor.drag_pans" }))["settings"][0]["from"], "user");
    assert!(session.view().settings.values().fix_every_node, "published");
    let refused = error(&mut session, "settings.set", json!({ "key": "appearance.theme", "value": "dark", "scope": "project" }));
    assert_eq!((refused.code, refused.parameter.as_deref()), ("params.invalid", Some("scope")));
    assert_eq!(error(&mut session, "settings.set", json!({ "key": "editor.drag_pans", "value": "yes" })).code, "params.invalid");
    let unknown = error(&mut session, "settings.get", json!({ "key": "editor.drag_pan" }));
    assert_eq!((unknown.code, unknown.expected.as_slice()), ("params.invalid", ["editor.drag_pans".to_owned()].as_slice()));
}

/// A key of the user changes the store of the user only, which the host keeps: a host that cannot write it changes
/// nothing (`file.unwritable`).
#[test]
fn a_key_of_the_user_is_kept_by_the_host_or_not_changed() {
    let memory = Arc::new(project());
    let mut session = session_on(memory.clone());
    let kept = Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = kept.clone();
    session.on_user_settings(Box::new(move |_, keys| {
        seen.lock().unwrap().push(keys.clone());
        if keys.contains_key("run.record_values") { Err(crate::CommandError::new("file.unwritable", "the disk is full")) } else { Ok(()) }
    }));
    let set = ok(&mut session, "settings.set", json!({ "key": "appearance.block_fill", "value": "neutral" }));
    assert_eq!(set, json!({ "before": null, "scope": "user" }));
    assert_eq!(kept.lock().unwrap().last().and_then(|keys| keys.get("appearance.block_fill")), Some(&json!("neutral")));
    assert!(memory.get("/p/.labcraft/config.toml").is_none(), "the project's store is not written");
    let failed = error(&mut session, "settings.set", json!({ "key": "run.record_values", "value": true }));
    assert_eq!(failed.code, "file.unwritable");
    assert_eq!(ok(&mut session, "settings.get", json!({ "key": "run.record_values" }))["settings"][0]["from"], "default");
    assert!(session.view().settings.values().neutral_blocks);
}

/// A write of the project's store reads its file again: what another process wrote meanwhile stays, and is read.
#[test]
fn a_project_file_changed_meanwhile_keeps_what_was_written() {
    let memory = Arc::new(project());
    let mut session = session_on(memory.clone());
    ok(&mut session, "settings.set", json!({ "key": "editor.drag_pans", "value": true, "scope": "project" }));
    memory.put("/p/.labcraft/config.toml", "[editor]\ndrag_pans = true\n# pulled\nautopatch = false\n");
    ok(&mut session, "settings.set", json!({ "key": "editor.into_wire", "value": false, "scope": "project" }));
    let text = memory.get("/p/.labcraft/config.toml").map(|bytes| String::from_utf8(bytes).unwrap()).unwrap();
    assert!(text.starts_with("[editor]\ndrag_pans = true\n# pulled\nautopatch = false\n"), "{text}");
    assert_eq!(ok(&mut session, "settings.get", json!({ "key": "editor.autopatch" }))["settings"][0]["from"], "project");
}

/// A session that does not follow the store of the user (the command line) draws with the defaults, and with the keys
/// its own commands set (commands.md 9.7).
#[test]
fn a_session_of_the_command_line_draws_without_the_keys_of_the_user() {
    let memory = Arc::new(project());
    let mut session = session_on(memory.clone());
    let user = serde_json::Map::from_iter([("view.standard_everywhere".to_owned(), json!(true))]);
    session.set_user_settings(&user);
    session.draw_without_user_settings();
    assert!(!session.view().standard_everywhere, "the store of the user is not followed");
    assert_eq!(ok(&mut session, "settings.get", json!({ "key": "view.standard_everywhere" }))["settings"][0]["from"], "user");
    ok(&mut session, "settings.set", json!({ "key": "view.standard_everywhere", "value": false }));
    ok(&mut session, "view.set_standard_view", json!({ "on": true }));
    assert!(session.view().standard_everywhere, "a key that a command of the session sets is followed");
}

/// A project's file that does not read gives no key and is not written over (commands.md 9.7).
#[test]
fn a_project_file_that_does_not_read_is_not_written_over() {
    let memory = Arc::new(project());
    memory.put("/p/.labcraft/config.toml", "[editor\ndrag_pans = true\n");
    let mut session = session_on(memory.clone());
    assert_eq!(ok(&mut session, "settings.get", json!({ "key": "editor.drag_pans" }))["settings"][0]["from"], "default");
    let refused = error(&mut session, "settings.set", json!({ "key": "editor.drag_pans", "value": true, "scope": "project" }));
    assert_eq!(refused.code, "file.unparsed");
    assert_eq!(memory.get("/p/.labcraft/config.toml").as_deref(), Some(&b"[editor\ndrag_pans = true\n"[..]));
}

/// #1009: why the project's file does not read is published, until the file is mended and read again, or written.
#[test]
fn a_project_file_that_does_not_read_says_why_until_it_is_mended() {
    let memory = Arc::new(project());
    let broken = |memory: &Arc<Memory>| {
        memory.put("/p/.labcraft/config.toml", "[editor");
        session_on(memory.clone())
    };
    let mut session = broken(&memory);
    assert!(session.view().settings.unread.is_some());
    assert!(!session.read_project_settings_again(), "it is as it was");
    memory.put("/p/.labcraft/config.toml", "[editor]\ndrag_pans = true\n");
    assert!(session.read_project_settings_again());
    assert_eq!(session.view().settings.unread, None);
    assert_eq!(ok(&mut session, "settings.get", json!({ "key": "editor.drag_pans" }))["settings"][0]["from"], "project");
    let mut session = broken(&memory);
    memory.put("/p/.labcraft/config.toml", "[editor]\ndrag_pans = true\n");
    ok(&mut session, "settings.set", json!({ "key": "editor.autopatch", "value": false, "scope": "project" }));
    assert_eq!(session.view().settings.unread, None, "a write reads it too");
}

/// `.labcraft/.gitignore` gets the lines it lacks, those of the user kept, so that git sees `config.toml` in a clone
/// made before M1 (commands.md 8).
#[test]
fn the_gitignore_of_labcraft_gets_the_lines_it_lacks() {
    for (before, after) in [
        ("*\n", "*\n!.gitignore\n!config.toml\n"),
        ("!keep.txt", "*\n!keep.txt\n!.gitignore\n!config.toml\n"),
        ("*\n!.gitignore\n!config.toml\nmine\n", "*\n!.gitignore\n!config.toml\nmine\n"),
    ] {
        let memory = Arc::new(project());
        memory.put("/p/.labcraft/.gitignore", before);
        let mut session = session_on(memory.clone());
        ok(&mut session, "settings.set", json!({ "key": "editor.autopatch", "value": false, "scope": "project" }));
        assert_eq!(memory.get("/p/.labcraft/.gitignore").as_deref(), Some(after.as_bytes()), "{before:?}");
    }
}

/// The view `Panel` (ide.md 3): its elements come with the drawing of a tab that shows it.
#[test]
fn the_view_panel_gets_the_elements_of_its_function() {
    let memory = Memory::new();
    memory.put(
        "/p/a.lcf",
        "labcraft 1\n\nfn a(limit: f64) -> (y: f64) {\n    y = limit\n}\n\npanel {\n    control limit: numeric\n    indicator y: numeric\n}\n\n\
         layout {\n    element y at (200, 0)\n}\n",
    );
    memory.put("/p/b.lcf", "labcraft 1\n\nfn b(x: f64) -> (y: f64) {\n    y = x\n}\n");
    let mut session = session_on(Arc::new(memory));
    session.with_window();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_function", json!({ "function": "a" }));
    let panel = |session: &Session| session.view().main.drawing.as_ref().and_then(|drawing| drawing.panel.clone());
    // Only a tab that shows the panel has it.
    assert_eq!(panel(&session), None);
    assert_eq!(
        ok(&mut session, "view.set_view", json!({ "function": "a", "view": "panel", "split": "diagram" })),
        json!({ "before": { "view": "diagram", "split": null, "divider": null } })
    );
    let elements = panel(&session).unwrap_or_default();
    // `y` at its entry; `limit` free, at the top of the column, at the size of a numeric (spec 11.5).
    let shown: Vec<(&str, i64, i64, i64)> =
        elements.iter().map(|element| (element.name.as_str(), element.place.x, element.place.y, element.place.size.width)).collect();
    assert_eq!(shown, [("limit", 0, 56, 144), ("y", 200, 0, 144)]);
    let state = ok(&mut session, "view.get_state", json!({}));
    assert_eq!((&state["windows"][0]["tabs"][0]["view"], &state["windows"][0]["tabs"][0]["split"]), (&json!("panel"), &json!("diagram")));
    // A function without a panel has an empty one.
    ok(&mut session, "view.show_function", json!({ "function": "b" }));
    ok(&mut session, "view.set_view", json!({ "function": "b", "view": "panel" }));
    assert_eq!(panel(&session), Some(Vec::new()));
}

/// ide.md 3 (decision of the owner, 2026-12-07, #611): a function that does not draw has the panel its file declares; once it
/// drew, the drawing kept has the panel of the file now, an empty one when the file has none. Worked out by hand: `x`
/// is defined twice (`LC2012`), which the drawing cannot get past (cli.md 7.1).
#[test]
fn a_function_that_does_not_draw_has_the_panel_of_its_file() {
    let drawn = "labcraft 1\n\nfn a(x: f64) -> (y: f64) {\n    y = x\n}\n\npanel {\n    control x: numeric\n}\n";
    let broken = drawn.replace("y = x", "y = x\n    x = 1.0");
    let memory = Memory::new();
    memory.put("/p/a.lcf", broken.as_str());
    let mut session = session_on(Arc::new(memory));
    session.with_window();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_function", json!({ "function": "a" }));
    ok(&mut session, "view.set_view", json!({ "function": "a", "view": "panel" }));
    let panel = |session: &Session| {
        let drawing = session.view().main.drawing.clone();
        drawing.and_then(|drawing| drawing.panel.as_ref().map(|panel| panel.iter().map(|element| element.name.clone()).collect::<Vec<_>>()))
    };
    assert!(!session.view().main.kept && !session.view().main.drawn, "never drawn: nothing to keep");
    assert_eq!(panel(&session), Some(vec!["x".to_owned()]));
    // Drawn, then broken again without its panel: the drawing is kept, with the empty panel of the file.
    let write = |session: &mut Session, text: &str| {
        ok(session, "file.write", json!({ "path": "a.lcf", "text": text }));
        session.files_changed();
    };
    write(&mut session, drawn);
    assert!(session.view().main.drawn);
    assert_eq!(panel(&session), Some(vec!["x".to_owned()]));
    write(&mut session, &broken.replace("\npanel {\n    control x: numeric\n}\n", ""));
    assert!(session.view().main.kept && !session.view().main.drawn, "the drawing is kept");
    assert_eq!(panel(&session), Some(Vec::new()));
    // Drawn again with nothing changed: the drawing kept holds its panel, and is not copied again.
    let before = session.view().main.drawing.clone();
    session.files_changed();
    let after = session.view().main.drawing.clone();
    assert!(before.zip(after).is_some_and(|(before, after)| Arc::ptr_eq(&before, &after)));
    // A tab that no longer shows the panel leaves it on the drawing kept, for the elements selected.
    ok(&mut session, "view.set_view", json!({ "function": "a", "view": "diagram" }));
    assert_eq!(panel(&session), Some(Vec::new()));
}

/// ide.md 3 (#611): the panel of a file with errors is read without a bug of the tool (`LC0099`), its elements in the order
/// of the section, whatever the error: a kind that the table does not hold (`LC5003`, a warning), an element declared twice, a
/// `default:` of a type that nothing declares, an argument that the kind does not take, an error of the body (`LC2001`).
/// The inputs come with it: `x`, with no default.
#[test]
fn the_panel_of_a_file_with_errors_is_read() {
    let sections = [
        ("control x: gauge\n    indicator y: numeric", ["x", "y"]),
        ("control x: numeric\n    control x: numeric", ["x", "x"]),
        ("control x: numeric\n    control m: dropdown(default: Nope.Fast)", ["x", "m"]),
        ("control x: numeric(sideways: 1)\n    indicator y: led", ["x", "y"]),
        ("control x: numeric\n    indicator y: numeric", ["x", "y"]),
    ];
    for (at, (section, names)) in sections.into_iter().enumerate() {
        let body = if at == 4 { "y = nowhere" } else { "y = x" };
        let text = format!("labcraft 1\n\nfn a(x: f64) -> (y: f64) {{\n    {body}\n}}\n\npanel {{\n    {section}\n}}\n");
        let memory = Memory::new();
        memory.put("/p/a.lcf", text.as_str());
        let mut session = session_on(Arc::new(memory));
        session.with_window();
        ok(&mut session, "view.open", json!({ "folder": "." }));
        ok(&mut session, "view.show_function", json!({ "function": "a" }));
        ok(&mut session, "view.set_view", json!({ "function": "a", "view": "panel" }));
        let view = session.view();
        let drawing = view.main.drawing.clone().unwrap_or_default();
        let shown: Vec<&str> = drawing.panel.iter().flatten().map(|element| element.name.as_str()).collect();
        assert_eq!(shown, names, "{text}");
        assert!(!drawing.panel_failed, "{text}");
        let inputs: Vec<(&str, Option<&str>)> = drawing.panel_inputs.iter().map(|input| (input.name.as_str(), input.default.as_deref())).collect();
        assert_eq!(inputs, [("x", None)], "{text}");
        let report = view.report.clone().expect("a report");
        assert!(report.diagnostics().iter().all(|diagnostic| diagnostic.code().as_str() != "LC0099"), "{text}");
        assert!(!report.diagnostics().is_empty(), "the file has a diagnostic: {text}");
    }
}

/// Out of a run, the view `Panel` shows the starting values (ide.md 3): the default of the input of the element, its `default:`,
/// or the default of its type; a `chart` its history of that one value; a `numeric` with a `format:` the text `string.format`
/// writes with it (5.4). And the list of the functions says which reads its panel live (spec 10.1, ide.md 3). The values are
/// worked out by hand from commands.md 5 and spec 5.4: 230 V in an `f64[V]` is `"230.0 V"`, and `.1 kV` writes 0.23 kV
/// with one decimal.
#[test]
fn the_view_panel_shows_the_starting_values_and_the_list_says_who_reads_live_and_who_has_a_panel() {
    let memory = Memory::new();
    memory.put(
        "/p/a.lcf",
        "labcraft 1\n\nuse ui\n\nfn a(limit: f64[V] = 230 V) -> (y: f64) {\n    level = ui.get(gain)\n    y = ui.set(trend, level)\n}\n\n\
         panel {\n    control limit: numeric(format: \".1 kV\")\n    control gain: numeric(default: 1.5)\n    indicator trend: chart\n    \
         indicator y: numeric\n}\n",
    );
    memory.put("/p/b.lcf", "labcraft 1\n\nfn b(x: f64 = 1.0) -> (y: f64) {\n    y = x\n}\n\npanel {\n    control x: numeric\n}\n");
    memory.put("/p/c.lcf", "labcraft 1\n\nfn c(x: f64 = 1.0) -> (y: f64) {\n    y = x\n}\n");
    let mut session = session_on(Arc::new(memory));
    session.with_window();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_function", json!({ "function": "a" }));
    ok(&mut session, "view.set_view", json!({ "function": "a", "view": "panel" }));
    let elements = session.view().main.drawing.as_ref().and_then(|drawing| drawing.panel.clone()).unwrap_or_default();
    let shown: Vec<(&str, Option<Value>, Option<&str>)> =
        elements.iter().map(|element| (element.name.as_str(), element.value.clone(), element.text.as_deref())).collect();
    assert_eq!(
        shown,
        [
            ("limit", Some(json!("230.0 V")), Some("0.2 kV")),
            ("gain", Some(json!(1.5)), None),
            ("trend", Some(json!([0.0])), None),
            ("y", Some(json!(0.0)), None),
        ]
    );
    let listed: Vec<_> = session.view().functions.iter().map(|listed| (listed.function.as_str(), listed.live, listed.panel)).collect();
    let expected = [("a", true, true), ("b", false, true), ("c", false, false)];
    assert_eq!(listed, expected, "`a` reads `gain`, which is no input; `b` reads its input at the start; `c` has no panel");
}

/// The operator window (ide.md 9, commands.md 9.9): one per project, of a function whatever its tabs, with its panel at its
/// starting values; it opens with the project that names it, follows a rename, and closes when its function goes, as a
/// detached window does. Closing it closes no tab.
#[test]
fn the_operator_window_is_of_the_run_and_not_of_a_tab() {
    let memory = Arc::new(Memory::new());
    memory.put("/p/a.lcf", "labcraft 1\n\nfn a(limit: f64 = 2.0) -> (y: f64) {\n    y = limit\n}\n\npanel {\n    control limit: numeric\n}\n");
    memory.put("/p/b.lcf", "labcraft 1\n\nfn b(x: f64) -> (y: f64) {\n    y = x\n}\n");
    memory.put("/p/.labcraft/config.toml", "[panel]\noperator_window = \"a\"\n");
    let mut session = session_on(memory.clone());
    session.with_window();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    // The project names `a`: its window opens with it, with its panel, and no tab of `a` opens for it.
    let operator = session.view().operator.clone().unwrap();
    let elements: Vec<(String, Option<Value>)> =
        operator.panel.iter().flat_map(|panel| panel.iter()).map(|element| (element.name.clone(), element.value.clone())).collect();
    assert_eq!((operator.function.as_str(), elements), ("a", vec![("limit".to_owned(), Some(json!(2.0)))]));
    let listed =
        session.view().functions.iter().map(|listed| (listed.function.clone(), listed.inputs.clone(), listed.needs.clone())).collect::<Vec<_>>();
    assert_eq!(listed, [("a".to_owned(), vec!["limit".to_owned()], vec![]), ("b".to_owned(), vec!["x".to_owned()], vec!["x".to_owned()])]);
    assert_eq!(ok(&mut session, "view.get_state", json!({}))["operator"], "a");
    // One per project: another function takes its place; by default, the function of the tab shown.
    ok(&mut session, "view.show_function", json!({ "function": "b" }));
    let opened = session.view().opened.clone();
    assert_eq!(ok(&mut session, "view.operator_window", json!({})), json!({ "function": "b" }));
    assert_eq!(session.view().operator.as_ref().map(|operator| operator.function.as_str()), Some("b"));
    assert_eq!(session.view().opened, opened, "no tab opens or closes");
    assert_eq!(error(&mut session, "view.operator_window", json!({ "function": "nowhere" })).code, "params.invalid");
    // Closing it closes no tab; closed, it says so.
    assert_eq!(ok(&mut session, "view.close_operator_window", json!({})), json!({ "function": "b" }));
    assert_eq!((session.view().operator.clone(), session.view().opened.clone()), (None, opened));
    assert_eq!(ok(&mut session, "view.close_operator_window", json!({})), json!({ "function": null }));
    assert_eq!(ok(&mut session, "view.get_state", json!({}))["operator"], Value::Null);
    // Only a project holds the key: the user's settings never give it, and `settings.set` refuses it there.
    let mut user = serde_json::Map::new();
    user.insert("panel.operator_window".to_owned(), json!("b"));
    session.set_user_settings(&user);
    assert!(session.settings.stores.user.is_empty(), "not a key of the user");
    let refused = error(&mut session, "settings.set", json!({ "key": "panel.operator_window", "value": "b" }));
    assert_eq!((refused.code, refused.parameter.as_deref()), ("params.invalid", Some("scope")));
    // A file changed: its panel is worked out again; a file that no longer draws leaves the window without a panel.
    ok(&mut session, "view.operator_window", json!({ "function": "a" }));
    let before = session.view().operator.as_ref().map(|operator| operator.generation);
    memory.put("/p/a.lcf", "labcraft 1\n\nfn a(limit: f64 = 3.0) -> (y: f64) {\n    y = limit\n}\n\npanel {\n    control limit: numeric\n}\n");
    session.files_changed();
    let operator = session.view().operator.clone().unwrap();
    assert!(Some(operator.generation) != before);
    assert_eq!(operator.panel.as_ref().and_then(|panel| panel[0].value.clone()), Some(json!(3.0)));
    memory.put("/p/a.lcf", "labcraft 1\n\nfn a(limit: f64 = 3.0) -> (y: f64) {\n    y = \n}\n");
    session.files_changed();
    assert_eq!(session.view().operator.as_ref().map(|operator| (operator.function.as_str(), operator.panel.is_none())), Some(("a", true)));
    // Its function gone, it closes.
    memory.remove_file(Path::new("/p/a.lcf")).unwrap();
    session.files_changed();
    assert_eq!(session.view().operator, None);
}

/// The settings of the checks for a newer version are about the computer (ide.md 2; decision of the owner,
/// 2026-12-12): an agent neither reads nor writes them, and `settings.get` without a key leaves them out for it.
#[test]
fn an_agent_neither_reads_nor_writes_the_settings_of_the_updates() {
    let mut session = session_on(Arc::new(project()));
    let agent = crate::Author::Agent("claude-code".to_owned());
    for (id, params) in [
        ("settings.set", json!({ "key": "updates.check", "value": false, "scope": "user" })),
        ("settings.set", json!({ "key": "updates.skipped", "value": "9.0.0", "scope": "user" })),
        ("settings.get", json!({ "key": "updates.check" })),
    ] {
        let refused = session.execute_as(&agent, id, &params).unwrap_err();
        assert_eq!(refused.code, "agent.not_allowed", "{params}");
        assert!(refused.message.contains("a setting of this computer"), "{}", refused.message);
    }
    let all = session.execute_as(&agent, "settings.get", &json!({})).unwrap();
    let keys: Vec<&str> = all["settings"].as_array().unwrap().iter().filter_map(|row| row["key"].as_str()).collect();
    assert!(keys.iter().all(|key| !key.starts_with("updates.") && !key.starts_with("ai.")), "{keys:?}");
    // The user sets them.
    assert_eq!(ok(&mut session, "settings.set", json!({ "key": "updates.check", "value": false, "scope": "user" }))["scope"], "user");
}

/// A library of another folder is read there at each check: what changes in it, or where it is, is seen by the next one.
#[test]
fn a_library_of_dependencies_that_changes_is_seen_by_the_next_check() {
    let memory = Arc::new(Memory::new());
    memory.put("/w/p/labcraft.toml", "[dependencies]\nmeas = { path = \"../a/meas\" }\n");
    memory.put("/w/p/f.lcf", "labcraft 1\n\nuse meas\n\nfn f(x: f64) -> (y: f64) {\n    y = meas.double(x)\n}\n");
    let mut session = session_at(memory.clone(), "/w/p");
    let mut codes = || {
        let report = ok(&mut session, "library.check", json!({}));
        report["diagnostics"].as_array().unwrap().iter().map(|found| found["code"].as_str().unwrap().to_owned()).collect::<Vec<_>>()
    };
    assert_eq!(codes(), ["LC0109"], "not there");
    memory.put("/w/a/meas/double.lcf", MAIN);
    assert_eq!(codes(), Vec::<String>::new(), "there");
    memory.put("/w/a/meas/labcraft.toml", "name = \"dsp\"\n");
    assert_eq!(codes(), ["LC0109"], "its manifest gives another name");
    memory.put("/w/a/meas/labcraft.toml", "name = \"meas\"\n\n[dependencies]\ndsp = { path = \"../dsp\" }\n");
    assert_eq!(codes(), ["LC0109"], "its own library is not there");
    memory.put("/w/a/dsp/labcraft.toml", "");
    assert_eq!(codes(), Vec::<String>::new());
    memory.put("/w/a/meas/double.lcf", MAIN.replace("(x: f64)", "(x: bool)"));
    assert_eq!(codes(), ["LC3001"], "one of its files");
}

/// What the commands write stays in the project: a library of another folder is read only (spec 4.3).
#[test]
fn no_command_writes_a_library_of_dependencies() {
    let memory = Arc::new(Memory::new());
    memory.put("/w/p/labcraft.toml", "[dependencies]\nmeas = { path = \"../a/meas\" }\n");
    memory.put("/w/p/f.lcf", "labcraft 1\n\nuse meas\n\nfn f() -> () {}\n");
    memory.put("/w/a/meas/double.lcf", MAIN);
    let mut session = session_at(memory.clone(), "/w/p");
    for path in ["<linked>/meas/double.lcf", "../a/meas/double.lcf"] {
        assert!(session.execute("file.write", &json!({ "path": path, "text": VERDICT })).is_err(), "{path}");
    }
    assert_eq!(memory.get("/w/a/meas/double.lcf").as_deref(), Some(MAIN.as_bytes()));
}

/// A file is read by the names that it writes: those of a folder whose manifest gives it a name (spec 4.2).
#[test]
fn commands_follow_the_name_that_a_library_gives_itself() {
    let memory = Arc::new(Memory::new());
    memory.put("/w/p/labcraft.toml", "name = \"meas\"\n");
    memory.put("/w/p/double.lcf", MAIN);
    memory.put("/w/p/raw/g.lcf", "labcraft 1\n\nuse meas\n\nfn g(x: f64) -> (y: f64) {\n    y = meas.double(x)\n}\n");
    memory.put("/w/p/top.lcf", "labcraft 1\n\nfn top(x: f64) -> (y: f64) {\n    y = x\n}\n");
    let mut session = session_at(memory.clone(), "/w/p");
    let text = |path: &str| String::from_utf8(memory.get(path).unwrap().to_vec()).unwrap();
    // A sub-library of the project, by its whole name, in a file that does not use it yet.
    ok(&mut session, "node.add", json!({ "file": "top.lcf", "call": "meas.raw.g" }));
    assert!(text("/w/p/top.lcf").contains("use meas.raw\n") && text("/w/p/top.lcf").contains("meas.raw.g("), "{}", text("/w/p/top.lcf"));
    // The folder itself, named by a file of its sub-library.
    ok(&mut session, "function.rename", json!({ "file": "double.lcf", "name": "twice" }));
    assert!(text("/w/p/raw/g.lcf").contains("y = meas.twice(x)"), "{}", text("/w/p/raw/g.lcf"));
    let report = ok(&mut session, "library.check", json!({}));
    let codes: Vec<&str> = report["diagnostics"].as_array().unwrap().iter().map(|found| found["code"].as_str().unwrap()).collect();
    assert!(codes.iter().all(|code| *code != "LC2004" && *code != "LC2002"), "{codes:?}");
}

/// A project does not see the libraries that its libraries add (spec 4.3): `queue` stays the primitive in its files.
#[test]
fn a_library_that_only_a_dependency_names_replaces_nothing_in_the_project() {
    let memory = Arc::new(Memory::new());
    memory.put("/w/p/labcraft.toml", "[dependencies]\nmeas = { path = \"../a/meas\" }\n");
    memory.put("/w/p/f.lcf", "labcraft 1\n\nuse meas\n\nfn f(x: f64) -> (y: f64) {\n    y = meas.double(x)\n}\n");
    memory.put("/w/a/meas/labcraft.toml", "[dependencies]\nqueue = { path = \"../queue\" }\n");
    memory.put("/w/a/meas/double.lcf", MAIN);
    memory.put("/w/a/queue/turn.lcf", "labcraft 1\n\nfn turn(x: f64) -> (y: f64) {\n    y = x\n}\n");
    let mut session = session_at(memory.clone(), "/w/p");
    let list = |session: &mut Session| ok(session, "functions.list", json!({ "library": "queue" })).to_string();
    assert!(list(&mut session).contains("queue.new"), "{}", list(&mut session));
    // The project names it too: it takes the place of the primitive.
    let both = "[dependencies]\nmeas = { path = \"../a/meas\" }\nqueue = { path = \"../a/queue\" }\n";
    memory.put("/w/p/labcraft.toml", both);
    assert!(!list(&mut session).contains("queue.new"), "{}", list(&mut session));
}
