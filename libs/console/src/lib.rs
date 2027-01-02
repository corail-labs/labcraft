//! L6: the native body of the library `console` (`libs/console/README.md`, `docs/io.md`, section 5): the lines a program
//! writes with `console.write_line`. The library keeps them for the report of the run, in order, each with its time on the clock
//! of the run (`docs/commands.md`, section 7), and gives each to the [`Sink`] its host chose as it comes: stderr for
//! `labcraft-cli run`, nothing for `labcraft-cli mcp` (stdout carries the protocol) and for the IDE, which reads the lines in
//! the report that `run.status` gives (`docs/ide.md`, section 4).
//!
//! No crate of `crates/` depends on this one (`cargo xtask libs`): the apps link it and give it to the run.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable,
    clippy::indexing_slicing,
    clippy::string_slice
)]
#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::sync::Arc;

use labcraft_runtime::native::{
    CallContext, CallId, ConsoleLines, HandleInfo, LibraryCode, LibraryRun, LogBudget, NativeLibrary, NativeOutcome, Start, Step,
};
use labcraft_runtime::{Handle, Value};

#[cfg(test)]
mod tests;

/// The codes of `console`: none, since it has no simulation file and never fails.
pub const CODES: &[LibraryCode] = &[];

/// Where a host shows the lines as they come. A host that cannot take a line drops it: this never fails.
pub trait Sink: Send + Sync {
    /// A line the program wrote, at `at` nanoseconds on the clock of the run, with its text as given: a `\n` in it starts
    /// another line where it is shown.
    fn line(&self, at: i64, text: &str);
}

impl<F: Fn(i64, &str) + Send + Sync> Sink for F {
    fn line(&self, at: i64, text: &str) {
        self(at, text);
    }
}

/// The library `console`, as the run is given it, with the body of its host: the report keeps the lines whatever the host.
#[derive(Clone, Default)]
pub struct Console {
    sink: Option<Arc<dyn Sink>>,
}

impl std::fmt::Debug for Console {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Console").field("sink", &self.sink.is_some()).finish()
    }
}

impl Console {
    /// The report alone: for a host whose lines are the report's (`labcraft-cli mcp`, the IDE).
    pub fn new() -> Self {
        Console { sink: None }
    }

    /// The report, and `sink` for each line as it comes.
    pub fn with_sink(sink: Arc<dyn Sink>) -> Self {
        Console { sink: Some(sink) }
    }
}

impl NativeLibrary for Console {
    fn name(&self) -> &str {
        "console"
    }

    fn codes(&self) -> &'static [LibraryCode] {
        CODES
    }

    fn start_run(&self, start: Start<'_>) -> Box<dyn LibraryRun> {
        Box::new(ConsoleRun { budget: start.budget, sink: self.sink.clone(), kept: ConsoleLines::default(), calls: HashMap::new(), next: 0 })
    }
}

/// What one run of `console` holds: the lines it kept, and the calls that wait for their step.
struct ConsoleRun {
    budget: LogBudget,
    sink: Option<Arc<dyn Sink>>,
    kept: ConsoleLines,
    /// The text of each call started that waits for its step, by its number: a call leaves at its step.
    calls: HashMap<u64, Arc<str>>,
    /// The number of the next call.
    next: u64,
}

impl LibraryRun for ConsoleRun {
    fn call(&mut self, function: &str, inputs: Vec<Value>) -> Option<CallId> {
        if function != "write_line" {
            return None;
        }
        let text = match inputs.first() {
            Some(Value::String(text)) => Arc::clone(text),
            _ => Arc::from(""),
        };
        let id = self.next;
        self.next = self.next.wrapping_add(1);
        self.calls.insert(id, text);
        Some(CallId(id))
    }

    /// The line is written at the step, which the scheduler runs in the global order of spec 8: two calls the program does not
    /// order come in that order in deterministic mode, in any order in real time.
    fn step(&mut self, call: CallId, cx: CallContext) -> Step {
        if let Some(text) = self.calls.remove(&call.0) {
            self.kept.push(&self.budget, cx.now, &text);
            if let Some(sink) = &self.sink {
                sink.line(cx.now, &text);
            }
        }
        // It never fails. It is `always`: the run gives the error received on `err` in place of this (spec 7.2).
        Step::Done(NativeOutcome::Outputs(vec![Value::NONE]))
    }

    fn describe(&self, _handle: Handle) -> Option<HandleInfo> {
        None
    }

    fn release(&mut self, _handle: Handle) {}

    fn console(&self) -> ConsoleLines {
        self.kept.clone()
    }
}
