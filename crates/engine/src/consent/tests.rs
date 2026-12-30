//! The questions of the window (io.md 4; ide.md 8; issue #239). The expected values are read from io.md 4 and the issue's
//! "How to check", not from this code: the endpoint `tcp:10.0.0.5:5025` and its VISA name `TCPIP0::10.0.0.5::5025::SOCKET`
//! are those of io.md 4, and the 60 s those of the issue.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::sync::atomic::AtomicU64;
use std::thread::JoinHandle;

use super::*;

/// `text` in the form the desk compares paths in ([`real_form`]).
fn form(text: &str) -> PathBuf {
    real_form(Path::new(text)).unwrap()
}

/// A clock that the test moves.
#[derive(Default)]
struct Moved(AtomicU64);

impl Moved {
    fn advance(&self, by: Duration) {
        self.0.fetch_add(u64::try_from(by.as_nanos()).unwrap(), Ordering::SeqCst);
    }
}

impl Clock for Moved {
    fn real_ns(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
    fn utc_ns(&self) -> i64 {
        0
    }
}

fn new_desk() -> (Arc<Desk>, Arc<Moved>) {
    let clock = Arc::new(Moved::default());
    (Arc::new(Desk::new(ANSWER_WAIT, Arc::clone(&clock) as Arc<dyn Clock>, Box::new(|| {}))), clock)
}

fn endpoint() -> Reach {
    Reach::Endpoint { endpoint: "tcp:10.0.0.5:5025".to_owned(), given: "TCPIP0::10.0.0.5::5025::SOCKET".to_owned() }
}

/// The run `run` of `client` asks about `reach`, on a thread of its own, as the work of a call does.
fn asks(desk: &Arc<Desk>, run: &str, client: &str, reach: Reach) -> JoinHandle<bool> {
    let (desk, run, client) = (Arc::clone(desk), run.to_owned(), client.to_owned());
    std::thread::spawn(move || desk.ask(&Question { run: &run, client: &client, project: Some(Path::new("/p")), reach: &reach }))
}

/// At most this many looks of 5 ms, 10 s in all, at what a test waits for: no test hangs.
const TRIES: u32 = 2_000;

/// The first question that waits, once one does.
fn asked(desk: &Desk) -> Asked {
    asked_where(desk, |_| true)
}

/// The question that waits and that `which` names, once it does.
fn asked_where(desk: &Desk, which: impl Fn(&Asked) -> bool) -> Asked {
    for _ in 0..TRIES {
        if let Some(found) = desk.pending().into_iter().find(|question| which(question)) {
            return found;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("no such question came: {:?}", desk.pending());
}

/// What the run that asked is told, once it is.
fn joined(asking: JoinHandle<bool>) -> bool {
    for _ in 0..TRIES {
        if asking.is_finished() {
            return asking.join().unwrap();
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the run still waits for its answer");
}

/// Asks, answers `answer`: the question asked, and what the run is told.
fn answered(desk: &Arc<Desk>, run: &str, client: &str, reach: Reach, answer: ConsentAnswer) -> (Asked, bool) {
    let asking = asks(desk, run, client, reach);
    let question = asked(desk);
    assert!(desk.answer(question.id, answer));
    (question, joined(asking))
}

/// As [`answered`]: what the run is told.
fn yes(desk: &Arc<Desk>, run: &str, client: &str, reach: Reach, answer: ConsentAnswer) -> bool {
    answered(desk, run, client, reach, answer).1
}

/// Whether `run` of `client` is allowed `reach`, answered at once with no question.
fn without_a_question(desk: &Arc<Desk>, run: &str, client: &str, reach: &Reach) -> bool {
    let asking = asks(desk, run, client, reach.clone());
    let told = joined(asking);
    assert!(desk.pending().is_empty(), "no question: {:?}", desk.pending());
    told
}

#[test]
fn a_question_waits_with_the_client_the_project_the_endpoint_and_the_name_given() {
    let (desk, _) = new_desk();
    let asking = asks(&desk, "r1", "claude", endpoint());
    let question = asked(&desk);
    assert_eq!(question.run, "r1");
    assert_eq!(question.client, "claude");
    assert_eq!(question.project.as_deref(), Some(Path::new("/p")));
    assert_eq!(question.reaches, Reaches::Endpoint { endpoint: "tcp:10.0.0.5:5025".to_owned(), given: "TCPIP0::10.0.0.5::5025::SOCKET".to_owned() });
    assert_eq!(question.seconds_left, 60);
    assert!(desk.take_changed(), "the window is told");
    // The run waits: its call has no answer yet.
    std::thread::sleep(Duration::from_millis(50));
    assert!(!asking.is_finished());
    assert!(desk.answer(question.id, ConsentAnswer::Refuse));
    assert!(!joined(asking));
    assert!(desk.pending().is_empty());
    assert!(!desk.answer(question.id, ConsentAnswer::ThisRun), "answered once");
}

#[test]
fn for_this_run_holds_for_the_run_and_a_new_run_asks_again() {
    let (desk, _) = new_desk();
    assert!(yes(&desk, "r1", "claude", endpoint(), ConsentAnswer::ThisRun));
    assert!(without_a_question(&desk, "r1", "claude", &endpoint()));
    let (question, allowed) = answered(&desk, "r2", "claude", endpoint(), ConsentAnswer::Refuse);
    assert_eq!((question.run.as_str(), allowed), ("r2", false));
}

#[test]
fn until_the_window_closes_holds_for_the_next_runs_of_the_client_and_dies_with_the_desk() {
    let (desk, _) = new_desk();
    assert!(yes(&desk, "r1", "claude", endpoint(), ConsentAnswer::UntilClosed));
    assert!(without_a_question(&desk, "r2", "claude", &endpoint()));
    // Another client is asked: the answer was for this one.
    let (question, allowed) = answered(&desk, "r3", "cursor", endpoint(), ConsentAnswer::Refuse);
    assert_eq!((question.client.as_str(), allowed), ("cursor", false));
    // The window closed: a new window has a new desk, which asks.
    let (desk, _) = new_desk();
    assert!(!yes(&desk, "r1", "claude", endpoint(), ConsentAnswer::Refuse));
}

#[test]
fn sixty_seconds_of_silence_refuse() {
    let (desk, clock) = new_desk();
    let asking = asks(&desk, "r1", "claude", endpoint());
    let question = asked(&desk);
    clock.advance(Duration::from_secs(59));
    assert_eq!(desk.pending()[0].seconds_left, 1);
    assert!(!asking.is_finished(), "59 s: it still waits");
    clock.advance(Duration::from_secs(1));
    assert!(!joined(asking), "60 s: refused");
    assert!(desk.pending().is_empty());
    assert!(!desk.answer(question.id, ConsentAnswer::UntilClosed), "too late");
}

#[test]
fn disconnecting_or_changing_the_policy_forgets_the_answers_of_the_client() {
    let (desk, _) = new_desk();
    assert!(yes(&desk, "r1", "claude", endpoint(), ConsentAnswer::UntilClosed));
    assert!(yes(&desk, "r2", "cursor", endpoint(), ConsentAnswer::UntilClosed));
    desk.forget("claude");
    assert!(without_a_question(&desk, "r3", "cursor", &endpoint()), "the other client keeps its answer");
    assert!(!yes(&desk, "r4", "claude", endpoint(), ConsentAnswer::Refuse));
    // For this run is forgotten too, within the run.
    assert!(yes(&desk, "r6", "gemini", endpoint(), ConsentAnswer::ThisRun));
    desk.forget("gemini");
    assert!(!yes(&desk, "r6", "gemini", endpoint(), ConsentAnswer::Refuse));
    desk.forget_all();
    assert!(!yes(&desk, "r5", "cursor", endpoint(), ConsentAnswer::Refuse));
}

#[test]
fn an_abort_takes_the_question_of_its_run_away() {
    let (desk, _) = new_desk();
    let asking = asks(&desk, "r1", "claude", endpoint());
    let question = asked(&desk);
    desk.withdraw("r2");
    assert_eq!(desk.pending().len(), 1, "another run");
    desk.withdraw("r1");
    assert!(!joined(asking));
    assert!(desk.pending().is_empty());
    assert!(!desk.answer(question.id, ConsentAnswer::ThisRun));
}

#[test]
fn the_answer_for_a_path_holds_for_its_folder() {
    let (desk, _) = new_desk();
    let path = |text: &str| Reach::Path(PathBuf::from(text));
    let (question, allowed) = answered(&desk, "r1", "claude", path("/data/bench/run1.csv"), ConsentAnswer::ThisRun);
    assert_eq!(question.reaches, Reaches::Path { path: form("/data/bench/run1.csv"), folder: form("/data/bench") });
    assert!(allowed);
    assert!(without_a_question(&desk, "r1", "claude", &path("/data/bench/run2.csv")));
    assert!(without_a_question(&desk, "r1", "claude", &path("/data/bench/day/run3.csv")));
    // Not the folder above, nor an endpoint.
    assert!(!yes(&desk, "r1", "claude", path("/data/other.csv"), ConsentAnswer::Refuse));
}

/// The ids of the questions that wait.
fn waiting(desk: &Desk) -> usize {
    desk.pending().len()
}

/// Defect 1 (review of #239): a question that waits for a client is refused when the client is forgotten (disconnected,
/// its policy changed) or AI turned off; another client's waits on.
#[test]
fn forgetting_a_client_refuses_its_questions_that_wait() {
    let (desk, _) = new_desk();
    let claude = asks(&desk, "r1", "claude", endpoint());
    let cursor = asks(&desk, "r2", "cursor", endpoint());
    asked_where(&desk, |question| question.client == "claude");
    asked_where(&desk, |question| question.client == "cursor");
    desk.forget("claude");
    assert!(!joined(claude));
    assert_eq!(desk.pending().iter().map(|question| question.client.as_str()).collect::<Vec<_>>(), ["cursor"]);
    desk.forget_all();
    assert!(!joined(cursor));
    assert_eq!(waiting(&desk), 0);
}

/// Defect 2: a run aborted is remembered; a question it still asks is refused at once.
#[test]
fn a_run_aborted_asks_nothing_more() {
    let (desk, _) = new_desk();
    desk.withdraw("r1");
    assert!(!without_a_question(&desk, "r1", "claude", &endpoint()));
    // Another run asks.
    assert!(yes(&desk, "r2", "claude", endpoint(), ConsentAnswer::ThisRun));
}

/// Defect 4 (decision of the owner, 2026-11-28): Refuse holds for the folder the question showed, for the rest of the run:
/// a second file there is refused without a question; a new run asks again.
#[test]
fn a_refusal_holds_for_the_folder_for_the_rest_of_the_run() {
    let (desk, _) = new_desk();
    let path = |text: &str| Reach::Path(PathBuf::from(text));
    assert!(!yes(&desk, "r1", "claude", path("/data/bench/run1.csv"), ConsentAnswer::Refuse));
    assert!(!without_a_question(&desk, "r1", "claude", &path("/data/bench/run2.csv")));
    assert!(yes(&desk, "r2", "claude", path("/data/bench/run2.csv"), ConsentAnswer::ThisRun));
}

/// Defect 5: an answer that allows settles the questions that wait and that it covers (the same endpoint, a path of the
/// same folder, for the same client); not those of another client, nor another folder.
#[test]
fn an_answer_settles_the_questions_that_it_covers() {
    let (desk, _) = new_desk();
    let path = |text: &str| Reach::Path(PathBuf::from(text));
    let first = asks(&desk, "r1", "claude", path("/data/bench/run1.csv"));
    let question = asked(&desk);
    let second = asks(&desk, "r1", "claude", path("/data/bench/run2.csv"));
    let elsewhere = asks(&desk, "r1", "claude", path("/data/other/run3.csv"));
    let other_client = asks(&desk, "r9", "cursor", path("/data/bench/run4.csv"));
    for _ in 0..TRIES {
        if waiting(&desk) == 4 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(waiting(&desk), 4);
    assert!(desk.answer(question.id, ConsentAnswer::UntilClosed));
    assert!(joined(first));
    assert!(joined(second), "settled by the answer for its folder");
    let mut left: Vec<String> = desk.pending().iter().map(|question| question.run.clone()).collect();
    left.sort();
    assert_eq!(left, ["r1", "r9"], "another folder, another client");
    desk.forget_all();
    assert!(!joined(elsewhere));
    assert!(!joined(other_client));
}

/// Decision of the owner, 2026-11-28: under a hidden name (io.md 5), or in a folder too wide (the root of a disk, the home
/// folder or a folder above it, the rule of `--allow-path`), an answer holds for the file alone.
#[test]
fn under_a_hidden_name_or_in_a_folder_too_wide_an_answer_holds_for_the_file_alone() {
    let clock: Arc<dyn Clock> = Arc::new(Moved::default());
    let desk = Arc::new(Desk::new(ANSWER_WAIT, clock, Box::new(|| {})).with_home(Some(PathBuf::from("/home/ada"))));
    let path = |text: &str| Reach::Path(PathBuf::from(text));
    let file_alone = |text: &str| Reaches::Path { path: form(text), folder: form(text) };
    // In the project `/p`, under `.git`.
    let (question, allowed) = answered(&desk, "r1", "claude", path("/p/.git/hooks/pre-commit"), ConsentAnswer::ThisRun);
    assert_eq!((question.reaches, allowed), (file_alone("/p/.git/hooks/pre-commit"), true));
    let other = asks(&desk, "r1", "claude", path("/p/.git/hooks/post-merge"));
    desk.answer(asked(&desk).id, ConsentAnswer::Refuse);
    assert!(!joined(other), "asked again: the answer was for the other file");
    // A file of the home folder, and one at the root of a disk.
    for (run, file) in [("r2", "/home/ada/notes.txt"), ("r3", "/notes.txt")] {
        let (question, _) = answered(&desk, run, "claude", path(file), ConsentAnswer::ThisRun);
        assert_eq!(question.reaches, file_alone(file));
    }
    // Below the home folder, the folder as before.
    let (question, _) = answered(&desk, "r4", "claude", path("/home/ada/bench/run1.csv"), ConsentAnswer::ThisRun);
    assert_eq!(question.reaches, Reaches::Path { path: form("/home/ada/bench/run1.csv"), folder: form("/home/ada/bench") });
}

/// Defect 6: the seconds left are rounded up, never 0 while the question waits.
#[test]
fn the_seconds_left_are_rounded_up() {
    let (desk, clock) = new_desk();
    let asking = asks(&desk, "r1", "claude", endpoint());
    asked(&desk);
    clock.advance(Duration::from_millis(59_500));
    assert_eq!(desk.pending()[0].seconds_left, 1, "half a second left");
    clock.advance(Duration::from_millis(400));
    assert_eq!(desk.pending()[0].seconds_left, 1, "a tenth of a second left");
    clock.advance(Duration::from_millis(100));
    assert!(!joined(asking));
}

/// A folder of its own for a test, outside the repository, made canonical, with `data/bench` in it: the paths of
/// [`Desk`] are compared in the form of [`real`], so the tests of forms use real folders.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let path = std::env::temp_dir().join(format!("labcraft-consent-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(path.join("data/bench")).unwrap();
        std::fs::create_dir_all(path.join("home/ada")).unwrap();
        Scratch(std::fs::canonicalize(path).unwrap())
    }

    fn at(&self, rest: &str) -> PathBuf {
        self.0.join(rest)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Review of #239, defect 1: a question settled by another answer makes no rule of its own. `bench` (a folder, whose
/// answer would cover `data`) is settled by the answer for `bench/run1.csv`, which covers `bench` alone: a file of `data`
/// beside `bench` is still asked.
#[test]
fn a_question_settled_by_another_answer_widens_nothing() {
    let scratch = Scratch::new("settled");
    let (desk, _) = new_desk();
    let file = asks(&desk, "r1", "claude", Reach::Path(scratch.at("data/bench/run1.csv")));
    let question = asked(&desk);
    let folder = asks(&desk, "r1", "claude", Reach::Path(scratch.at("data/bench")));
    asked_where(&desk, |other| other.id != question.id);
    assert!(desk.answer(question.id, ConsentAnswer::ThisRun));
    assert!(joined(file));
    assert!(joined(folder), "settled by the answer for its folder");
    let beside = asks(&desk, "r1", "claude", Reach::Path(scratch.at("data/other.csv")));
    let asked_beside = asked(&desk);
    assert_eq!(asked_beside.reaches, Reaches::Path { path: scratch.at("data/other.csv"), folder: scratch.at("data") });
    desk.answer(asked_beside.id, ConsentAnswer::Refuse);
    assert!(!joined(beside));
}

/// Review of #239, defect 3: paths are compared in one form. A `..` that climbs out of a folder allowed is asked; a `..`
/// below what exists is refused at once; the home folder given in another form still covers its files alone.
#[test]
fn paths_are_compared_in_one_form() {
    let scratch = Scratch::new("forms");
    let clock: Arc<dyn Clock> = Arc::new(Moved::default());
    let home = scratch.at("home/ada/../ada");
    let desk = Arc::new(Desk::new(ANSWER_WAIT, clock, Box::new(|| {})).with_home(Some(home)));
    assert!(yes(&desk, "r1", "claude", Reach::Path(scratch.at("data/bench/run1.csv")), ConsentAnswer::ThisRun));
    // On a system that ignores case, another case of an allowed folder is that folder.
    if cfg!(windows) {
        assert!(without_a_question(&desk, "r1", "claude", &Reach::Path(scratch.at("DATA/BENCH/run2.csv"))));
    }
    // `bench/../x.csv` is `x.csv` of `data`: not under `bench`, so asked.
    let out = asks(&desk, "r1", "claude", Reach::Path(scratch.at("data/bench/../x.csv")));
    let question = asked(&desk);
    assert_eq!(question.reaches, Reaches::Path { path: scratch.at("data/x.csv"), folder: scratch.at("data") });
    desk.answer(question.id, ConsentAnswer::Refuse);
    assert!(!joined(out));
    // A `..` below what exists has no form: refused, with no question. Windows reads `..` by the text of the path, as it
    // opens one: there the path has a form, above `data`, and is asked as any other.
    if !cfg!(windows) {
        assert!(!without_a_question(&desk, "r1", "claude", &Reach::Path(scratch.at("data/missing/../../../x.csv"))));
    }
    // A file of the home folder, given through `..`: that file alone.
    let (question, _) = answered(&desk, "r2", "claude", Reach::Path(scratch.at("home/ada/notes.txt")), ConsentAnswer::ThisRun);
    assert_eq!(question.reaches, Reaches::Path { path: scratch.at("home/ada/notes.txt"), folder: scratch.at("home/ada/notes.txt") });
}

/// A shipped library `ask` for the runs of these tests: `ask.touch(path)` reaches a path as `file` would (io.md 5), with
/// the right of io.md 4.
const TOUCH: &str = "labcraft 1\n\nextern rust(crate: \"test\", function: \"touch\")\nfn touch(path: string, err: error = none) -> (err: error)\n";
const MANIFEST: &str = "name = \"ask\"\nversion = \"0.1.0\"\ndescription = \"test\"\ncategories = [\"io.not_allowed\"]\n";

struct Touch;

struct TouchRun {
    context: labcraft_runtime::io::Context,
    paths: std::collections::HashMap<u64, String>,
    answers: std::collections::HashMap<u64, Box<dyn std::any::Any + Send>>,
    next: u64,
}

impl labcraft_runtime::native::NativeLibrary for Touch {
    fn name(&self) -> &str {
        "ask"
    }
    fn codes(&self) -> &'static [labcraft_runtime::native::LibraryCode] {
        &[]
    }
    fn start_run(&self, start: labcraft_runtime::native::Start<'_>) -> Box<dyn labcraft_runtime::native::LibraryRun> {
        Box::new(TouchRun { context: start.context.clone(), paths: Default::default(), answers: Default::default(), next: 0 })
    }
}

impl labcraft_runtime::native::LibraryRun for TouchRun {
    fn call(&mut self, _: &str, inputs: Vec<labcraft_runtime::Value>) -> Option<labcraft_runtime::native::CallId> {
        self.next += 1;
        if let Some(labcraft_runtime::Value::String(path)) = inputs.first() {
            self.paths.insert(self.next, path.to_string());
        }
        Some(labcraft_runtime::native::CallId(self.next))
    }

    fn step(&mut self, call: labcraft_runtime::native::CallId, _: labcraft_runtime::native::CallContext) -> labcraft_runtime::native::Step {
        use labcraft_runtime::io::Judged;
        use labcraft_runtime::native::{NativeOutcome, Step};
        let reach = Reach::Path(PathBuf::from(self.paths.get(&call.0).cloned().unwrap_or_default()));
        let judged = match self.answers.remove(&call.0) {
            Some(done) => self.context.answered(&reach, done),
            None => match self.context.judge(&reach) {
                Judged::Allowed => Ok(()),
                Judged::NotAllowed(outcome) => Err(outcome),
                Judged::Ask(job) => return Step::Blocking(job),
            },
        };
        Step::Done(match judged {
            Ok(()) => NativeOutcome::Outputs(vec![labcraft_runtime::Value::NONE]),
            Err(outcome) => outcome,
        })
    }

    fn resume(&mut self, call: labcraft_runtime::native::CallId, done: Box<dyn std::any::Any + Send>) {
        self.answers.insert(call.0, done);
    }

    fn describe(&self, _: labcraft_runtime::Handle) -> Option<labcraft_runtime::native::HandleInfo> {
        None
    }

    fn release(&mut self, _: labcraft_runtime::Handle) {}
}

/// The real clock, for runs in real time.
struct Moving(std::time::Instant);

impl Clock for Moving {
    fn real_ns(&self) -> u64 {
        u64::try_from(self.0.elapsed().as_nanos()).unwrap_or(u64::MAX)
    }
    fn utc_ns(&self) -> i64 {
        0
    }
}

/// A session of the project `/p` holding `program` as `f.lcf`, with the library `ask`, the real clock, and `desk` as the
/// question of its agents.
#[expect(clippy::disallowed_methods, reason = "a test on the desktop, never in WASM")]
fn session_with(program: &str, desk: &Arc<Desk>) -> crate::Session {
    let memory = Arc::new(crate::Memory::new());
    memory.put("/p/f.lcf", program);
    let shipped = crate::Shipped::new(vec![crate::ShippedLibrary {
        name: "ask",
        manifest: MANIFEST,
        files: vec![crate::ShippedFile { name: "touch.lcf", bytes: TOUCH.as_bytes() }],
        simulations: Vec::new(),
    }]);
    let config = crate::Config {
        root: PathBuf::from("/p"),
        lib_paths: Vec::new(),
        limits: labcraft_types::Limits::default(),
        shipped,
        natives: vec![Arc::new(Touch)],
        clock: Arc::new(Moving(std::time::Instant::now())),
        process: 7,
    };
    let mut session = crate::Session::new(memory as Arc<dyn crate::Workspace>, config, false).unwrap();
    session.allow_agents(Allowed { consent: Some(Arc::clone(desk) as Arc<dyn Consent>), ..Allowed::default() });
    session
}

/// `path` as a program writes it in a string: with `/`, without the `\\?\` of a canonical path of Windows.
fn literal(path: &Path) -> String {
    let shown = path.display().to_string();
    shown.strip_prefix(r"\\?\").unwrap_or(&shown).replace('\\', "/")
}

/// Starts `params` as the agent `claude`: the id of the run.
fn start(session: &mut crate::Session, params: serde_json::Value) -> String {
    let started = session.execute_as(&crate::Author::Agent("claude".to_owned()), "run.start", &params).unwrap();
    started["run"].as_str().unwrap().to_owned()
}

/// Review of #239, defect 2: forgetting a client reaches a run already going. The run opens a path, allowed For this
/// run, waits, then opens it again: the client forgotten meanwhile, the second open asks again, and refused it gets
/// `io.not_allowed`.
#[test]
fn forgetting_a_client_reaches_its_run_already_going() {
    let scratch = Scratch::new("going");
    let file = literal(&scratch.at("data/bench/run1.csv"));
    let program = format!(
        "labcraft 1\n\nuse ask\nuse time\n\nfn f() -> (err: error) {{\n    a = ask.touch(\"{file}\")\n    w = time.wait(500 ms, err: a)\n    err = ask.touch(\"{file}\", err: w)\n}}\n"
    );
    let (desk, _) = new_desk();
    let mut session = session_with(&program, &desk);
    let run = start(&mut session, serde_json::json!({ "function": "f", "mode": "real_time", "wait": "0 s", "trace": "none" }));
    desk.answer(asked(&desk).id, ConsentAnswer::ThisRun);
    desk.forget("claude");
    let again = asked(&desk);
    assert_eq!(again.run, run, "asked again, in the same run");
    desk.answer(again.id, ConsentAnswer::Refuse);
    let report = session.execute("run.wait", &serde_json::json!({ "run": run, "wait": "30 s" })).unwrap();
    let err = report["outputs"].as_array().unwrap().iter().find(|output| output["name"] == "err").unwrap()["value"].clone();
    assert_eq!((report["status"].as_str(), err["category"].as_str()), (Some("error"), Some("io.not_allowed")), "{report}");
}

/// Review of #239, defect 4: a run that ends with no abort, here on its timeout, takes its question away as it ends: the
/// window no longer shows it. The test does not look for the question before the run ends: the run can end, and take it
/// away, before the test looks, or end on its timeout before its work asks at all.
/// Either way, once it has ended no question waits.
#[test]
fn a_run_that_ends_on_its_timeout_takes_its_question_away() {
    let scratch = Scratch::new("timeout");
    let file = literal(&scratch.at("data/bench/run1.csv"));
    let program = format!("labcraft 1\n\nuse ask\n\nfn f() -> (err: error) {{\n    err = ask.touch(\"{file}\")\n}}\n");
    let (desk, _) = new_desk();
    let mut session = session_with(&program, &desk);
    let params = serde_json::json!({ "function": "f", "mode": "real_time", "wait": "0 s", "trace": "none", "timeout": "200 ms" });
    let run = start(&mut session, params);
    let report = session.execute("run.wait", &serde_json::json!({ "run": run, "wait": "30 s" })).unwrap();
    assert_ne!(report["status"], "running", "{report}");
    assert!(desk.pending().is_empty(), "{:?}", desk.pending());
}

/// Decision of the owner, 2026-11-28 (E1): a folder allowed does not cover the hidden names below it: a path under one asks
/// its own question.
#[test]
fn a_folder_allowed_does_not_cover_the_hidden_names_below_it() {
    let (desk, _) = new_desk();
    let path = |text: &str| Reach::Path(PathBuf::from(text));
    assert!(yes(&desk, "r1", "claude", path("/data/bench/run1.csv"), ConsentAnswer::ThisRun));
    assert!(without_a_question(&desk, "r1", "claude", &path("/data/bench/day/run2.csv")));
    let (question, allowed) = answered(&desk, "r1", "claude", path("/data/bench/.cache/run3.csv"), ConsentAnswer::Refuse);
    assert_eq!(
        (question.reaches, allowed),
        (Reaches::Path { path: form("/data/bench/.cache/run3.csv"), folder: form("/data/bench/.cache/run3.csv") }, false)
    );
}

/// Decisions of the owner, 2026-11-28 (E2, E3): a question unanswered in 60 s is refused, and so is every later question
/// of its run, at once, with no question and no wait (so a run excludes at most one wait of 60 s from `--max-real-time`);
/// what an answer allows already still is; another run asks.
#[test]
fn after_a_question_unanswered_the_run_asks_nothing_more() {
    let (desk, clock) = new_desk();
    let path = |text: &str| Reach::Path(PathBuf::from(text));
    assert!(yes(&desk, "r1", "claude", path("/data/bench/run1.csv"), ConsentAnswer::ThisRun));
    let silent = asks(&desk, "r1", "claude", endpoint());
    asked(&desk);
    // Another question of the run waits meanwhile: refused with it.
    let meanwhile = asks(&desk, "r1", "claude", path("/data/other/run2.csv"));
    asked_where(&desk, |question| matches!(question.reaches, Reaches::Path { .. }));
    clock.advance(ANSWER_WAIT);
    assert!(!joined(silent));
    assert!(!joined(meanwhile));
    // Later: refused at once, with no question; what was allowed still is.
    assert!(!without_a_question(&desk, "r1", "claude", &path("/data/third/run3.csv")));
    assert!(without_a_question(&desk, "r1", "claude", &path("/data/bench/run4.csv")));
    // Another run asks again.
    assert!(yes(&desk, "r2", "claude", endpoint(), ConsentAnswer::ThisRun));
}

/// Decision of the owner, 2026-11-28 (E3): in deterministic mode, a run whose first question goes unanswered waits once:
/// its second question waits for nothing, so the real time it takes, and what `--max-real-time` leaves out of it, holds
/// one wait at most. By hand: the desk waits 300 ms; the run asks twice, `a` then `b` (spec 5.2, the global order); `a`
/// waits 300 ms and is refused, `b` is refused at once: the run takes less than two waits, 600 ms.
#[test]
#[expect(clippy::disallowed_methods, reason = "a test on the desktop, never in WASM")]
fn after_a_question_unanswered_a_second_waits_for_nothing() {
    let scratch = Scratch::new("unanswered");
    let (first, second) = (literal(&scratch.at("data/bench/run1.csv")), literal(&scratch.at("data/other/run2.csv")));
    let program = format!(
        "labcraft 1\n\nuse ask\nuse errors\n\nfn f() -> (err: error) {{\n    a = ask.touch(\"{first}\")\n    b = ask.touch(\"{second}\")\n    err = errors.merge(a, b)\n}}\n"
    );
    let clock: Arc<dyn Clock> = Arc::new(Moving(std::time::Instant::now()));
    let desk = Arc::new(Desk::new(Duration::from_millis(300), clock, Box::new(|| {})));
    let mut session = session_with(&program, &desk);
    let run = start(&mut session, serde_json::json!({ "function": "f", "wait": "0 s", "trace": "none" }));
    let report = session.execute("run.wait", &serde_json::json!({ "run": run, "wait": "30 s" })).unwrap();
    assert_eq!(report["status"], "error", "{report}");
    let real_ms = report["clock"]["real_ms"].as_f64().unwrap();
    assert!((300.0..600.0).contains(&real_ms), "one wait, not two: {real_ms} ms");
}

/// io.md 4 (the rule of `runtime::io::real_form`, accepted by the owner on 2026-11-29): a path through a link that leads
/// nowhere has no form, since the system would follow the link where no answer judged it: refused, with no question. A test
/// on a system that does not let it make a link says so and checks nothing.
#[test]
fn a_path_through_a_link_that_leads_nowhere_is_refused_without_a_question() {
    let scratch = Scratch::new("dangling");
    let (link, nowhere) = (scratch.at("data/gone"), scratch.at("nowhere"));
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(&nowhere, &link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_dir(&nowhere, &link);
    #[cfg(not(any(unix, windows)))]
    let made: std::io::Result<()> = Err(std::io::Error::other("no links"));
    if let Err(error) = made {
        eprintln!("skipped: the system does not let this test make a link ({error})");
        return;
    }
    let (desk, _) = new_desk();
    assert!(!without_a_question(&desk, "r1", "claude", &Reach::Path(link.join("x.csv"))));
    assert!(!without_a_question(&desk, "r1", "claude", &Reach::Path(link)));
}
