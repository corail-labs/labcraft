//! The rows of `libs/file/README.md` and of io.md 5 ("Files"), each call stepped as the scheduler steps it, with a folder of
//! its own as the project. Every expected value is read from those documents and from io.md 4 and 7 (the issue's "How to
//! check" gives most of them), never from what the code gave. A test that needs a link makes one, and when the system
//! does not let it (Windows without the right to make links), it says so on stderr and checks the rest.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use labcraft_runtime::Value;
use labcraft_runtime::io::{Allowed, Consent, Context, Question, Rights, StartedBy};
use labcraft_runtime::native::{CallContext, LibraryRun, LogBudget, Mode, NativeLibrary, NativeOutcome, Start, Step};

use crate::Files;
use crate::place::windows_form;

/// A folder of its own: `project/` is the project, `outside/` a folder beside it.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let path = std::env::temp_dir().join(format!("labcraft-file-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(path.join("project")).unwrap();
        std::fs::create_dir_all(path.join("outside")).unwrap();
        Scratch(std::fs::canonicalize(path).unwrap())
    }

    fn project(&self) -> PathBuf {
        self.0.join("project")
    }

    fn outside(&self) -> PathBuf {
        self.0.join("outside")
    }

    fn put(&self, path: &str, bytes: &[u8]) {
        let path = self.project().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn read(&self, path: &str) -> Vec<u8> {
        std::fs::read(self.project().join(path)).unwrap()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A link at `link` to `target`, a folder; false when the system does not let the test make one.
fn link_folder(target: &Path, link: &Path) -> bool {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_dir(target, link);
    #[cfg(not(any(unix, windows)))]
    let made: std::io::Result<()> = Err(std::io::Error::other("no links"));
    match made {
        Ok(()) => true,
        Err(error) => {
            eprintln!("skipped: the system does not let this test make a link ({error}); the links are checked where it does");
            false
        }
    }
}

fn human(scratch: &Scratch) -> Context {
    Context { project: Some(scratch.project()), ..Context::default() }
}

/// A run of the agent `claude` on the project, with what the human allowed it.
fn agent(scratch: &Scratch, allowed: Allowed) -> Context {
    let project = scratch.project();
    let rights = Rights::of_run(allowed, "r1", "claude", Some(&project));
    Context { project: Some(project), started_by: StartedBy::Agent { client: "claude".to_owned(), rights }, ..Context::default() }
}

/// An agent of a headless `labcraft-cli mcp`, given `--allow-path` for each folder.
fn server(scratch: &Scratch, folders: &[PathBuf]) -> Context {
    agent(scratch, Allowed { paths: folders.to_vec(), server: true, ..Allowed::default() })
}

/// One run of `file`, whose calls are stepped one at a time, as the scheduler steps a call that no other holds a key of.
struct Driver {
    run: Box<dyn LibraryRun>,
    room: u64,
}

impl Driver {
    fn new(context: &Context) -> Driver {
        let start = Start { library: 0, simulation: None, budget: LogBudget::new(1 << 20), mode: Mode::Deterministic, context };
        Driver { run: Files.start_run(start), room: u64::MAX }
    }

    fn call(&mut self, function: &str, inputs: Vec<Value>) -> NativeOutcome {
        let id = self.run.call(function, inputs).unwrap();
        for _ in 0..100 {
            match self.run.step(id, CallContext { now: 0, room: self.room }) {
                Step::Done(outcome) => return outcome,
                Step::Exclusive(_) | Step::Release(_) => {}
                Step::Blocking(job) => self.run.resume(id, job()),
                Step::Sleep(ns) => panic!("a call of `file` never waits on the clock, here {ns} ns"),
            }
        }
        panic!("{function} does not end");
    }

    fn ok(&mut self, function: &str, inputs: Vec<Value>) -> Vec<Value> {
        match self.call(function, inputs) {
            NativeOutcome::Outputs(outputs) => outputs,
            other => panic!("{function}: {other:?}"),
        }
    }

    /// The category and the code of the error of a call that fails.
    fn fails(&mut self, function: &str, inputs: Vec<Value>) -> (&'static str, i64) {
        match self.call(function, inputs) {
            NativeOutcome::Fail { category, code, .. } => (category, code),
            other => panic!("{function} fails: {other:?}"),
        }
    }

    fn read_text(&mut self, path: &str) -> String {
        match self.ok("read_text", vec![text(path), Value::NONE]).first() {
            Some(Value::String(text)) => text.to_string(),
            other => panic!("{other:?}"),
        }
    }

    fn read_bytes(&mut self, path: &str) -> Vec<u8> {
        match self.ok("read_bytes", vec![text(path), Value::NONE]).first() {
            Some(Value::Bytes(bytes)) => bytes.to_vec(),
            other => panic!("{other:?}"),
        }
    }

    fn write_text(&mut self, path: &str, content: &str) -> NativeOutcome {
        self.call("write_text", vec![text(path), text(content), Value::NONE])
    }

    /// The category of a write, `""` when it works.
    fn write_category(&mut self, path: &str, content: &str) -> &'static str {
        category(&self.write_text(path, content))
    }

    fn exists(&mut self, path: &str) -> (bool, bool) {
        match self.ok("exists", vec![text(path), Value::NONE]).as_slice() {
            [Value::Bool(exists), Value::Bool(folder), Value::Error(None)] => (*exists, *folder),
            other => panic!("{other:?}"),
        }
    }

    fn list(&mut self, folder: &str) -> (Vec<String>, Vec<String>) {
        let names = |value: &Value| match value {
            Value::Array(items) => {
                items.items().iter().map(|item| if let Value::String(text) = item { text.to_string() } else { panic!() }).collect()
            }
            other => panic!("{other:?}"),
        };
        let outputs = self.ok("list", vec![text(folder), Value::NONE]);
        (names(&outputs[0]), names(&outputs[1]))
    }
}

fn text(text: &str) -> Value {
    Value::string(text)
}

fn bytes(bytes: &[u8]) -> Value {
    Value::Bytes(Arc::from(bytes))
}

fn category(outcome: &NativeOutcome) -> &'static str {
    match outcome {
        NativeOutcome::Fail { category, .. } => category,
        NativeOutcome::Outputs(_) => "",
        NativeOutcome::Memory(_) => "LC8005",
    }
}

fn ok(outcome: &NativeOutcome) -> bool {
    matches!(outcome, NativeOutcome::Outputs(outputs) if outputs.last().is_some_and(|err| matches!(err, Value::Error(None))))
}

/// "How to check": `write_text("a.txt", "x")` then `read_text` gives `x`; `append_text` twice with `"a\n"` and `"b\n"` gives
/// `a\nb\n`, creating the file (libs/file, `append_text`).
#[test]
fn a_text_written_reads_back_and_two_appends_follow_each_other() {
    let scratch = Scratch::new("text");
    let mut files = Driver::new(&human(&scratch));
    assert!(ok(&files.write_text("a.txt", "x")));
    assert_eq!(files.read_text("a.txt"), "x");
    assert!(ok(&files.write_text("a.txt", "replaced")), "a write replaces the file whole");
    assert_eq!(files.read_text("a.txt"), "replaced");
    for line in ["a\n", "b\n"] {
        assert!(ok(&files.call("append_text", vec![text("log.txt"), text(line), Value::NONE])));
    }
    assert_eq!(files.read_text("log.txt"), "a\nb\n");
    // No file but the one written is left in the folder: the new file took the place of the old one.
    assert_eq!(files.list(".").0, ["a.txt", "log.txt"]);
}

/// libs/file, `read_text`: a byte order mark at its start is removed, line endings stay as they are; bytes that are not UTF-8
/// are `io.invalid_text`, code 0 (io.md 7: no transport gives that code).
#[test]
fn read_text_removes_a_byte_order_mark_keeps_line_endings_and_refuses_what_is_not_utf8() {
    let scratch = Scratch::new("bom");
    scratch.put("bom.txt", b"\xEF\xBB\xBFhi");
    scratch.put("crlf.txt", b"a\r\nb\n");
    scratch.put("ff.txt", b"\xFF");
    let mut files = Driver::new(&human(&scratch));
    assert_eq!(files.read_text("bom.txt"), "hi");
    assert_eq!(files.read_text("crlf.txt"), "a\r\nb\n");
    assert_eq!(files.fails("read_text", vec![text("ff.txt"), Value::NONE]), ("io.invalid_text", 0));
    // Bytes are bytes, the mark too.
    assert_eq!(files.read_bytes("bom.txt"), b"\xEF\xBB\xBFhi");
}

/// "How to check": `read_text("missing")` fails `file.not_found`; `write_text("nodir/x", "")` too, since the folder must
/// exist (libs/file, `write_text`). The code is the system's (io.md 7), which a real error has.
#[test]
fn what_is_not_there_is_not_found_with_the_code_of_the_system() {
    let scratch = Scratch::new("missing");
    let mut files = Driver::new(&human(&scratch));
    let (category, code) = files.fails("read_text", vec![text("missing"), Value::NONE]);
    assert_eq!(category, "file.not_found");
    assert!(code > 0, "the code of the system: {code}");
    assert_eq!(files.write_category("nodir/x", ""), "file.not_found");
    assert_eq!(files.exists("nodir"), (false, false), "and nothing was made");
    assert_eq!(files.fails("delete", vec![text("missing"), Value::NONE]).0, "file.not_found");
    assert_eq!(files.fails("list", vec![text("missing"), Value::NONE]).0, "file.not_found");
}

/// Bytes are written, appended and read as they are (libs/file, `write_bytes`, `append_bytes`, `read_bytes`).
#[test]
fn bytes_are_written_appended_and_read_as_they_are() {
    let scratch = Scratch::new("bytes");
    let mut files = Driver::new(&human(&scratch));
    assert!(ok(&files.call("write_bytes", vec![text("b.bin"), bytes(&[0, 255]), Value::NONE])));
    assert!(ok(&files.call("append_bytes", vec![text("b.bin"), bytes(&[1]), Value::NONE])));
    assert_eq!(files.read_bytes("b.bin"), [0, 255, 1]);
    assert_eq!(scratch.read("b.bin"), [0, 255, 1]);
}

/// "How to check": `rename("a", "b")` when `b` exists is `file.exists`, and both are unchanged; onto a new name it moves
/// the file (libs/file, `rename`).
#[test]
fn rename_onto_what_exists_changes_nothing() {
    let scratch = Scratch::new("rename");
    scratch.put("a", b"1");
    scratch.put("b", b"2");
    std::fs::create_dir(scratch.project().join("folder")).unwrap();
    let mut files = Driver::new(&human(&scratch));
    assert_eq!(files.fails("rename", vec![text("a"), text("b"), Value::NONE]), ("file.exists", 0));
    assert_eq!((scratch.read("a"), scratch.read("b")), (b"1".to_vec(), b"2".to_vec()));
    assert_eq!(files.fails("rename", vec![text("a"), text("folder"), Value::NONE]).0, "file.exists", "a folder there too");
    assert!(ok(&files.call("rename", vec![text("a"), text("folder/c"), Value::NONE])));
    assert_eq!((files.exists("a"), scratch.read("folder/c")), ((false, false), b"1".to_vec()));
    // A folder moves too.
    assert!(ok(&files.call("rename", vec![text("folder"), text("moved"), Value::NONE])));
    assert_eq!(scratch.read("moved/c"), b"1");
    assert_eq!(files.fails("rename", vec![text("gone"), text("new"), Value::NONE]).0, "file.not_found");
}

/// "How to check": `delete` of a folder that holds a file is `file.not_empty`; of an empty one, it is removed, as a file is.
#[test]
fn delete_removes_a_file_or_an_empty_folder_and_never_a_tree() {
    let scratch = Scratch::new("delete");
    scratch.put("full/a.txt", b"x");
    std::fs::create_dir(scratch.project().join("empty")).unwrap();
    let mut files = Driver::new(&human(&scratch));
    assert_eq!(files.fails("delete", vec![text("full"), Value::NONE]).0, "file.not_empty");
    assert_eq!(files.exists("full/a.txt"), (true, false), "nothing is deleted");
    assert!(ok(&files.call("delete", vec![text("empty"), Value::NONE])));
    assert!(ok(&files.call("delete", vec![text("full/a.txt"), Value::NONE])));
    assert_eq!((files.exists("empty"), files.exists("full/a.txt")), ((false, false), (false, false)));
}

/// "How to check": `list` of a folder with `b.txt`, `a.txt` and a folder `z` gives the files `["a.txt", "b.txt"]` and the
/// folders `["z"]`: names, not paths, each in code point order, where `C` (U+0043) comes before `a` (U+0061).
#[test]
fn list_gives_the_names_of_files_and_folders_in_code_point_order() {
    let scratch = Scratch::new("list");
    scratch.put("d/b.txt", b"");
    scratch.put("d/a.txt", b"");
    scratch.put("d/z/inner.txt", b"");
    let mut files = Driver::new(&human(&scratch));
    assert_eq!(files.list("d"), (vec!["a.txt".to_owned(), "b.txt".to_owned()], vec!["z".to_owned()]));
    scratch.put("d/C.txt", b"");
    std::fs::create_dir(scratch.project().join("d/Y")).unwrap();
    assert_eq!(files.list("d").0, ["C.txt", "a.txt", "b.txt"]);
    assert_eq!(files.list("d").1, ["Y", "z"]);
    // A link is listed by its name, as what it leads to; one that leads nowhere is among the files.
    if link_folder(&scratch.project().join("d/z"), &scratch.project().join("d/to_z")) {
        assert_eq!(files.list("d").1, ["Y", "to_z", "z"]);
        std::fs::create_dir(scratch.project().join("gone")).unwrap();
        assert!(link_folder(&scratch.project().join("gone"), &scratch.project().join("d/broken")));
        std::fs::remove_dir(scratch.project().join("gone")).unwrap();
        assert_eq!(files.list("d").0, ["C.txt", "a.txt", "b.txt", "broken"]);
    }
}

/// "How to check": `exists` of a file gives `true, false`; of a folder `true, true`; of nothing `false, false`, with no
/// error (libs/file, `exists`).
#[test]
fn exists_says_whether_the_path_is_there_and_is_a_folder() {
    let scratch = Scratch::new("exists");
    scratch.put("a.txt", b"x");
    let mut files = Driver::new(&human(&scratch));
    assert_eq!(files.exists("a.txt"), (true, false));
    assert_eq!(files.exists("."), (true, true));
    assert_eq!(files.exists("nothing"), (false, false));
    assert_eq!(files.exists("a.txt/below"), (false, false), "below a file is nothing either");
}

/// libs/file, `create_folder`: it creates the folder and those above it that are missing; one that exists is no error; a
/// file in its place is `file.exists`.
#[test]
fn create_folder_creates_the_parents_and_takes_one_that_exists() {
    let scratch = Scratch::new("folder");
    scratch.put("a.txt", b"x");
    let mut files = Driver::new(&human(&scratch));
    assert!(ok(&files.call("create_folder", vec![text("out/runs/1"), Value::NONE])));
    assert_eq!(files.exists("out/runs/1"), (true, true));
    assert!(ok(&files.call("create_folder", vec![text("out/runs"), Value::NONE])));
    assert_eq!(files.fails("create_folder", vec![text("a.txt"), Value::NONE]).0, "file.exists");
}

/// `/` separates folders on every system, `\` too on Windows (io.md 5).
#[test]
fn slashes_separate_folders_and_backslashes_on_windows() {
    let scratch = Scratch::new("slashes");
    scratch.put("out/r.csv", b"1");
    let mut files = Driver::new(&human(&scratch));
    assert_eq!(files.read_text("out/r.csv"), "1");
    if cfg!(windows) {
        assert_eq!(files.read_text(r"out\r.csv"), "1");
    }
}

/// A file read whole is held in the memory of the run, so one larger than what the run may hold is the fault `LC8005`
/// (libs/file; spec 8.2): a text of 100 bytes costs 116 (cli.md 6.2: 16 bytes for the value and its bytes).
#[test]
fn a_file_larger_than_the_run_may_hold_is_the_fault_lc8005() {
    let scratch = Scratch::new("memory");
    scratch.put("big.txt", &[b'x'; 100]);
    let mut files = Driver::new(&human(&scratch));
    files.room = 115;
    assert_eq!(category(&files.call("read_text", vec![text("big.txt"), Value::NONE])), "LC8005");
    assert_eq!(category(&files.call("read_bytes", vec![text("big.txt"), Value::NONE])), "LC8005");
    files.room = 116;
    assert_eq!(files.read_text("big.txt").len(), 100);
}

/// "How to check", an agent with no right (io.md 5): `read_text("../x")` and `write_text(".git/hooks/pre-commit", …)` fail
/// `io.not_allowed`, code 0, and nothing is written; `write_text("out/r.csv", …)` works. `.labcraft/` is a hidden name too
/// for a run (io.md 5), and a hidden name in the form given counts even when `..` leaves it.
#[test]
fn an_agent_with_no_right_reaches_the_project_but_not_its_hidden_names_nor_outside() {
    let scratch = Scratch::new("agent");
    std::fs::write(scratch.0.join("project/../x"), b"secret").unwrap();
    std::fs::create_dir_all(scratch.project().join(".git/hooks")).unwrap();
    std::fs::create_dir_all(scratch.project().join("out")).unwrap();
    let mut files = Driver::new(&server(&scratch, &[]));
    assert_eq!(files.fails("read_text", vec![text("../x"), Value::NONE]), ("io.not_allowed", 0));
    assert_eq!(files.write_category(".git/hooks/pre-commit", "#!/bin/sh\n"), "io.not_allowed");
    assert!(!scratch.project().join(".git/hooks/pre-commit").exists());
    assert!(ok(&files.write_text("out/r.csv", "1,2\n")));
    assert_eq!(scratch.read("out/r.csv"), b"1,2\n");
    for hidden in [".labcraft/config.toml", "out/../.git/config", "out/.hidden.csv"] {
        assert_eq!(files.write_category(hidden, "x"), "io.not_allowed", "{hidden}");
    }
    // Reading is judged as writing (io.md 5), and so is every other call; an absolute path outside too.
    let outside = scratch.outside().join("a.txt").display().to_string();
    for (function, inputs) in [
        ("read_bytes", vec![text("../x"), Value::NONE]),
        ("exists", vec![text("../x"), Value::NONE]),
        ("list", vec![text(".git"), Value::NONE]),
        ("create_folder", vec![text("../made"), Value::NONE]),
        ("delete", vec![text("../x"), Value::NONE]),
        ("append_text", vec![text(&outside), text("x"), Value::NONE]),
        ("rename", vec![text("out/r.csv"), text("../r.csv"), Value::NONE]),
    ] {
        assert_eq!(files.fails(function, inputs), ("io.not_allowed", 0), "{function}");
    }
    assert_eq!(scratch.read("out/r.csv"), b"1,2\n", "a rename refused moves nothing");
    assert!(!scratch.0.join("made").exists());
}

/// "How to check": a link inside the project that leads outside counts as outside (io.md 5, `..` and links resolved), and
/// so does one that leads to a hidden name; with `--allow-path` of the target's folder it works.
#[test]
fn a_link_that_leads_out_is_out_and_allow_path_of_its_target_lets_it_through() {
    let scratch = Scratch::new("link");
    std::fs::create_dir_all(scratch.project().join(".secret")).unwrap();
    if !link_folder(&scratch.outside(), &scratch.project().join("data")) {
        return;
    }
    assert!(link_folder(&scratch.project().join(".secret"), &scratch.project().join("plain")));
    let mut files = Driver::new(&server(&scratch, &[]));
    assert_eq!(files.write_category("data/r.csv", "1"), "io.not_allowed");
    assert_eq!(files.write_category("plain/s.txt", "1"), "io.not_allowed");
    assert!(!scratch.outside().join("r.csv").exists());
    let mut allowed = Driver::new(&server(&scratch, &[scratch.outside()]));
    assert!(ok(&allowed.write_text("data/r.csv", "1")));
    assert!(ok(&allowed.write_text("../outside/s.csv", "2")));
    assert_eq!(std::fs::read(scratch.outside().join("r.csv")).unwrap(), b"1");
    // `delete` acts on the link itself, which is in the project, but what it leads to is judged too.
    assert_eq!(files.fails("delete", vec![text("data"), Value::NONE]).0, "io.not_allowed");
}

/// io.md 5 (decision of the owner, 2026-11-29): an `--allow-path` folder does not cover the hidden names below it, here the
/// parent of the project and the project's `.git`; one that names `.git` itself does.
#[test]
fn allow_path_does_not_cover_the_hidden_names_below_it() {
    let scratch = Scratch::new("allow");
    std::fs::create_dir_all(scratch.project().join(".git/hooks")).unwrap();
    let mut parent = Driver::new(&server(&scratch, std::slice::from_ref(&scratch.0)));
    assert_eq!(parent.write_category(".git/hooks/pre-commit", "x"), "io.not_allowed");
    assert!(ok(&parent.write_text("../outside/r.csv", "1")), "what is not hidden below it is covered");
    let mut git = Driver::new(&server(&scratch, &[scratch.project().join(".git")]));
    assert!(ok(&git.write_text(".git/hooks/pre-commit", "x")));
    let mut hooks = Driver::new(&server(&scratch, &[scratch.project().join(".git/hooks")]));
    assert!(ok(&hooks.write_text(".git/hooks/post-commit", "x")), "a folder below the hidden name");
}

/// "How to check": a run of the human reaches all of the above (io.md 4: every file).
#[test]
fn a_run_of_the_human_reaches_everything() {
    let scratch = Scratch::new("human");
    std::fs::write(scratch.0.join("x"), b"secret").unwrap();
    std::fs::create_dir_all(scratch.project().join(".git/hooks")).unwrap();
    std::fs::create_dir_all(scratch.project().join("out")).unwrap();
    let mut files = Driver::new(&human(&scratch));
    assert_eq!(files.read_text("../x"), "secret");
    assert!(ok(&files.write_text(".git/hooks/pre-commit", "#!/bin/sh\n")));
    assert!(ok(&files.write_text("out/r.csv", "1")));
    assert!(ok(&files.write_text("../outside/r.csv", "1")));
    if link_folder(&scratch.outside(), &scratch.project().join("data")) {
        assert_eq!(files.read_text("data/r.csv"), "1");
    }
}

/// io.md 4 and 5: a path whose `..` climbs from a part that does not exist has no real form, so an agent is refused it
/// without a question, on every system (decision of the owner, 2026-11-29), though Windows reads `..` by the text of the
/// path as it opens it; the human's goes to the system as given.
#[test]
fn a_dot_dot_below_what_exists_is_refused_to_an_agent_without_a_question() {
    let scratch = Scratch::new("dots");
    scratch.put("a.txt", b"x");
    std::fs::create_dir(scratch.project().join("out")).unwrap();
    let window = Window::new(true);
    let mut files = Driver::new(&agent(&scratch, Allowed { consent: Some(window.clone() as Arc<dyn Consent>), ..Allowed::default() }));
    for climbs in ["missing/../a.txt", "missing/deeper/../../a.txt", "out/missing/../../a.txt"] {
        assert_eq!(files.fails("read_text", vec![text(climbs), Value::NONE]), ("io.not_allowed", 0), "{climbs}");
    }
    assert_eq!(window.asked.load(Ordering::SeqCst), 0, "no question");
    assert_eq!(files.read_text("out/../a.txt"), "x", "a `..` from a folder that exists is read as any path");
    let mut human = Driver::new(&human(&scratch));
    if cfg!(windows) {
        assert_eq!(human.read_text("missing/../a.txt"), "x", "Windows takes `..` from the text");
    } else {
        assert_eq!(human.fails("read_text", vec![text("missing/../a.txt"), Value::NONE]).0, "file.not_found");
    }
}

/// The question of the window, as a host asks it: it answers `yes`, and counts.
struct Window {
    yes: bool,
    asked: AtomicUsize,
}

impl Window {
    fn new(yes: bool) -> Arc<Window> {
        Arc::new(Window { yes, asked: AtomicUsize::new(0) })
    }
}

impl Consent for Window {
    fn ask(&self, _: &Question<'_>) -> bool {
        self.asked.fetch_add(1, Ordering::SeqCst);
        self.yes
    }
}

/// io.md 5 (decision of the owner, 2026-11-29): each call is judged as an open, so each one outside the project asks the
/// host again (which answers at once while its answer holds); a refusal holds for the run (io.md 4). `rename` judges both
/// of its paths. Inside the project, nothing is asked.
#[test]
fn each_call_is_judged_again_and_rename_judges_both_paths() {
    let scratch = Scratch::new("again");
    scratch.put("a.txt", b"x");
    let window = Window::new(true);
    let mut files = Driver::new(&agent(&scratch, Allowed { consent: Some(window.clone() as Arc<dyn Consent>), ..Allowed::default() }));
    assert!(ok(&files.write_text("../outside/1.txt", "1")));
    assert!(ok(&files.write_text("../outside/1.txt", "2")));
    assert_eq!(window.asked.load(Ordering::SeqCst), 2);
    assert!(ok(&files.call("rename", vec![text("../outside/1.txt"), text("../outside/2.txt"), Value::NONE])));
    assert_eq!(window.asked.load(Ordering::SeqCst), 4, "both paths of the rename");
    assert!(ok(&files.write_text("in.txt", "1")));
    assert_eq!(window.asked.load(Ordering::SeqCst), 4, "inside, no question");
    let no = Window::new(false);
    let mut refused = Driver::new(&agent(&scratch, Allowed { consent: Some(no.clone() as Arc<dyn Consent>), ..Allowed::default() }));
    assert_eq!(refused.fails("exists", vec![text("../outside/2.txt"), Value::NONE]), ("io.not_allowed", 0));
    assert_eq!(refused.fails("exists", vec![text("../outside/2.txt"), Value::NONE]), ("io.not_allowed", 0));
    assert_eq!(no.asked.load(Ordering::SeqCst), 1, "a refusal holds for the run");
}

/// io.md 5 (decision of the owner, 2026-11-29): `exists` on a path the run may not read fails as the other calls do,
/// `io.not_allowed` when consent is missing (above), `file.denied` when the system refuses: here a folder its owner may not
/// search. Root may search any folder, so the check needs another user.
#[cfg(unix)]
#[test]
fn exists_where_the_system_refuses_is_file_denied() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = Scratch::new("denied");
    scratch.put("locked/a.txt", b"x");
    let locked = scratch.project().join("locked");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::metadata(locked.join("a.txt")).is_ok() {
        eprintln!("skipped: this user may search any folder");
    } else {
        let mut files = Driver::new(&human(&scratch));
        let (category, code) = files.fails("exists", vec![text("locked/a.txt"), Value::NONE]);
        assert_eq!(category, "file.denied");
        assert!(code > 0);
    }
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A run with no project (a run of a test, io.md 7): a relative path leads from the current folder, and nothing is inside
/// for an agent.
#[test]
fn with_no_project_nothing_is_inside_for_an_agent() {
    let rights = Rights::of_run(Allowed { server: true, ..Allowed::default() }, "r1", "claude", None);
    let context = Context { started_by: StartedBy::Agent { client: "claude".to_owned(), rights }, ..Context::default() };
    let mut files = Driver::new(&context);
    assert_eq!(files.fails("exists", vec![text("Cargo.toml"), Value::NONE]), ("io.not_allowed", 0));
    let mut human = Driver::new(&Context::default());
    assert_eq!(human.exists("Cargo.toml"), (true, false), "the manifest of this crate, in the folder its tests run in");
}

/// The forms that Windows reads as a device, a stream or a path of the system: an agent there could write to a serial port
/// through them, so they are refused to it; read on every system.
#[test]
fn the_forms_windows_reads_as_devices_are_known_on_every_system() {
    for given in [
        "COM1",
        "lib/nul.txt",
        "Con",
        "aux.tar.gz",
        "a.txt:stream",
        r"\\.\COM1",
        r"\\?\C:\x",
        r"\??\C:\x",
        "C:a.txt",
        "C:",
        "LPT1 .txt",
        r"\\server\share\x",
        "//server/share/x",
        r"\\server",
    ] {
        assert!(windows_form(given).is_some(), "{given}");
    }
    for given in ["console.txt", "C:/x/a.txt", r"C:\x", "out/r.csv", "com10", ".git/x"] {
        assert!(windows_form(given).is_none(), "{given}");
    }
    if cfg!(windows) {
        let scratch = Scratch::new("devices");
        let mut files = Driver::new(&server(&scratch, &[]));
        assert_eq!(files.write_category("COM1", "x"), "io.not_allowed");
        assert_eq!(files.write_category("a.txt:s", "x"), "io.not_allowed");
        // A path of another machine, from its text: no question, and the system never reaches it (D1).
        let window = Window::new(true);
        let mut asking = Driver::new(&agent(&scratch, Allowed { consent: Some(window.clone() as Arc<dyn Consent>), ..Allowed::default() }));
        for given in [r"\\server\share\x.txt", "//server/share/x.txt", "C:", "C:x.txt"] {
            assert_eq!(asking.fails("read_text", vec![text(given), Value::NONE]), ("io.not_allowed", 0), "{given}");
        }
        assert_eq!(window.asked.load(Ordering::SeqCst), 0);
    }
}

/// `file` makes no handle, and gives a name it does not have back as none (the runtime says the library has no such
/// function).
#[test]
fn a_function_it_does_not_have_is_none() {
    let mut files = Driver::new(&Context::default());
    assert!(files.run.call("open", vec![text("a.txt")]).is_none());
}

/// io.md 5: a write replaces the file at once, so that a reader never sees half of it, even one outside the run (another
/// program, here a thread that reads it with the standard library while the run writes it 200 times).
#[test]
fn a_reader_sees_the_old_file_or_the_new_one_never_half() {
    let scratch = Scratch::new("atomic");
    let (old, new) = (vec![b'o'; 64 * 1024], vec![b'n'; 96 * 1024]);
    scratch.put("data.bin", &old);
    let path = scratch.project().join("data.bin");
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let reader = {
        let (path, stop, old, new) = (path.clone(), Arc::clone(&stop), old.clone(), new.clone());
        std::thread::spawn(move || {
            let mut reads = 0;
            while !stop.load(Ordering::SeqCst) {
                if let Ok(seen) = std::fs::read(&path) {
                    assert!(seen == old || seen == new, "a read of {} bytes is neither", seen.len());
                    reads += 1;
                }
            }
            reads
        })
    };
    for round in 0..200 {
        let data = if round % 2 == 0 { &new } else { &old };
        let outcome = crate::work::write(&path, "data.bin", data);
        assert!(ok(&outcome), "{outcome:?}");
    }
    stop.store(true, Ordering::SeqCst);
    assert!(reader.join().unwrap() > 0);
}

/// An empty path is the project folder (decision of the owner, 2026-11-29).
#[test]
fn an_empty_path_is_the_project_folder() {
    let scratch = Scratch::new("empty");
    scratch.put("a.txt", b"x");
    let mut files = Driver::new(&human(&scratch));
    assert_eq!(files.exists(""), (true, true));
    assert_eq!(files.list("").0, ["a.txt"]);
}

/// io.md 5, a write replaces the file whole: the new file keeps the permissions of the old one (decision of the owner,
/// 2026-11-29), and one the system does not let be written (read-only) is `file.denied`, unchanged.
#[test]
fn a_write_keeps_the_permissions_and_refuses_a_file_that_may_not_be_written() {
    let scratch = Scratch::new("permissions");
    scratch.put("ro.txt", b"old");
    let path = scratch.project().join("ro.txt");
    let mut readonly = std::fs::metadata(&path).unwrap().permissions();
    readonly.set_readonly(true);
    std::fs::set_permissions(&path, readonly).unwrap();
    let mut files = Driver::new(&human(&scratch));
    // Root may write any file: then nothing is refused, and this part checks nothing.
    if std::fs::OpenOptions::new().write(true).open(&path).is_err() {
        assert_eq!(files.write_category("ro.txt", "new"), "file.denied");
        assert_eq!(scratch.read("ro.txt"), b"old");
    }
    let mut writable = std::fs::metadata(&path).unwrap().permissions();
    #[expect(clippy::permissions_set_readonly_false, reason = "the test gives the file back to its owner")]
    writable.set_readonly(false);
    std::fs::set_permissions(&path, writable).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o750)).unwrap();
        assert!(ok(&files.write_text("ro.txt", "new")));
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o750);
        assert_eq!(scratch.read("ro.txt"), b"new");
    }
}

/// libs/file, `list`: a name that is not UTF-8 is given with U+FFFD in place of the bytes that are not *(proposed)*. Only a
/// system that keeps such a name can show it: elsewhere the test says so.
#[test]
fn list_gives_a_name_that_is_not_utf8_with_the_replacement_character() {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let scratch = Scratch::new("utf8");
        let name = std::ffi::OsStr::from_bytes(b"a\xFF.txt");
        if let Err(error) = std::fs::write(scratch.project().join(name), b"") {
            eprintln!("skipped: this file system keeps no name that is not UTF-8 ({error})");
            return;
        }
        let mut files = Driver::new(&human(&scratch));
        assert_eq!(files.list("").0, ["a\u{FFFD}.txt"]);
    }
    #[cfg(not(unix))]
    eprintln!("skipped: names that are not UTF-8 are made on Unix only");
}

/// For `delete` and `rename`, the project folder itself is not inside (decision of the owner, 2026-11-29): an agent needs
/// the consent of io.md 4 to move or remove it, judged as a path outside.
#[test]
fn an_agent_needs_consent_to_delete_or_rename_the_project_folder() {
    let scratch = Scratch::new("root");
    let mut files = Driver::new(&server(&scratch, &[]));
    for (function, inputs) in [
        ("delete", vec![text(""), Value::NONE]),
        ("delete", vec![text("."), Value::NONE]),
        ("rename", vec![text("."), text("../moved"), Value::NONE]),
    ] {
        assert_eq!(files.fails(function, inputs), ("io.not_allowed", 0), "{function}");
    }
    assert!(scratch.project().is_dir());
    let window = Window::new(true);
    let mut asking = Driver::new(&agent(&scratch, Allowed { consent: Some(window.clone() as Arc<dyn Consent>), ..Allowed::default() }));
    assert!(ok(&asking.call("delete", vec![text(""), Value::NONE])), "an empty project, allowed in the window");
    assert_eq!(window.asked.load(Ordering::SeqCst), 1);
    assert!(!scratch.project().exists());
}

/// Review of #235: a path of 32,000 parts is resolved and refused or failed quickly, for an agent and for the human.
#[test]
#[expect(clippy::disallowed_methods, reason = "a test on the desktop, never in WASM")]
fn a_path_of_32000_parts_is_resolved_quickly() {
    let scratch = Scratch::new("long");
    let long = format!("{}x.txt", "a/".repeat(32_000));
    for context in [human(&scratch), server(&scratch, &[])] {
        let mut files = Driver::new(&context);
        let started = std::time::Instant::now();
        assert!(!ok(&files.call("read_text", vec![text(&long), Value::NONE])));
        assert!(started.elapsed() < std::time::Duration::from_secs(5), "{:?}", started.elapsed());
    }
}

/// The temporary file of a write has a short name of its own: a file whose name has 240 characters is written.
#[test]
fn a_file_of_a_long_name_is_written() {
    let scratch = Scratch::new("long-name");
    let name = format!("{}.txt", "n".repeat(236));
    let mut files = Driver::new(&human(&scratch));
    assert!(ok(&files.write_text(&name, "x")));
    assert_eq!(files.read_text(&name), "x");
    assert_eq!(files.list("").0, [name]);
}

/// `rename` to the same name in another case renames the file, on a system that ignores case too, where `A.txt` is
/// `a.txt` already; on one that keeps case apart, two such files are two, and one onto the other is `file.exists`.
#[test]
fn a_rename_that_changes_only_the_case_renames() {
    let scratch = Scratch::new("case");
    scratch.put("a.txt", b"x");
    let mut files = Driver::new(&human(&scratch));
    assert!(ok(&files.call("rename", vec![text("a.txt"), text("A.txt"), Value::NONE])));
    assert_eq!(files.list("").0, ["A.txt"]);
    scratch.put("a.txt", b"y");
    if files.list("").0.len() == 2 {
        assert_eq!(files.fails("rename", vec![text("a.txt"), text("A.txt"), Value::NONE]).0, "file.exists");
        assert_eq!(scratch.read("A.txt"), b"x");
    }
}

/// `create_folder` where a part of the path is a file is `file.exists` on every system (decision of the owner, 2026-11-29),
/// and the message names the file.
#[test]
fn create_folder_below_a_file_is_file_exists() {
    let scratch = Scratch::new("below-file");
    scratch.put("a.txt", b"x");
    let mut files = Driver::new(&human(&scratch));
    match files.call("create_folder", vec![text("a.txt/b/c"), Value::NONE]) {
        NativeOutcome::Fail { category, message, .. } => {
            assert_eq!(category, "file.exists");
            assert!(message.contains("a.txt"), "{message}");
        }
        other => panic!("{other:?}"),
    }
}

/// The byte that is not UTF-8 is counted from the start of the file, its byte order mark included: `EF BB BF`, `h`, then
/// `FF` at 4.
#[test]
fn the_byte_that_is_not_utf8_is_counted_from_the_start_of_the_file() {
    let scratch = Scratch::new("offset");
    scratch.put("bad.txt", b"\xEF\xBB\xBFh\xFF");
    let mut files = Driver::new(&human(&scratch));
    match files.call("read_text", vec![text("bad.txt"), Value::NONE]) {
        NativeOutcome::Fail { category: "io.invalid_text", message, .. } => assert!(message.contains("byte at 4 "), "{message}"),
        other => panic!("{other:?}"),
    }
}

impl Driver {
    /// A read of the human stepped up to its work on the system, which is given back to run later, as the pool would run
    /// it: its paths are resolved first, then its step sees the room of the run.
    fn start_work(&mut self, path: &str) -> (labcraft_runtime::native::CallId, labcraft_runtime::native::Job) {
        let id = self.run.call("read_text", vec![text(path), Value::NONE]).unwrap();
        let mut resolved = false;
        loop {
            match self.run.step(id, CallContext { now: 0, room: self.room }) {
                Step::Blocking(job) if !resolved => {
                    resolved = true;
                    self.run.resume(id, job());
                }
                Step::Blocking(job) => return (id, job),
                Step::Exclusive(_) => {}
                other => panic!("{other:?}"),
            }
        }
    }

    /// Runs the work of a call and ends it: its category, `""` when it worked.
    fn end_work(&mut self, id: labcraft_runtime::native::CallId, job: labcraft_runtime::native::Job) -> &'static str {
        self.run.resume(id, job());
        let Step::Done(outcome) = self.run.step(id, CallContext { now: 0, room: self.room }) else { panic!() };
        category(&outcome)
    }
}

/// Two reads in flight together, as in real time, take their bytes from one room: with room for one file of 100 bytes
/// (116 with its cost, cli.md 6.2) and not two, the second is the fault `LC8005` while the first holds its bytes, and fits
/// once the first has ended.
#[test]
fn reads_in_flight_together_stay_within_the_room_of_the_run() {
    let scratch = Scratch::new("reserved");
    scratch.put("a.txt", &[b'a'; 100]);
    let mut files = Driver::new(&human(&scratch));
    files.room = 200;
    let (first, first_job) = files.start_work("a.txt");
    let (second, second_job) = files.start_work("a.txt");
    let first_done = first_job();
    files.run.resume(first, first_done);
    assert_eq!(files.end_work(second, second_job), "LC8005", "the first holds its bytes");
    let Step::Done(outcome) = files.run.step(first, CallContext { now: 0, room: files.room }) else { panic!() };
    assert_eq!(category(&outcome), "");
    assert_eq!(files.read_text("a.txt").len(), 100, "the first gave its bytes back");
}

/// The room a read sees is that of the step that starts its work. A read that ended and gave its bytes back after that step
/// is still counted, since the run may not have counted its value yet when the second looks: with room for one read of
/// 116 bytes, a read whose room was seen before another ended is `LC8005`; one whose room is seen after is not.
#[test]
fn a_read_whose_room_was_seen_before_another_ended_counts_it() {
    let scratch = Scratch::new("stale-room");
    scratch.put("a.txt", &[b'a'; 100]);
    let mut files = Driver::new(&human(&scratch));
    files.room = 200;
    let (first, first_job) = files.start_work("a.txt");
    let (second, second_job) = files.start_work("a.txt");
    assert_eq!(files.end_work(first, first_job), "", "the first ends, and gives its bytes back");
    assert_eq!(files.end_work(second, second_job), "LC8005");
    let (third, third_job) = files.start_work("a.txt");
    assert_eq!(files.end_work(third, third_job), "", "seen after, the room counts only what is held");
}

/// A link that leads nowhere as the last part of a path, in the project: `exists`, `delete` and `rename` of an agent take
/// the link itself, with no question, `exists` giving `false, false`; a read or a write through it is refused with no
/// question, since it would follow the link where nothing judged it (a write would make its target). A link that leads
/// nowhere in the middle of a path leaves it with no real form.
#[test]
fn a_link_that_leads_nowhere_at_the_end_is_taken_as_itself() {
    let scratch = Scratch::new("stale");
    std::fs::create_dir_all(scratch.project().join("out")).unwrap();
    if !link_folder(&scratch.outside().join("gone"), &scratch.project().join("out/stale")) {
        return;
    }
    assert!(link_folder(&scratch.outside().join("gone"), &scratch.project().join("out/middle")));
    let window = Window::new(true);
    let mut files = Driver::new(&agent(&scratch, Allowed { consent: Some(window.clone() as Arc<dyn Consent>), ..Allowed::default() }));
    assert_eq!(files.exists("out/stale"), (false, false));
    match files.write_text("out/stale", "x") {
        NativeOutcome::Fail { category: "io.not_allowed", code: 0, message } => assert!(message.contains("leads nowhere"), "{message}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(files.fails("read_text", vec![text("out/stale"), Value::NONE]), ("io.not_allowed", 0));
    assert_eq!(files.fails("create_folder", vec![text("out/stale"), Value::NONE]), ("io.not_allowed", 0));
    assert!(!scratch.outside().join("gone").exists(), "nothing made where it leads");
    assert_eq!(files.fails("exists", vec![text("out/middle/x"), Value::NONE]), ("io.not_allowed", 0), "in the middle");
    assert!(ok(&files.call("rename", vec![text("out/stale"), text("out/old"), Value::NONE])));
    assert!(std::fs::symlink_metadata(scratch.project().join("out/old")).unwrap().file_type().is_symlink(), "the link moved");
    assert!(ok(&files.call("delete", vec![text("out/old"), Value::NONE])));
    assert!(std::fs::symlink_metadata(scratch.project().join("out/old")).is_err());
    assert_eq!(window.asked.load(Ordering::SeqCst), 0, "inside, no question");
}
