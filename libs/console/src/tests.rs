//! `console` against `libs/console/README.md` and `docs/io.md`, section 5. Every expected value is worked out by hand from those
//! rules and says which; none comes from the output of `console`. The calls run as the scheduler steps them: started, then
//! stepped at the time of the clock of the run.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::sync::{Arc, Mutex};

use labcraft_runtime::Value;
use labcraft_runtime::native::{
    CONSOLE_LINES, CallContext, CallId, Context, LOG_BUDGET, LibraryRun, LogBudget, Mode, NativeLibrary, NativeOutcome, Start, Step,
};

use crate::Console;

const MS: i64 = 1_000_000;

fn start(console: &Console, budget: LogBudget, mode: Mode, context: &Context) -> Box<dyn LibraryRun> {
    console.start_run(Start { library: 0, simulation: None, budget, mode, context })
}

fn write(run: &mut dyn LibraryRun, at: i64, text: &str) -> Step {
    let call = run.call("write_line", vec![Value::String(text.into())]).expect("the library has this function");
    run.step(call, CallContext::at(at))
}

fn texts(run: &dyn LibraryRun) -> Vec<(i64, String)> {
    run.console().lines.iter().map(|line| (line.at, line.text.kept.clone())).collect()
}

/// io.md 5: the lines are kept in the order the calls are stepped, each with its time on the clock of the run, and the call
/// never fails: its one output, `err`, is `none`.
#[test]
fn the_lines_are_kept_in_order_with_their_times() {
    let mut run = start(&Console::new(), LogBudget::new(LOG_BUDGET), Mode::Deterministic, &Context::default());
    for (at, text) in [(0, "a"), (5 * MS, "b")] {
        match write(&mut *run, at, text) {
            Step::Done(NativeOutcome::Outputs(outputs)) => assert!(matches!(outputs[..], [Value::Error(None)]), "{outputs:?}"),
            other => panic!("a call of write_line ends at its first step: {other:?}"),
        }
    }
    // By hand: `a` at 0, `b` at 5 ms.
    assert_eq!(texts(&*run), [(0, "a".to_owned()), (5 * MS, "b".to_owned())]);
    assert_eq!(run.console().more, 0);
    assert!(run.console().lines.iter().all(|line| !line.text.hex && line.text.length == 1));
}

/// io.md 5: a `\n` in a text starts another line where it is shown; the report keeps the text as given, one entry.
#[test]
fn a_text_with_a_line_feed_is_one_entry() {
    let mut run = start(&Console::new(), LogBudget::new(LOG_BUDGET), Mode::Deterministic, &Context::default());
    write(&mut *run, 0, "x\ny");
    assert_eq!(texts(&*run), [(0, "x\ny".to_owned())]);
}

/// io.md 5: each line goes to the sink of the host as it comes, with its time and its text as given, before the run ends; a
/// host with no sink keeps the report alone.
#[test]
fn each_line_goes_to_the_sink_of_the_host_as_it_comes() {
    let seen: Arc<Mutex<Vec<(i64, String)>>> = Arc::default();
    let sink = {
        let seen = Arc::clone(&seen);
        move |at: i64, text: &str| seen.lock().unwrap().push((at, text.to_owned()))
    };
    let mut run = start(&Console::with_sink(Arc::new(sink)), LogBudget::new(LOG_BUDGET), Mode::RealTime, &Context::default());
    write(&mut *run, 7, "a");
    assert_eq!(*seen.lock().unwrap(), [(7, "a".to_owned())], "seen at once, the run still going");
    write(&mut *run, 9, "b\nc");
    assert_eq!(*seen.lock().unwrap(), [(7, "a".to_owned()), (9, "b\nc".to_owned())]);
    // The report keeps them too, whatever the host does.
    assert_eq!(texts(&*run).len(), 2);
}

/// Issue 236: it needs no consent, works under a simulation file, in both modes: nothing in what the run is given changes it.
#[test]
fn it_works_in_both_modes_with_a_simulation_file_and_an_agent() {
    for mode in [Mode::Deterministic, Mode::RealTime] {
        let agent = Context {
            simulation_file: true,
            started_by: labcraft_runtime::io::StartedBy::Agent {
                client: "agent".to_owned(),
                rights: labcraft_runtime::io::Rights::of_run(labcraft_runtime::io::Allowed::default(), "r1", "agent", None),
            },
            ..Context::default()
        };
        for context in [Context::default(), agent] {
            let mut run = start(&Console::new(), LogBudget::new(LOG_BUDGET), mode, &context);
            write(&mut *run, 0, "T = 23.5");
            assert_eq!(texts(&*run), [(0, "T = 23.5".to_owned())]);
        }
    }
}

/// Issue 236 and commands.md 7: 10,001 lines written, 10,000 kept, the one past them counted in `more`. By hand:
/// 10,001 - 10,000 = 1.
#[test]
fn the_bound_is_10000_lines_and_the_rest_is_counted() {
    assert_eq!(CONSOLE_LINES, 10_000);
    let mut run = start(&Console::new(), LogBudget::new(LOG_BUDGET), Mode::Deterministic, &Context::default());
    for _ in 0..10_001 {
        write(&mut *run, 0, "x");
    }
    let kept = run.console();
    assert_eq!((kept.lines.len(), kept.more), (10_000, 1));
    // The first line kept is the first written, the start of what the program wrote.
    write(&mut *run, 0, "y");
    assert_eq!(run.console().more, 2);
    assert!(run.console().lines.iter().all(|line| line.text.kept == "x"));
}

/// commands.md 7: the lines are within the budget of `logs`, which the commands of the instruments share: a line costs its text
/// in bytes, at most four a code point kept, and 64. By hand: `ab` costs 2 + 64 = 66, so a budget of 132 keeps two lines of
/// two letters and counts the third, and every one after it.
#[test]
fn a_line_costs_its_text_and_64_bytes_from_the_budget_of_the_run() {
    let budget = LogBudget::new(132);
    let mut run = start(&Console::new(), budget.clone(), Mode::Deterministic, &Context::default());
    for _ in 0..3 {
        write(&mut *run, 0, "ab");
    }
    write(&mut *run, 0, "");
    let kept = run.console();
    assert_eq!((kept.lines.len(), kept.more, budget.left()), (2, 2, 0));
}

/// A text past 1,000 code points is kept as its first 1,000, with its length (commands.md 5). By hand: 1,200 `é` are 2,400
/// bytes and 1,200 code points; 1,000 are kept.
#[test]
fn a_long_text_is_kept_to_its_first_1000_code_points_with_its_length() {
    let mut run = start(&Console::new(), LogBudget::new(LOG_BUDGET), Mode::Deterministic, &Context::default());
    write(&mut *run, 0, &"é".repeat(1200));
    let line = &run.console().lines[0];
    assert_eq!((line.text.kept.chars().count(), line.text.length), (1000, 1200));
}

/// It has one function; another name is none of its. It describes no handle and holds no resource.
#[test]
fn it_has_one_function_and_no_resource() {
    let mut run = start(&Console::new(), LogBudget::new(LOG_BUDGET), Mode::Deterministic, &Context::default());
    assert!(run.call("write", vec![]).is_none());
    assert!(run.describe(labcraft_runtime::Handle::INVALID).is_none());
    assert_eq!(Console::new().name(), "console");
    assert!(Console::new().codes().is_empty());
    // A call stepped twice writes once.
    let call: CallId = run.call("write_line", vec![Value::String("once".into())]).unwrap();
    run.step(call, CallContext::at(0));
    run.step(call, CallContext::at(1));
    assert_eq!(run.console().lines.len(), 1);
}
