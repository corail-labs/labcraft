//! The run the window started (decisions of the owner, 2026-11-16): `run.start` with no wait, then `run.status` every
//! quarter of a second until the run ends, `run.abort` when the user stops it. The window never waits on an answer: it
//! reads it at a later frame. `run.start` and `run.status` answer at once; `run.abort` answers when the run has stopped,
//! and the commands sent meanwhile wait behind it on the session. The values of the run reach the canvas as those of any
//! run, by its trace.
//!
//! **What it runs on** (ide.md 4; io.md 9): the bench, a simulation file of the project or of `<labcraft>/`, given as `sim`,
//! or Real hardware, with no simulation file; and the clock, a toggle of the toolbar (#578): real time by default
//! (`mode: "real_time"`), so that real names reach the hardware and a `SIM::` name is not found (io.md 3), or the
//! simulated clock, on which Real hardware is the pure computation that no real name reaches (`io.needs_real_time`).

use kit_i18n::{Said, counts, says, tl};
use serde_json::{Value, json};

use crate::console::Console;
use crate::host::{Host, Reply, Texts};
use crate::queue_depths::QueueDepths;
use crate::refused::NotRun;

/// How often the window asks how the run goes.
pub const EVERY: f64 = 0.25;

/// The bench a run of the window runs on (ide.md 4), chosen in the `Run` panel; not kept between two launches. The clock
/// is apart, a setting of the user (`run.real_time`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunOn {
    /// A simulation file, as `project.describe` names it (`bench.toml`, `<labcraft>/visa/bench.toml`).
    File(String),
    /// No simulation file: in real time, real names reach the hardware (io.md 3); on the simulated clock, a real name
    /// gives `io.needs_real_time` and nothing reaches it.
    RealHardware,
}

impl RunOn {
    /// What the window says of it: Real hardware only where a run would reach it, in real time on a host that has the
    /// native libraries; No simulation otherwise.
    pub fn label(&self, real_time: bool, hardware: bool) -> String {
        match self {
            RunOn::File(file) => file.clone(),
            RunOn::RealHardware if real_time && hardware => tl!("Real hardware").to_owned(),
            RunOn::RealHardware => tl!("No simulation").to_owned(),
        }
    }

    /// What the status bar says of it (ide.md 2): a simulation file is said `Simulation`, its name being in the
    /// `Run` panel; the rest as `label` says it.
    pub fn short(&self, real_time: bool, hardware: bool) -> String {
        match self {
            RunOn::File(_) => tl!("Simulation").to_owned(),
            RunOn::RealHardware => self.label(real_time, hardware),
        }
    }

    /// Whether a run on it reaches the hardware: Real hardware in real time, where the host has the native libraries.
    pub fn reaches(&self, real_time: bool, hardware: bool) -> bool {
        *self == RunOn::RealHardware && real_time && hardware
    }
}

/// The bench of a run until the user chooses (ide.md 4): the simulation file of `example`, the function run in a copy of
/// the examples, even gone, so that the window says it; else the first one of the project among `files`, those that
/// `project.describe` lists, or Real hardware when it has none.
pub fn default_bench(files: &[String], example: Option<&str>) -> RunOn {
    let own = example.and_then(crate::catalog::simulation_of).map(str::to_owned);
    let first = || files.iter().find(|file| !file.starts_with("<labcraft>/")).cloned();
    own.or_else(first).map_or(RunOn::RealHardware, RunOn::File)
}

/// The simulation files the `Run` panel offers, as `project.describe` lists them, asked again after each check.
#[derive(Default)]
pub struct Simulations {
    checks: Option<u64>,
    asked: Option<Reply>,
    pub files: Vec<String>,
    /// `project.describe` answered once: `files` are those of the project, not an empty list for want of an answer.
    pub known: bool,
}

impl Simulations {
    /// Asks for the files now, whatever the check: a run about to start on a file looks whether it is still there.
    pub fn ask(&mut self, host: &dyn Host) {
        if self.asked.is_none() {
            self.asked = Some(host.send("project.describe", json!({})));
        }
    }

    /// Whether an answer of `project.describe` is still to come.
    pub fn waiting(&self) -> bool {
        self.asked.is_some()
    }

    /// Asks for the files again after a check, and takes them once they come: a file chosen in `on` that is no longer
    /// among them (deleted, renamed) is chosen no more, and the bench of the window is its default again.
    pub fn refresh(&mut self, host: &dyn Host, checks: u64, on: &mut Option<RunOn>) {
        if self.checks != Some(checks) && self.asked.is_none() {
            self.checks = Some(checks);
            self.asked = Some(host.send("project.describe", json!({})));
        }
        let Some(result) = self.asked.as_ref().and_then(Reply::take) else { return };
        self.asked = None;
        // A project that does not describe itself keeps the list it had: the panel still offers Real hardware.
        if let Ok(value) = result {
            let listed = value.get("simulations").and_then(Value::as_array).into_iter().flatten();
            self.files = listed.filter_map(|simulation| simulation.get("file").and_then(Value::as_str).map(str::to_owned)).collect();
            self.known = true;
            if matches!(on, Some(RunOn::File(file)) if !self.files.contains(file)) {
                *on = None;
            }
        }
    }
}

/// What a run is given beside its function and what it runs on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Given {
    /// The values of its panel, which the session splits into arguments and settings at 0 s (`panel`, commands.md 6.4): the
    /// operator window gives them, even none, so that a `button` that is an input is given released.
    pub panel: Option<serde_json::Map<String, Value>>,
    /// It runs in real time: the clock of the toolbar says so, or the operator window runs it (ide.md 2, 9).
    pub real_time: bool,
}

impl Given {
    /// Whether the operator window gives it: it alone gives the values of a panel.
    pub fn by_operator(&self) -> bool {
        self.panel.is_some()
    }
}

/// A run that the window follows.
pub struct Running {
    pub function: String,
    /// The id of the run, once the session gave it.
    run: Option<String>,
    /// The command asked and not answered yet: `run.start`, `run.status` or `run.abort`.
    asked: Option<Reply>,
    /// When to ask again.
    next: f64,
    /// Stop was asked; `run.abort` goes as soon as nothing else is asked.
    stop: bool,
    /// When the run started, on the clock of egui.
    pub started: f64,
    /// Whether it writes its trace (`Record values`).
    record: bool,
    /// The lines the run wrote so far, as its last report gave them (io.md 5): empty when it starts.
    console: Console,
    /// Its queues, for the tab `Run`.
    pub queues: QueueDepths,
    /// The run that ended, and the texts of its outputs, which the session gives at a later frame.
    finishing: Option<Finishing>,
    /// Started with `mode: "real_time"`.
    real_time: bool,
    /// The operator window started it, and says beside its own `Run` how it goes.
    by_operator: bool,
}

/// A run that ended, whose texts the session is still to give: the outcome is shown once they are there, so that the
/// panel never shows a value in its JSON form for want of a frame (review of #493).
struct Finishing {
    /// The final report of the run (commands.md 7).
    report: Value,
    /// It ran (it was not refused).
    ran: bool,
    /// The text of each output, asked of the session.
    texts: Texts,
}

/// What the window learns from the session at a frame.
#[derive(Debug, PartialEq)]
pub enum Heard {
    /// Nothing new: the run goes on.
    Going,
    /// The run ended: how it went.
    Ended(Outcome),
    /// A command of the run failed: its message.
    Failed(Said),
}

/// How a run ended by itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told {
    /// An error, a fault, or a refusal.
    pub failed: bool,
    /// In a few words.
    pub how: Said,
    /// The first error that a run that ended well lost: where its message leads.
    pub lost: Option<Box<Lost>>,
}

impl Told {
    /// A run that did not start, or that a command failed.
    pub(crate) fn failed(how: Said) -> Told {
        Told { failed: true, how, lost: None }
    }
}

/// An error that a run lost (spec 7.5): the node whose `err` output it came out of, wired nowhere.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lost {
    /// The node, after its function when it is not the one that was run, how many times, and the error, on one line.
    pub said: Said,
    pub function: String,
    pub node: String,
    pub file: String,
    pub line: u32,
    pub column: u32,
}

/// How a run the window started ended, for the `Run` panel.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    /// In a few words, then its outputs, one a line.
    pub said: Said,
    /// The errors it lost, the first [`LOST_SHOWN`].
    pub lost: Vec<Lost>,
    /// How many errors it lost besides.
    pub lost_more: u64,
    /// What there is to say of it outside the panel. None for a run aborted: the user did it.
    pub told: Option<Told>,
    /// It ran (it was not refused) and wrote no trace, since `Record values` was off: a trace on the disk is of an
    /// earlier run.
    pub unrecorded: bool,
    /// The lines it wrote, for the view `Console`.
    pub console: Console,
    /// It did not run, for this error.
    pub not_run: Option<Box<NotRun>>,
}

/// Nothing said, nothing lost.
impl Default for Outcome {
    fn default() -> Outcome {
        Outcome {
            said: Said::as_it_is(String::new()),
            lost: Vec::new(),
            lost_more: 0,
            told: None,
            unrecorded: false,
            console: Console::default(),
            not_run: None,
        }
    }
}

impl Running {
    /// Starts a run of `function` on `on`; `record`, whether it writes its trace (its values on the wires); `real_time`,
    /// the clock of the toolbar (ide.md 2).
    pub fn start(host: &dyn Host, function: &str, now: f64, record: bool, on: &RunOn, real_time: bool) -> Running {
        Running::start_given(host, function, now, record, on, Given { real_time, ..Given::default() })
    }

    /// [`Running::start`], with what the operator window gives the run (ide.md 9): the values of its panel, and real time
    /// whatever the toolbar says.
    pub fn start_given(host: &dyn Host, function: &str, now: f64, record: bool, on: &RunOn, given: Given) -> Running {
        let trace = if record { "file" } else { "none" };
        let mut params = serde_json::Map::new();
        params.insert("function".to_owned(), json!(function));
        params.insert("wait".to_owned(), json!("0 s"));
        params.insert("trace".to_owned(), json!(trace));
        if let RunOn::File(file) = on {
            params.insert("sim".to_owned(), json!(file));
        }
        let (real_time, by_operator) = (given.real_time, given.by_operator());
        if real_time {
            params.insert("mode".to_owned(), json!("real_time"));
        }
        if let Some(panel) = given.panel {
            params.insert("panel".to_owned(), Value::Object(panel));
        }
        let asked = host.send("run.start", Value::Object(params));
        Running {
            function: function.to_owned(),
            run: None,
            asked: Some(asked),
            next: now,
            stop: false,
            started: now,
            record,
            console: Console::default(),
            queues: QueueDepths::default(),
            finishing: None,
            real_time,
            by_operator,
        }
    }

    /// Whether it runs in real time: only such a run takes `run.set_element`, so only its panel is operated.
    pub fn real_time(&self) -> bool {
        self.real_time
    }

    pub fn by_operator(&self) -> bool {
        self.by_operator
    }

    /// The id of the run, once the session gave it.
    pub fn run(&self) -> Option<&str> {
        self.run.as_deref()
    }

    /// Asks to stop the run.
    pub fn stop(&mut self) {
        self.stop = true;
    }

    /// Reads how full its queues are, when the panel `Run` wants them (`run.queues`): whether to look again at the next frame.
    pub fn follow_queues(&mut self, host: &dyn Host, now: f64) -> bool {
        self.run.as_deref().is_some_and(|run| self.queues.follow(host, run, &self.function, now))
    }

    /// The lines the run wrote so far (io.md 5), for the view `Console`.
    pub fn console(&self) -> &Console {
        &self.console
    }

    /// The lines the run wrote, once it is let go.
    pub fn into_console(self) -> Console {
        self.console
    }

    /// Whether stop was asked.
    pub fn stopping(&self) -> bool {
        self.stop
    }

    /// How it goes, in a few words. `ended`, what the values of its panel say: the session reads the trace of a run that
    /// ended before it answers anything else (cli.md 7.4), so its report comes later than they do.
    pub fn said(&self, ended: bool, now: f64) -> Said {
        if ended || self.queues.ended || self.finishing.is_some() {
            return if self.record { says!("Finishing: reading the trace…") } else { says!("Finishing…") };
        }
        let seconds = format!("{:.0}", (now - self.started).max(0.0));
        if self.stop { says!("Running, stopping… {seconds} s", seconds) } else { says!("Running… {seconds} s", seconds) }
    }

    /// Takes the answer of the session, and asks the next thing.
    pub fn follow(&mut self, host: &dyn Host, now: f64) -> Heard {
        // A run that ended waits for the texts of its outputs, which the session gives at a later frame, as a command's
        // result comes: the window never waits on its session (architecture 12.7).
        if let Some(Finishing { report, ran, texts }) = self.finishing.take() {
            return match texts.take() {
                Some(texts) => {
                    let (lost, shown) = lost(&report);
                    Heard::Ended(Outcome {
                        said: outcome(&report, &self.function, &texts),
                        told: told(&report, &self.function, lost.first()),
                        lost_more: lost_count(&report).saturating_sub(shown),
                        lost,
                        unrecorded: ran && !self.record,
                        console: std::mem::take(&mut self.console),
                        not_run: refused(&report, &self.function).map(Box::new),
                    })
                }
                // Not yet: the run stays ended, waiting for the answer, and the window asks again next frame.
                None => {
                    self.finishing = Some(Finishing { report, ran, texts });
                    Heard::Going
                }
            };
        }
        if let Some(reply) = &self.asked {
            let Some(result) = reply.take() else { return Heard::Going };
            self.asked = None;
            let report = match result {
                Ok(report) => report,
                Err(error) => return Heard::Failed(Said::as_it_is(error.message)),
            };
            // A report with no room left for the field `console` keeps the lines heard before: they only grow in a run.
            if report.get("console").is_some() {
                self.console = Console::of_report(&report);
            }
            let status = report.get("status").and_then(Value::as_str);
            if status != Some("running") {
                let ran = status.is_some_and(|status| status != "refused");
                // A run that ended within its start keeps its id too: its panel still has its values to read (ide.md 3). A
                // refused run did not run: the panel keeps the values it shows.
                if self.run.is_none() && ran {
                    self.run = report.get("run").and_then(Value::as_str).map(str::to_owned);
                }
                // The text of each output, which the session kept for the run (cli.md 6.7): the panel shows it as the
                // command line does. A session that runs nothing gives none (the page of `labcraft-web`, D-22).
                let run = self.run.as_deref().or_else(|| report.get("run").and_then(Value::as_str));
                let texts = match run {
                    Some(run) => host.output_texts(run),
                    None => Texts::ready(Vec::new()),
                };
                self.finishing = Some(Finishing { report, ran, texts });
                return Heard::Going;
            }
            match report.get("run").and_then(Value::as_str) {
                Some(run) => self.run = Some(run.to_owned()),
                // Without its id, the run could be neither followed nor stopped.
                None if self.run.is_none() => return Heard::Failed(says!("the session gave no id for the run")),
                None => {}
            }
            self.next = now + EVERY;
        }
        let Some(run) = &self.run else { return Heard::Going };
        if self.stop {
            self.stop = false;
            self.asked = Some(host.send("run.abort", json!({ "run": run })));
        } else if now >= self.next {
            self.asked = Some(host.send("run.status", json!({ "run": run })));
        }
        Heard::Going
    }
}

fn text(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// How a run of `function` ended by itself, from its report, with the `first` error that it lost when it ended well; none when it was aborted.
fn told(report: &Value, function: &str, first: Option<&Lost>) -> Option<Told> {
    let status = report.get("status").and_then(Value::as_str).unwrap_or_default();
    let lost = first.filter(|_| status == "ok").cloned().map(Box::new);
    let mut how = ended(report, function);
    if let Some(lost) = &lost {
        how = match lost_count(report).saturating_sub(times(report.pointer("/lost_errors/0"))) {
            0 => says!("{how}, but {lost}", how, lost = &lost.said),
            others => {
                counts!(others, "{how}, but {lost}, and 1 other was lost", "{how}, but {lost}, and {n} others were lost", how, lost = &lost.said)
            }
        };
    }
    (status != "aborted").then_some(Told { failed: status != "ok", how, lost })
}

/// How many errors the panel `Run` shows lost, each on its line *(proposed)*.
pub const LOST_SHOWN: usize = 100;

/// How many times a node lost the error of this entry of `lost_errors` (commands.md 7).
fn times(entry: Option<&Value>) -> u64 {
    entry.and_then(|entry| entry.get("count")).and_then(Value::as_u64).unwrap_or(0)
}

/// How many errors a run lost, from its report.
fn lost_count(report: &Value) -> u64 {
    let given = report.get("lost_errors").and_then(Value::as_array).into_iter().flatten();
    let more = report.get("lost_errors_more").and_then(Value::as_u64).unwrap_or(0);
    given.fold(more, |total, entry| total.saturating_add(times(Some(entry))))
}

/// The errors that a run lost, from its report, and how many errors these lines count.
fn lost(report: &Value) -> (Vec<Lost>, u64) {
    let ran = text(report, "function");
    let entries = report.get("lost_errors").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    let entries = entries.get(..LOST_SHOWN).unwrap_or(entries);
    let lines = entries.iter().map(|entry| {
        let error = entry.get("error").cloned().unwrap_or_default();
        // A long message is cut in the report, with its length (commands.md 5).
        let message = error.get("message").map(|message| message.get("$head").unwrap_or(message)).and_then(Value::as_str).unwrap_or_default();
        // An entry without a count is one error.
        let count = times(Some(entry)).max(1);
        let of = Some(text(entry, "function")).filter(|of| *of != ran).map(|of| format!("{of} › ")).unwrap_or_default();
        // The line of a node without a name, `@7`, is nowhere on the diagram.
        let node = entry.get("calls").and_then(Value::as_str).map_or_else(|| text(entry, "node"), str::to_owned);
        // What a program gives is a value of the sentence, what it could hide in it escaped.
        let node = labcraft_types::printed::printable_line(&format!("{of}{node}"));
        let category = labcraft_types::printed::printable_line(&text(&error, "category"));
        let said = if message.is_empty() {
            counts!(count, "{node} lost an error: {category}", "{node} lost {n} errors: {category}", node, category)
        } else {
            let message = labcraft_types::printed::printable_line(message);
            counts!(count, "{node} lost an error: {category}: {message}", "{node} lost {n} errors: {category}: {message}", node, category, message)
        };
        let at = |pointer: &str| entry.pointer(pointer).and_then(Value::as_u64).and_then(|at| u32::try_from(at).ok()).unwrap_or(1);
        Lost {
            said,
            function: text(entry, "function"),
            node: text(entry, "node"),
            file: text(entry, "file"),
            line: at("/span/start/line"),
            column: at("/span/start/column"),
        }
    });
    (lines.collect(), entries.iter().fold(0, |total, entry| total.saturating_add(times(Some(entry)))))
}

/// How a run of `function` ended, in a few words, from its report (commands.md 7), and `texts`, the text of each of its
/// outputs that the session kept (cli.md 6.7).
pub fn outcome(report: &Value, function: &str, texts: &[Option<String>]) -> Said {
    let how = ended(report, function);
    // Its outputs, one a line, each in the text that the session kept for it, which is the one `labcraft-cli run`
    // writes: the panel and the command line agree by construction (cli.md 6.7; review of #493). Where there is no text,
    // a session that runs nothing (D-22), or the report cut the value whole, its JSON form, as the command line shows it.
    let outputs = report.get("outputs").and_then(Value::as_array).into_iter().flatten().enumerate().map(|(index, output)| {
        let value = output.get("value").cloned().unwrap_or_default();
        let shown = match texts.get(index).cloned().flatten() {
            Some(text) if value.get("$cut").is_none() => text,
            _ => value.to_string(),
        };
        let mut line = format!("{} = {}", text(output, "name"), shown);
        if line.chars().count() > 120 {
            line = line.chars().take(119).collect::<String>() + "…";
        }
        line
    });
    let lines: String = outputs.map(|line| format!("\n{line}")).collect();
    if lines.is_empty() { how } else { says!("{how}{lines}", how, lines) }
}

/// Why a run of `function` was refused, when its report says so.
fn refused(report: &Value, function: &str) -> Option<NotRun> {
    (report.get("status").and_then(Value::as_str) == Some("refused")).then(|| NotRun::of_report(report, function)).flatten()
}

/// How long a run took on the real clock, as it is written.
enum Took {
    Unknown,
    Millis(String),
    Seconds(String),
}

/// How a run of `function` ended, in a few words.
fn ended(report: &Value, function: &str) -> Said {
    let took = match report.get("clock").and_then(|clock| clock.get("real_ms")).and_then(Value::as_f64) {
        None => Took::Unknown,
        Some(ms) if ms < 1_000.0 => Took::Millis(format!("{ms:.0}")),
        Some(ms) => Took::Seconds(format!("{:.1}", ms / 1_000.0)),
    };
    match report.get("status").and_then(Value::as_str).unwrap_or_default() {
        "ok" => match took {
            Took::Unknown => says!("Ended"),
            Took::Millis(ms) => says!("Ended in {ms} ms", ms),
            Took::Seconds(seconds) => says!("Ended in {seconds} s", seconds),
        },
        "aborted" => match took {
            Took::Unknown => says!("Aborted"),
            Took::Millis(ms) => says!("Aborted in {ms} ms", ms),
            Took::Seconds(seconds) => says!("Aborted in {seconds} s", seconds),
        },
        "error" => {
            let error = report.get("error").map(|error| text(error, "message")).filter(|message| !message.is_empty());
            match (took, error) {
                (Took::Unknown, None) => says!("Ended with an error"),
                (Took::Millis(ms), None) => says!("Ended with an error in {ms} ms", ms),
                (Took::Seconds(seconds), None) => says!("Ended with an error in {seconds} s", seconds),
                (Took::Unknown, Some(message)) => says!("Ended with an error: {message}", message),
                (Took::Millis(ms), Some(message)) => says!("Ended with an error in {ms} ms: {message}", ms, message),
                (Took::Seconds(seconds), Some(message)) => says!("Ended with an error in {seconds} s: {message}", seconds, message),
            }
        }
        "fault" => {
            let fault = report.get("fault").cloned().unwrap_or_default();
            let fault = format!("{} {}", text(&fault, "code"), text(&fault, "message")).trim_end().to_owned();
            match (took, fault.is_empty()) {
                (Took::Unknown, true) => says!("Fault:"),
                (Took::Millis(ms), true) => says!("Fault in {ms} ms:", ms),
                (Took::Seconds(seconds), true) => says!("Fault in {seconds} s:", seconds),
                (Took::Unknown, false) => says!("Fault: {fault}", fault),
                (Took::Millis(ms), false) => says!("Fault in {ms} ms: {fault}", ms, fault),
                (Took::Seconds(seconds), false) => says!("Fault in {seconds} s: {fault}", seconds, fault),
            }
        }
        "refused" => refused(report, function).map_or_else(|| says!("Not run"), |not_run| not_run.said()),
        other => says!("Ended: {status}", status = other),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use labcraft_engine::CommandError;
    use labcraft_engine::view::Published;

    use super::*;
    use crate::host::Snapshot;

    /// A session that answers each command with the next of its answers, and keeps what it was asked.
    struct Scripted {
        answers: RefCell<Vec<Result<Value, CommandError>>>,
        asked: RefCell<Vec<(String, Value)>>,
        /// The texts it gives for the outputs of a run, as the engine writes them (cli.md 6.7).
        texts: Vec<Option<String>>,
        /// The runs whose texts it was asked for.
        asked_texts: RefCell<Vec<String>>,
    }

    impl Scripted {
        fn new(answers: Vec<Result<Value, CommandError>>) -> Scripted {
            Scripted { answers: RefCell::new(answers), asked: RefCell::new(Vec::new()), texts: Vec::new(), asked_texts: RefCell::new(Vec::new()) }
        }

        /// A session whose runs kept these texts.
        fn with_texts(answers: Vec<Result<Value, CommandError>>, texts: &[&str]) -> Scripted {
            Scripted { texts: texts.iter().map(|text| Some((*text).to_owned())).collect(), ..Scripted::new(answers) }
        }

        fn ids(&self) -> Vec<String> {
            self.asked.borrow().iter().map(|(id, _)| id.clone()).collect()
        }
    }

    impl Host for Scripted {
        fn send(&self, id: &str, params: Value) -> Reply {
            self.asked.borrow_mut().push((id.to_owned(), params));
            let mut answers = self.answers.borrow_mut();
            let answer = if answers.is_empty() { Err(CommandError::internal("no answer left")) } else { answers.remove(0) };
            Reply::ready(answer)
        }

        fn snapshot(&self) -> Snapshot {
            Snapshot { view: std::sync::Arc::new(Published::default()), ..Snapshot::default() }
        }

        fn set_zoom(&self, _function: &str, _zoom: f32) {}

        fn set_user_settings(&self, _keys: &serde_json::Map<String, Value>) {}

        fn set_gesture(&self, _gesture: Option<labcraft_engine::Gesture>) {}

        fn output_texts(&self, run: &str) -> Texts {
            self.asked_texts.borrow_mut().push(run.to_owned());
            Texts::ready(self.texts.clone())
        }
    }

    fn going(run: &str) -> Result<Value, CommandError> {
        Ok(json!({ "status": "running", "run": run }))
    }

    #[test]
    fn a_run_is_started_with_no_wait_then_followed_to_its_end() {
        let host = Scripted::new(vec![going("r1"), going("r1"), Ok(json!({ "status": "ok", "clock": { "real_ms": 12.0 } }))]);
        let mut running = Running::start(&host, "main", 0.0, false, &RunOn::RealHardware, false);
        assert_eq!(host.asked.borrow()[0].1, json!({ "function": "main", "wait": "0 s", "trace": "none" }));
        // The answer of `run.start`: the run goes on, asked again after a quarter of a second, not before.
        assert_eq!(running.follow(&host, 0.0), Heard::Going);
        assert_eq!(host.ids(), ["run.start"]);
        assert_eq!(running.follow(&host, 0.3), Heard::Going);
        assert_eq!(host.ids(), ["run.start", "run.status"]);
        assert_eq!(host.asked.borrow()[1].1, json!({ "run": "r1" }));
        assert_eq!(running.follow(&host, 0.4), Heard::Going);
        assert_eq!(running.follow(&host, 0.6), Heard::Going);
        assert_eq!(host.ids().len(), 2);
        // Asked at 0.7, its answer read at the frame after: the run ended, and the texts of its outputs are asked for.
        assert_eq!(running.follow(&host, 0.7), Heard::Going);
        assert_eq!(running.follow(&host, 0.8), Heard::Going);
        assert_eq!(host.asked_texts.borrow().as_slice(), ["r1"]);
        // The outcome comes at the frame after that, once the texts are there.
        assert_eq!(
            running.follow(&host, 0.8),
            Heard::Ended(Outcome {
                said: says!("Ended in {ms} ms", ms = "12"),
                told: Some(Told { failed: false, how: says!("Ended in {ms} ms", ms = "12"), lost: None }),
                unrecorded: true,
                ..Outcome::default()
            })
        );
    }

    #[test]
    fn a_run_whose_queues_say_that_it_ended_is_finishing_before_its_report_comes() {
        let queues = |ended: bool| Ok(json!({ "run": "r1", "ended": ended, "made": 0, "open": [] }));
        let host = Scripted::new(vec![going("r1"), queues(false), queues(true)]);
        let mut running = Running::start(&host, "main", 0.0, true, &RunOn::RealHardware, false);
        assert_eq!(running.follow(&host, 0.0), Heard::Going);
        let mut said = Vec::new();
        for now in [0.0, 0.1, 1.0, 1.1] {
            running.queues.wanted = true;
            running.follow_queues(&host, now);
            said.push(running.said(false, now).english());
        }
        assert_eq!(said, ["Running… 0 s", "Running… 0 s", "Running… 1 s", "Finishing: reading the trace…"]);
    }

    #[test]
    fn stop_aborts_the_run_once_its_id_is_known() {
        let host = Scripted::new(vec![going("r2"), Ok(json!({ "status": "aborted", "clock": { "real_ms": 2500.0 } }))]);
        let mut running = Running::start(&host, "main", 0.0, true, &RunOn::RealHardware, false);
        assert_eq!(host.asked.borrow()[0].1["trace"], "file");
        running.stop();
        // `run.start` answers first; then `run.abort`, at once, not after the quarter of a second.
        assert_eq!(running.follow(&host, 0.0), Heard::Going);
        assert_eq!(host.ids(), ["run.start", "run.abort"]);
        assert!(!running.stopping());
        // The run ended here; its texts come at the frame after, as for any run.
        assert_eq!(running.follow(&host, 0.0), Heard::Going);
        assert_eq!(
            running.follow(&host, 0.0),
            Heard::Ended(Outcome { said: says!("Aborted in {seconds} s", seconds = "2.5"), unrecorded: false, ..Outcome::default() })
        );
    }

    #[test]
    fn a_run_that_ends_within_the_start_or_fails_says_so() {
        let host = Scripted::new(vec![Ok(json!({ "status": "ok" }))]);
        let mut running = Running::start(&host, "main", 0.0, false, &RunOn::RealHardware, false);
        assert_eq!(running.follow(&host, 0.0), Heard::Going, "the report is there, the texts are not");
        assert_eq!(
            running.follow(&host, 0.0),
            Heard::Ended(Outcome {
                said: says!("Ended"),
                told: Some(Told { failed: false, how: says!("Ended"), lost: None }),
                unrecorded: true,
                ..Outcome::default()
            })
        );
        // Refused, it did not run: no trace is not for want of `Record values`. A refused run has no id to ask texts of.
        let host = Scripted::new(vec![Ok(json!({ "status": "refused" }))]);
        let refused = Outcome { said: says!("Not run"), told: Some(Told::failed(says!("Not run"))), unrecorded: false, ..Outcome::default() };
        let mut running = Running::start(&host, "main", 0.0, false, &RunOn::RealHardware, false);
        assert_eq!(running.follow(&host, 0.0), Heard::Going);
        assert_eq!(running.follow(&host, 0.0), Heard::Ended(refused));
        assert!(host.asked_texts.borrow().is_empty());
        // Going, but with no id to follow it or stop it by.
        let host = Scripted::new(vec![Ok(json!({ "status": "running" }))]);
        assert!(
            matches!(Running::start(&host, "main", 0.0, false, &RunOn::RealHardware, false).follow(&host, 0.0), Heard::Failed(message) if message.english().contains("no id"))
        );
        let host = Scripted::new(vec![Err(CommandError::internal("boom"))]);
        assert!(
            matches!(Running::start(&host, "main", 0.0, false, &RunOn::RealHardware, false).follow(&host, 0.0), Heard::Failed(message) if message.english().contains("boom"))
        );
    }

    /// #556: the answer of `run.start` can already be the end of the run (commands.md 6.4, `wait`). Its id is kept, as for a
    /// run that goes on, so that its panel is read after it (ide.md 3), and the texts of its outputs are asked of that run.
    #[test]
    fn a_run_that_ends_within_the_start_keeps_its_id() {
        let host = Scripted::with_texts(vec![Ok(json!({ "status": "ok", "run": "r7" }))], &["42.50"]);
        let mut running = Running::start(&host, "once", 0.0, false, &RunOn::RealHardware, false);
        assert_eq!(running.run(), None, "no answer yet");
        assert_eq!(running.follow(&host, 0.0), Heard::Going);
        assert_eq!(running.run(), Some("r7"));
        assert_eq!(host.asked_texts.borrow().as_slice(), ["r7"]);
        assert!(matches!(running.follow(&host, 0.0), Heard::Ended(_)));
        assert_eq!(host.ids(), ["run.start"], "an ended run is not asked about again");
        // Refused, it did not run: its id is not the run whose panel is read, and the panel keeps what it shows.
        let host = Scripted::new(vec![Ok(json!({ "status": "refused", "run": "r8" }))]);
        let mut running = Running::start(&host, "once", 0.0, false, &RunOn::RealHardware, false);
        assert_eq!(running.follow(&host, 0.0), Heard::Going);
        assert_eq!(running.run(), None);
    }

    /// ide.md 4 and io.md 9, #578: the bench is given as `sim` (a simulation file) or not at all (Real hardware); the clock
    /// is apart, `mode: "real_time"` in real time and no `mode` on the simulated clock, the default of `run.start`
    /// (commands.md 6.4). Real hardware is said only where a run reaches it. Worked out from those documents.
    #[test]
    fn the_bench_and_the_clock_are_given_to_run_start_apart() {
        let started = |on: RunOn, real_time: bool| {
            let host = Scripted::new(vec![going("r1")]);
            let running = Running::start(&host, "main", 0.0, false, &on, real_time);
            assert_eq!(running.real_time(), real_time);
            host.asked.borrow()[0].1.clone()
        };
        let file = || RunOn::File("bench.toml".to_owned());
        assert_eq!(started(file(), true), json!({ "function": "main", "wait": "0 s", "trace": "none", "sim": "bench.toml", "mode": "real_time" }));
        assert_eq!(started(file(), false), json!({ "function": "main", "wait": "0 s", "trace": "none", "sim": "bench.toml" }));
        assert_eq!(started(RunOn::RealHardware, true), json!({ "function": "main", "wait": "0 s", "trace": "none", "mode": "real_time" }));
        assert_eq!(started(RunOn::RealHardware, false), json!({ "function": "main", "wait": "0 s", "trace": "none" }));
        assert_eq!(RunOn::RealHardware.label(true, true), "Real hardware");
        assert_eq!(RunOn::RealHardware.label(false, true), "No simulation", "the simulated clock reaches nothing");
        assert_eq!(RunOn::RealHardware.label(true, false), "No simulation", "a host without the native libraries");
        assert_eq!(file().label(true, true), "bench.toml");
        assert!(RunOn::RealHardware.reaches(true, true));
        assert!(!RunOn::RealHardware.reaches(false, true) && !RunOn::RealHardware.reaches(true, false) && !file().reaches(true, true));
    }

    /// ide.md 9: the operator window gives `run.start` the values of its panel, even none, and real time on a simulation file
    /// too (commands.md 6.4). Worked out from those documents.
    #[test]
    fn what_the_operator_window_gives_goes_to_run_start() {
        let host = Scripted::new(vec![going("r1"), going("r2")]);
        let panel = serde_json::Map::from_iter([("volts".to_owned(), json!(2.0)), ("fast".to_owned(), json!(true))]);
        let on = RunOn::File("bench.toml".to_owned());
        let running = Running::start_given(&host, "soak", 0.0, false, &on, Given { panel: Some(panel), real_time: true });
        assert!(running.real_time());
        assert_eq!(
            host.asked.borrow()[0].1,
            json!({ "function": "soak", "wait": "0 s", "trace": "none", "sim": "bench.toml", "mode": "real_time",
                    "panel": { "volts": 2.0, "fast": true } })
        );
        Running::start_given(&host, "soak", 0.0, false, &on, Given { panel: Some(serde_json::Map::new()), real_time: true });
        assert_eq!(host.asked.borrow()[1].1["panel"], json!({}));
    }

    #[test]
    fn the_simulation_files_are_those_project_describe_lists() {
        let described = json!({ "simulations": [{ "file": "bench.toml", "valid": true }, { "file": "<labcraft>/visa/bench.toml" }] });
        let host = Scripted::new(vec![Ok(described)]);
        let mut simulations = Simulations::default();
        let mut on = Some(RunOn::File("bench.toml".to_owned()));
        simulations.refresh(&host, 1, &mut on);
        assert_eq!(simulations.files, ["bench.toml", "<labcraft>/visa/bench.toml"]);
        assert_eq!(on, Some(RunOn::File("bench.toml".to_owned())), "still there");
        // Not asked again before the next check.
        simulations.refresh(&host, 1, &mut on);
        assert_eq!(host.ids(), ["project.describe"]);
    }

    /// Review of #239: the file chosen goes, deleted or renamed: it is chosen no more, and the window runs on its default
    /// again (#578).
    #[test]
    fn a_simulation_file_chosen_that_goes_is_chosen_no_more() {
        let host = Scripted::new(vec![Ok(json!({ "simulations": [{ "file": "renamed.toml" }] }))]);
        let mut simulations = Simulations::default();
        let mut on = Some(RunOn::File("bench.toml".to_owned()));
        simulations.refresh(&host, 2, &mut on);
        assert_eq!(on, None);
        // Real hardware is no file: it stays.
        let host = Scripted::new(vec![Ok(json!({ "simulations": [] }))]);
        let mut on = Some(RunOn::RealHardware);
        Simulations::default().refresh(&host, 3, &mut on);
        assert_eq!(on, Some(RunOn::RealHardware));
    }

    /// ide.md 4 and io.md 5, issue 236: the view `Console` shows the lines of the run with their times as `run.status` gives them, the
    /// lines so far while it goes and all of them when it ends; a run started again empties it. The reports are written by hand
    /// from commands.md 7: 0 ms and 5 ms are the times of `a` and `b`.
    #[test]
    fn the_console_follows_the_lines_of_the_report_and_a_new_run_starts_it_again() {
        let lines = |count: usize| {
            let all = [json!({ "t_ms": 0.0, "text": "a" }), json!({ "t_ms": 5.0, "text": "b" })];
            json!({ "lines": &all[..count], "truncated": false })
        };
        let host = Scripted::new(vec![
            going("r1"),
            Ok(json!({ "status": "running", "run": "r1", "console": lines(1) })),
            Ok(json!({ "status": "ok", "console": lines(2) })),
        ]);
        let mut running = Running::start(&host, "main", 0.0, true, &RunOn::RealHardware, false);
        // Started: nothing written yet.
        assert!(running.console().is_empty());
        assert_eq!(running.follow(&host, 0.0), Heard::Going);
        assert!(running.console().is_empty(), "a run that wrote nothing has no field");
        // The first status: one line so far.
        assert_eq!(running.follow(&host, 0.3), Heard::Going);
        assert_eq!(running.follow(&host, 0.3), Heard::Going);
        assert_eq!(running.console().rows(), [(Some(0.0), "a")]);
        // The run ends: both lines, each with its time, once the texts of its outputs are there.
        assert_eq!(running.follow(&host, 0.6), Heard::Going);
        assert_eq!(running.follow(&host, 0.6), Heard::Going);
        let Heard::Ended(outcome) = running.follow(&host, 0.6) else { panic!("the run ended") };
        assert_eq!(outcome.console.rows(), [(Some(0.0), "a"), (Some(5.0), "b")]);
        // Running the function again empties it.
        let host = Scripted::new(vec![going("r2")]);
        let again = Running::start(&host, "main", 1.0, true, &RunOn::RealHardware, false);
        assert!(again.console().is_empty());
    }

    #[test]
    fn each_status_has_its_words() {
        let refused = json!({ "status": "refused", "check": { "diagnostics": [{ "code": "LC2001", "message": "unknown name" }] } });
        assert_eq!(outcome(&refused, "main", &[]).english(), "Not run: unknown name (LC2001)");
        assert_eq!(outcome(&json!({ "status": "refused" }), "main", &[]).english(), "Not run");
        // The error of the function run, not a warning nor an error of another function, though they come first.
        let mixed = json!({ "status": "refused", "check": { "diagnostics": [
            { "severity": "warning", "code": "LC5001", "message": "unused", "function": "main" },
            { "severity": "error", "code": "LC2001", "message": "elsewhere", "function": "other" },
            { "severity": "error", "code": "LC8103", "message": "x has no value", "function": "main" },
        ] } });
        assert_eq!(outcome(&mixed, "main", &[]).english(), "Not run: x has no value (LC8103)");
        assert_eq!(outcome(&mixed, "third", &[]).english(), "Not run: elsewhere (LC2001)");
        // The simulation file, not an error that the run does not reach.
        let of_the_run = json!({ "status": "refused", "check": { "diagnostics": [
            { "severity": "error", "code": "LC2001", "message": "elsewhere", "function": "other" },
            { "severity": "error", "code": "LC8109", "message": "not TOML", "file": "bench.toml" },
        ] } });
        assert_eq!(outcome(&of_the_run, "main", &[]).english(), "Not run: not TOML (LC8109)");
        let fault = json!({ "status": "fault", "fault": { "code": "LC8001", "message": "too many iterations" } });
        assert_eq!(outcome(&fault, "main", &[]).english(), "Fault: LC8001 too many iterations");
        assert_eq!(
            outcome(&json!({ "status": "error", "error": { "message": "no reply" } }), "main", &[]).english(),
            "Ended with an error: no reply"
        );
        let outputs = json!({ "status": "ok", "outputs": [{ "name": "y", "value": 3.0 }, { "name": "s", "value": "hi" }] });
        // Its outputs, in the texts the session kept for them, which the command line writes too: a `string` output is
        // a constant of the language, between quotes (cli.md 6.7, spec 5.4).
        let texts = [Some("3.0".to_owned()), Some("\"hi\"".to_owned())];
        assert_eq!(outcome(&outputs, "main", &texts).english(), "Ended\ny = 3.0\ns = \"hi\"");
    }

    /// Review of #493: the panel shows the text of each output that the session kept, the one `labcraft-cli run` writes,
    /// so that the two agree by construction (cli.md 6.7): an `error` with nothing in it is `none`, a `string` is a
    /// constant of the language between quotes, and an array has a space after each comma. Where the session keeps none,
    /// a page that runs nothing gives none (D-22), or the report cut the value whole, the JSON form of the value, as the
    /// command line shows it too.
    #[test]
    fn an_output_shows_the_text_the_engine_kept_for_it() {
        let report = json!({ "status": "ok", "outputs": [
            { "name": "err", "type": "error", "value": null },
            { "name": "s", "type": "string", "value": "hi" },
            { "name": "names", "type": "[string]", "value": ["a", "b"] },
        ] });
        let texts = [Some("none".to_owned()), Some("\"hi\"".to_owned()), Some("[\"a\", \"b\"]".to_owned())];
        assert_eq!(outcome(&report, "main", &texts).english(), "Ended\nerr = none\ns = \"hi\"\nnames = [\"a\", \"b\"]");
        // No text kept for an output, or none at all: its JSON form.
        assert_eq!(outcome(&report, "main", &[]).english(), "Ended\nerr = null\ns = \"hi\"\nnames = [\"a\",\"b\"]");
        assert_eq!(outcome(&report, "main", &texts[..2]).english(), "Ended\nerr = none\ns = \"hi\"\nnames = [\"a\",\"b\"]");
        // A value that the report cut whole keeps its JSON form, as the command line shows it (cli.md 6.7).
        let cut = json!({ "status": "ok", "outputs": [{ "name": "b", "type": "bytes", "value": { "$cut": true } }] });
        assert_eq!(outcome(&cut, "main", &[Some("…".to_owned())]).english(), "Ended\nb = {\"$cut\":true}");
        // A line longer than the panel holds is cut, the text of the session or its JSON form.
        let long = "x".repeat(200);
        let one = json!({ "status": "ok", "outputs": [{ "name": "s", "type": "string", "value": long }] });
        let said = outcome(&one, "main", &[Some(long.clone())]).english();
        let shown = said.lines().nth(1).unwrap_or_default();
        assert_eq!(shown.chars().count(), 120);
        assert!(shown.ends_with('…'));
    }

    /// Review of #493: the texts are asked of the session with the id of the run when it ends, and the outcome is shown
    /// at the frame their answer comes, never before: the window never waits on its session (architecture 12.7).
    #[test]
    fn the_texts_of_the_outputs_come_at_a_later_frame() {
        let report = json!({ "status": "ok", "outputs": [{ "name": "err", "type": "error", "value": null }] });
        let host = Scripted::with_texts(vec![going("r1"), Ok(report)], &["none"]);
        let mut running = Running::start(&host, "main", 0.0, false, &RunOn::RealHardware, false);
        assert_eq!(running.follow(&host, 0.0), Heard::Going);
        assert!(host.asked_texts.borrow().is_empty(), "nothing is asked while the run goes");
        assert_eq!(running.follow(&host, 0.3), Heard::Going);
        // Its answer: the run ended, and its texts are asked for, with the id of the run.
        assert_eq!(running.follow(&host, 0.3), Heard::Going);
        assert_eq!(host.asked_texts.borrow().as_slice(), ["r1"]);
        assert_eq!(
            running.follow(&host, 0.3),
            Heard::Ended(Outcome {
                said: says!("{how}{lines}", how = says!("Ended"), lines = "\nerr = none"),
                told: Some(Told { failed: false, how: says!("Ended"), lost: None }),
                unrecorded: true,
                ..Outcome::default()
            })
        );
    }

    /// ide.md 4: each error lost says its node, how many times and the error, and the end of a run that went well names the first; one that
    /// ended with an error of its own says that one. The reports are written by hand from commands.md 7.
    #[test]
    fn the_errors_that_a_run_lost_are_said() {
        let entry = |node: &str, count: u64, message: Value| {
            json!({
                "function": "main", "node": node, "file": "main.lcf", "span": { "start": { "line": 6, "column": 5 }, "end": { "line": 6, "column": 9 } },
                "count": count, "error": { "category": "file.not_found", "code": 2, "message": message, "others": [] }
            })
        };
        let of = |status: &str, entries: Value| json!({ "status": status, "function": "main", "lost_errors": entries });
        let one = of("ok", json!([entry("text", 1, json!("no file"))]));
        let (lines, shown) = lost(&one);
        assert_eq!((lines.len(), shown), (1, 1));
        let first = &lines[0];
        assert_eq!(first.said.english(), "text lost an error: file.not_found: no file");
        assert_eq!((first.function.as_str(), first.node.as_str(), first.file.as_str(), first.line, first.column), ("main", "text", "main.lcf", 6, 5));
        let how = |report: &Value| told(report, "main", lost(report).0.first()).map(|told| (told.how.english(), told.lost.is_some())).unwrap();
        assert_eq!(how(&one), ("Ended, but text lost an error: file.not_found: no file".to_owned(), true));
        let two = of("ok", json!([entry("text", 100, json!("")), entry("b", 1, json!({ "$len": 4000, "$head": "long" }))]));
        assert_eq!(how(&two).0, "Ended, but text lost 100 errors: file.not_found, and 1 other was lost");
        assert_eq!(lost(&two).0[1].said.english(), "b lost an error: file.not_found: long");
        // A call without a name by what it calls, and a node of another function after that function.
        let mut unnamed = entry("@11", 1, json!("no file"));
        unnamed["calls"] = json!("file.read_text");
        let mut elsewhere = unnamed.clone();
        elsewhere["function"] = json!("half");
        let both = of("ok", json!([elsewhere, unnamed]));
        assert_eq!(how(&both).0, "Ended, but half › file.read_text lost an error: file.not_found: no file, and 1 other was lost");
        assert_eq!(lost(&both).0[1].said.english(), "file.read_text lost an error: file.not_found: no file");
        let mut failed = of("error", json!([entry("text", 1, json!("no file"))]));
        failed["error"] = json!({ "message": "no reply" });
        assert_eq!(how(&failed), ("Ended with an error: no reply".to_owned(), false));
        let many = of("ok", (0..150).map(|_| entry("text", 2, json!("no file"))).collect());
        assert_eq!((lost(&many).0.len(), lost(&many).1, lost_count(&many)), (LOST_SHOWN, 200, 300));
    }

    /// The sentences that the other tests do not reach.
    #[test]
    fn each_end_is_a_whole_sentence() {
        let said = |report: Value| outcome(&report, "main", &[]).english();
        let clock = |status: &str, ms: f64| json!({ "status": status, "clock": { "real_ms": ms } });
        assert_eq!(said(clock("ok", 1500.0)), "Ended in 1.5 s");
        assert_eq!(said(clock("aborted", 7.0)), "Aborted in 7 ms");
        assert_eq!(said(clock("error", 7.0)), "Ended with an error in 7 ms");
        assert_eq!(said(clock("error", 2000.0)), "Ended with an error in 2.0 s");
        let failed = json!({ "status": "error", "clock": { "real_ms": 7.0 }, "error": { "message": "no reply" } });
        assert_eq!(said(failed), "Ended with an error in 7 ms: no reply");
        assert_eq!(said(clock("fault", 7.0)), "Fault in 7 ms:");
        assert_eq!(said(json!({ "status": "fault" })), "Fault:");
        assert_eq!(said(json!({ "status": "fault", "fault": { "message": "boom" } })), "Fault:  boom");
        assert_eq!(said(json!({ "status": "other" })), "Ended: other");
        let entry = json!({ "function": "main", "node": "a", "count": 1, "error": { "category": "c" } });
        let report = json!({ "status": "ok", "function": "main", "lost_errors": [entry], "lost_errors_more": 2 });
        let how = told(&report, "main", lost(&report).0.first()).map(|told| told.how.english());
        assert_eq!(how.as_deref(), Some("Ended, but a lost an error: c, and 2 others were lost"));
        let mut running = Running::start(&Scripted::new(vec![going("r1")]), "main", 0.0, false, &RunOn::RealHardware, false);
        running.stop();
        assert_eq!(running.said(false, 2.0).english(), "Running, stopping… 2 s");
        assert_eq!(running.said(true, 2.0).english(), "Finishing…");
    }
}
