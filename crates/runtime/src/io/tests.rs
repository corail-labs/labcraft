//! The table of io.md 3 and the rights of io.md 4, read from the documents; runs through the scheduler are in `run::tests`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use super::{Allowed, CATEGORIES, Consent, Context, Judged, Open, Question, Reach, Rights, StartedBy, open_real};
use crate::native::{Mode, NativeOutcome};

const IO: &str = include_str!("../../../../docs/io.md");

fn endpoint(name: &str) -> Reach {
    Reach::Endpoint { endpoint: name.to_owned(), given: name.to_owned() }
}

fn agent(allowed: Allowed) -> Context {
    Context {
        started_by: StartedBy::Agent { client: "client".to_owned(), rights: Rights::of_run(allowed, "r1", "client", None) },
        ..Context::default()
    }
}

fn category(outcome: &NativeOutcome) -> (&'static str, i64) {
    match outcome {
        NativeOutcome::Fail { category, code, .. } => (category, *code),
        NativeOutcome::Outputs(_) | NativeOutcome::Memory(_) => ("", -1),
    }
}

#[test]
fn the_categories_are_those_of_the_table_of_io_md_8() {
    let section = IO.split("## 8. Categories").nth(1).unwrap().split("\n## ").next().unwrap();
    let rows: Vec<&str> = section
        .lines()
        .filter_map(|line| line.strip_prefix("| `"))
        .filter_map(|rest| rest.split('`').next())
        .filter(|name| name.starts_with("io."))
        .collect();
    assert_eq!(rows, CATEGORIES);
}

#[test]
fn open_real_follows_the_table_of_io_md_3() {
    let tcp = endpoint("tcp:10.0.0.5:5025");
    let file = Context { simulation_file: true, ..Context::default() };
    // With `--sim FILE`: the device of the file, or not found; never the hardware; in both modes.
    for mode in [Mode::Deterministic, Mode::RealTime] {
        assert!(matches!(open_real(mode, &file, true, &tcp), Open::Simulated));
        assert!(matches!(open_real(mode, &file, false, &tcp), Open::NotFound));
    }
    // Without it: the hardware in real time; `io.needs_real_time`, code 0, in deterministic mode.
    assert!(matches!(open_real(Mode::RealTime, &Context::default(), false, &tcp), Open::Real));
    let Open::Fail(outcome) = open_real(Mode::Deterministic, &Context::default(), false, &tcp) else { panic!() };
    assert_eq!(category(&outcome), ("io.needs_real_time", 0));
}

#[test]
fn an_agent_reaches_what_it_was_allowed_and_nothing_else() {
    let allowed =
        Allowed { endpoints: ["tcp:10.0.0.5:502".to_owned()].into(), paths: vec![PathBuf::from("/data/bench")], consent: None, server: true };
    let context = agent(allowed);
    assert!(matches!(context.judge(&endpoint("tcp:10.0.0.5:502")), Judged::Allowed));
    // Names are exact (io.md 4): another port, or the same address by another name, is another endpoint.
    for other in ["tcp:10.0.0.5:503", "tcp:localhost:502"] {
        let Judged::NotAllowed(outcome) = context.judge(&endpoint(other)) else { panic!("{other}") };
        assert_eq!(category(&outcome), ("io.not_allowed", 0));
        let NativeOutcome::Fail { message, .. } = outcome else { panic!() };
        assert!(message.contains(&format!("--allow-hardware {other}")), "{message}");
    }
    // A folder of `--allow-path` and what is under it; not a folder beside it whose name starts the same.
    assert!(matches!(context.judge(&Reach::Path(PathBuf::from("/data/bench/run1.csv"))), Judged::Allowed));
    let Judged::NotAllowed(outcome) = context.judge(&Reach::Path(PathBuf::from("/data/bench2/run1.csv"))) else { panic!() };
    let NativeOutcome::Fail { message, .. } = outcome else { panic!() };
    assert!(message.contains("--allow-path"), "{message}");
    // The human has every right.
    assert!(matches!(Context::default().judge(&endpoint("tcp:10.0.0.6:1")), Judged::Allowed));
}

/// An agent of a host that neither asks nor was given rights reaches nothing, and is not told of options it was not started
/// with (decision of the owner, 2026-11-24).
#[test]
fn an_agent_of_a_host_that_does_not_ask_is_told_so() {
    for reach in [endpoint("tcp:10.0.0.5:502"), Reach::Path(PathBuf::from("/data/bench/run1.csv"))] {
        let Judged::NotAllowed(outcome) = agent(Allowed::default()).judge(&reach) else { panic!("{reach:?}") };
        assert_eq!(category(&outcome), ("io.not_allowed", 0));
        let NativeOutcome::Fail { message, .. } = outcome else { panic!() };
        assert!(message.contains("neither asks nor was given rights") && !message.contains("--allow"), "{message}");
    }
}

/// Answers the question as it is told, counting the questions; `panics` makes the host panic instead.
struct Window {
    yes: bool,
    panics: bool,
    asked: AtomicUsize,
}

impl Consent for Window {
    fn ask(&self, question: &Question<'_>) -> bool {
        // The question names the run and the client (io.md 4), which the host shows, and by which it takes it away.
        assert_eq!((question.run, question.client), ("r1", "client"));
        self.asked.fetch_add(1, Ordering::SeqCst);
        assert!(!self.panics, "the host panics, as the test asks");
        self.yes
    }
}

fn asking(yes: bool, panics: bool) -> (Context, Arc<Window>) {
    let window = Arc::new(Window { yes, panics, asked: AtomicUsize::new(0) });
    let context = agent(Allowed { consent: Some(Arc::clone(&window) as Arc<dyn Consent>), ..Allowed::default() });
    (context, window)
}

/// Runs the work of a question, as the runtime would, and reads its answer.
fn answer(context: &Context, reach: &Reach) -> Result<(), NativeOutcome> {
    match context.judge(reach) {
        Judged::Allowed => Ok(()),
        Judged::NotAllowed(outcome) => Err(outcome),
        Judged::Ask(job) => context.answered(reach, job()),
    }
}

#[test]
fn an_answer_holds_for_the_endpoint_for_the_rest_of_the_run() {
    for yes in [true, false] {
        let (context, window) = asking(yes, false);
        let tcp = endpoint("tcp:10.0.0.5:5025");
        // Through another name of one endpoint (a VISA name), the answer is the same: it holds for the endpoint (io.md 2, 4).
        let visa = Reach::Endpoint { endpoint: "tcp:10.0.0.5:5025".to_owned(), given: "TCPIP0::10.0.0.5::5025::SOCKET".to_owned() };
        assert_eq!(answer(&context, &tcp).is_ok(), yes);
        assert_eq!(answer(&context, &visa).is_ok(), yes);
        // A refusal holds for the run: not asked again. An answer that allows is asked of the host again at each open, so
        // that a host that forgets it reaches the run (review of #239); the host answers at once while it holds.
        let asked = if yes { 2 } else { 1 };
        assert_eq!(window.asked.load(Ordering::SeqCst), asked);
        // A refusal is `io.not_allowed`, code 0, and says it was refused in the window.
        if !yes {
            let outcome = answer(&context, &tcp).unwrap_err();
            assert_eq!(category(&outcome), ("io.not_allowed", 0));
            let NativeOutcome::Fail { message, .. } = outcome else { panic!() };
            assert!(message.contains("window"), "{message}");
        }
        // Another run starts with no answer.
        let again = agent(Allowed { consent: Some(Arc::clone(&window) as Arc<dyn Consent>), ..Allowed::default() });
        let _ = answer(&again, &tcp);
        assert_eq!(window.asked.load(Ordering::SeqCst), asked + 1);
    }
}

#[test]
fn a_question_asked_while_another_waits_waits_for_its_answer() {
    // A host whose window answers once the test says so: the second question, asked while the first waits, is not asked.
    struct Slow {
        asked: AtomicUsize,
        answer: Mutex<()>,
    }
    impl Consent for Slow {
        fn ask(&self, _: &Question<'_>) -> bool {
            self.asked.fetch_add(1, Ordering::SeqCst);
            let _held = self.answer.lock().unwrap();
            true
        }
    }
    let slow = Arc::new(Slow { asked: AtomicUsize::new(0), answer: Mutex::new(()) });
    let context = agent(Allowed { consent: Some(Arc::clone(&slow) as Arc<dyn Consent>), ..Allowed::default() });
    let tcp = endpoint("tcp:10.0.0.5:5025");
    let (Judged::Ask(first), Judged::Ask(second)) = (context.judge(&tcp), context.judge(&tcp)) else { panic!() };
    let held = slow.answer.lock().unwrap();
    let one = std::thread::spawn(first);
    while slow.asked.load(Ordering::SeqCst) == 0 {
        std::thread::yield_now();
    }
    let two = std::thread::spawn(second);
    // The second waits for the answer to the first before the window answers.
    let StartedBy::Agent { rights, .. } = &context.started_by else { panic!() };
    while rights.waits() == 0 {
        std::thread::yield_now();
    }
    drop(held);
    assert!(context.answered(&tcp, one.join().unwrap()).is_ok());
    assert!(context.answered(&tcp, two.join().unwrap()).is_ok());
    assert_eq!(slow.asked.load(Ordering::SeqCst), 1);
}

#[test]
fn a_host_that_panics_while_it_asks_answers_no() {
    let (context, window) = asking(true, true);
    let tcp = endpoint("tcp:10.0.0.5:5025");
    let Judged::Ask(job) = context.judge(&tcp) else { panic!() };
    // The runtime catches the panic of a job (10.4); the question is no then, and is not asked again.
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)).is_err());
    assert!(matches!(context.judge(&tcp), Judged::NotAllowed(_)));
    assert_eq!(window.asked.load(Ordering::SeqCst), 1);
}

#[test]
fn what_is_not_an_answer_is_no() {
    let (context, _) = asking(true, false);
    let tcp = endpoint("tcp:10.0.0.5:5025");
    let outcome = context.answered(&tcp, Box::new(42_u64)).unwrap_err();
    assert_eq!(category(&outcome), ("io.not_allowed", 0));
}

#[test]
fn an_answer_for_a_folder_holds_for_what_is_under_it() {
    let (context, window) = asking(true, false);
    // io.md 4: the human allows folder by folder; a file under a folder allowed is allowed, a folder beside it is asked.
    assert!(answer(&context, &Reach::Path(PathBuf::from("/data"))).is_ok());
    assert!(answer(&context, &Reach::Path(PathBuf::from("/data/a.csv"))).is_ok());
    assert!(answer(&context, &Reach::Path(PathBuf::from("/data/runs/b.csv"))).is_ok());
    // Each open asks the host again, which answers at once from its answer for `/data` (review of #239).
    assert_eq!(window.asked.load(Ordering::SeqCst), 3);
    assert!(answer(&context, &Reach::Path(PathBuf::from("/database/c.csv"))).is_ok());
    assert_eq!(window.asked.load(Ordering::SeqCst), 4);
}

#[test]
fn a_file_under_a_folder_whose_question_waits_waits_for_its_answer() {
    // A window that answers once the test lets it.
    struct Slow {
        asked: AtomicUsize,
        answer: Mutex<()>,
    }
    impl Consent for Slow {
        fn ask(&self, _: &Question<'_>) -> bool {
            self.asked.fetch_add(1, Ordering::SeqCst);
            let _held = self.answer.lock().unwrap();
            true
        }
    }
    let slow = Arc::new(Slow { asked: AtomicUsize::new(0), answer: Mutex::new(()) });
    let context = agent(Allowed { consent: Some(Arc::clone(&slow) as Arc<dyn Consent>), ..Allowed::default() });
    let StartedBy::Agent { rights, .. } = &context.started_by else { panic!() };
    let (folder, file) = (Reach::Path(PathBuf::from("/data")), Reach::Path(PathBuf::from("/data/a.csv")));
    let (Judged::Ask(first), Judged::Ask(second)) = (context.judge(&folder), context.judge(&file)) else { panic!() };
    // io.md 4, folder by folder: while the question of `/data` waits, one for a file under it waits for that answer.
    let held = slow.answer.lock().unwrap();
    let one = std::thread::spawn(first);
    while slow.asked.load(Ordering::SeqCst) == 0 {
        std::thread::yield_now();
    }
    let two = std::thread::spawn(second);
    while rights.waits() == 0 {
        std::thread::yield_now();
    }
    drop(held);
    assert!(context.answered(&folder, one.join().unwrap()).is_ok());
    assert!(context.answered(&file, two.join().unwrap()).is_ok());
    assert_eq!(slow.asked.load(Ordering::SeqCst), 1);
}

/// Review of #239: a host that stops allowing (its user forgot the answer) reaches a run already going: an open after it
/// asks the host again and is refused, though an earlier one of the same endpoint was allowed.
#[test]
fn an_answer_the_host_forgets_no_longer_holds_in_the_run() {
    struct Forgets(std::sync::atomic::AtomicBool);
    impl Consent for Forgets {
        fn ask(&self, _: &Question<'_>) -> bool {
            self.0.load(Ordering::SeqCst)
        }
    }
    let host = Arc::new(Forgets(std::sync::atomic::AtomicBool::new(true)));
    let context = agent(Allowed { consent: Some(Arc::clone(&host) as Arc<dyn Consent>), ..Allowed::default() });
    let tcp = endpoint("tcp:10.0.0.5:5025");
    assert!(answer(&context, &tcp).is_ok());
    host.0.store(false, Ordering::SeqCst);
    assert!(answer(&context, &tcp).is_err());
}

/// io.md 5 (decision of the owner, 2026-11-29): an `--allow-path` folder does not cover the hidden names below it, which
/// need one that names the hidden folder itself, or a folder below it; a hidden name above the folder allowed is the
/// human's choice, and covers what is below.
#[test]
fn allow_path_does_not_cover_the_hidden_names_below_it() {
    let paths = ["/data", "/p/.git/hooks", "/home/u/.config/bench"].map(PathBuf::from).to_vec();
    let context = agent(Allowed { paths, server: true, ..Allowed::default() });
    for allowed in ["/data/runs/a.csv", "/data", "/p/.git/hooks/pre-commit", "/home/u/.config/bench/a.toml"] {
        assert!(matches!(context.judge(&Reach::Path(PathBuf::from(allowed))), Judged::Allowed), "{allowed}");
    }
    for refused in ["/data/.git/config", "/data/runs/.cache/a", "/data/runs/.a.csv", "/p/.git/config", "/p/.git/hooks/.x"] {
        let Judged::NotAllowed(outcome) = context.judge(&Reach::Path(PathBuf::from(refused))) else { panic!("{refused}") };
        assert_eq!(category(&outcome), ("io.not_allowed", 0), "{refused}");
    }
}

/// io.md 4 (decision of the owner, 2026-11-28): nor does an answer for a folder cover the hidden names below it. A refusal of
/// `/data` holds for `/data/x.csv` with no question, and `/data/.git/config` asks its own; a question of `/data` that waits
/// leaves one under a hidden name below it to ask the host, not to wait for that answer.
#[test]
fn an_answer_for_a_folder_does_not_cover_the_hidden_names_below_it() {
    struct ByPath(AtomicUsize);
    impl Consent for ByPath {
        fn ask(&self, question: &Question<'_>) -> bool {
            self.0.fetch_add(1, Ordering::SeqCst);
            *question.reach != Reach::Path(PathBuf::from("/data"))
        }
    }
    let host = Arc::new(ByPath(AtomicUsize::new(0)));
    let context = agent(Allowed { consent: Some(Arc::clone(&host) as Arc<dyn Consent>), ..Allowed::default() });
    assert!(answer(&context, &Reach::Path(PathBuf::from("/data"))).is_err());
    assert!(answer(&context, &Reach::Path(PathBuf::from("/data/x.csv"))).is_err());
    assert_eq!(host.0.load(Ordering::SeqCst), 1, "the refusal holds for the folder");
    assert!(answer(&context, &Reach::Path(PathBuf::from("/data/.git/config"))).is_ok());
    assert_eq!(host.0.load(Ordering::SeqCst), 2, "asked of its own");

    struct Slow {
        asked: AtomicUsize,
        answer: Mutex<()>,
    }
    impl Consent for Slow {
        fn ask(&self, _: &Question<'_>) -> bool {
            self.asked.fetch_add(1, Ordering::SeqCst);
            let _held = self.answer.lock().unwrap();
            true
        }
    }
    let slow = Arc::new(Slow { asked: AtomicUsize::new(0), answer: Mutex::new(()) });
    let context = agent(Allowed { consent: Some(Arc::clone(&slow) as Arc<dyn Consent>), ..Allowed::default() });
    let StartedBy::Agent { rights, .. } = &context.started_by else { panic!() };
    let (folder, hidden) = (Reach::Path(PathBuf::from("/data")), Reach::Path(PathBuf::from("/data/.git/config")));
    let (Judged::Ask(first), Judged::Ask(second)) = (context.judge(&folder), context.judge(&hidden)) else { panic!() };
    let held = slow.answer.lock().unwrap();
    let one = std::thread::spawn(first);
    while slow.asked.load(Ordering::SeqCst) == 0 {
        std::thread::yield_now();
    }
    let two = std::thread::spawn(second);
    while slow.asked.load(Ordering::SeqCst) < 2 {
        std::thread::yield_now();
    }
    drop(held);
    assert!(context.answered(&folder, one.join().unwrap()).is_ok());
    assert!(context.answered(&hidden, two.join().unwrap()).is_ok());
    assert_eq!((slow.asked.load(Ordering::SeqCst), rights.waits()), (2, 0), "the hidden path asked the host, and waited for no other answer");
}

/// The real form of a path (io.md 4 and 5): the part that exists made canonical, then the rest as given; none when the rest
/// climbs with `..`, or when its first part is a link that leads nowhere.
#[test]
fn the_real_form_resolves_what_exists_and_keeps_the_rest() {
    let root = std::env::temp_dir().join(format!("labcraft-real-form-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("a/b")).unwrap();
    let root = std::fs::canonicalize(&root).unwrap();
    assert_eq!(super::real_form(&root.join("a/b")), Some(root.join("a/b")));
    assert_eq!(super::real_form(&root.join("a/./b/../b/new/deeper")), Some(root.join("a/b/new/deeper")));
    // A raw text with `..`, which `file` never gives (it reads `..` first): elsewhere `missing/..` does not resolve, so the
    // `..` is in the rest and there is no form. Windows reads `missing\..` by its text, so that start resolves; the search
    // by halves then lands on it here, though it may stop short of it in another path, which gives none, on the safe side.
    assert_eq!(super::real_form(&root.join("a/missing/../b")).is_none(), !cfg!(windows));
    #[cfg(unix)]
    let linked = std::os::unix::fs::symlink(root.join("nowhere"), root.join("a/gone"));
    #[cfg(windows)]
    let linked = std::os::windows::fs::symlink_dir(root.join("nowhere"), root.join("a/gone"));
    #[cfg(not(any(unix, windows)))]
    let linked: std::io::Result<()> = Err(std::io::Error::other("no links"));
    match linked {
        Ok(()) => assert_eq!(super::real_form(&root.join("a/gone/x")), None),
        Err(error) => eprintln!("skipped: the system does not let this test make a link ({error})"),
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// Review of #235: the real form of a path of 32,000 parts is found in a few calls to the system, not one per part.
#[test]
#[expect(clippy::disallowed_methods, reason = "a test on the desktop, never in WASM")]
fn the_real_form_of_a_long_path_is_found_quickly() {
    let long = std::env::temp_dir().join("a/".repeat(32_000)).join("x.txt");
    let started = std::time::Instant::now();
    let _ = super::real_form(&long);
    assert!(started.elapsed() < std::time::Duration::from_secs(5), "{:?}", started.elapsed());
}
