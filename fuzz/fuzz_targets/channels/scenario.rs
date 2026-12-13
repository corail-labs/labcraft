//! What the target `channels` runs: a program made from the input, of one queue and one notifier used by loops side by side,
//! run in simulation, and the report held against a model written here (`docs/architecture.md` 14.5).
//!
//! The program: `queue.new<i32>` of a capacity from 1 to 4; one or two producers, each a `for` that waits a few ms then puts
//! its values (`(p + 1) * 100 + i`, so that none is the default 0), with or without a `timeout:`; a close never, after the
//! producers, or at a time; up to two readers, each a `for` that waits then takes, with or without a `timeout:`; a sender
//! of `1`, `2`, `3`… to a notifier at given times, and up to two waiters, with or without a `timeout:`.
//!
//! The order the scheduler gives the nodes ready at one time comes from the input too (`schedule_seed`, scenario 3 of M0).
//! What holds, whatever that order (spec 8.3):
//! - the program checks (a run that is refused is a bug of this file), and two runs give the same report;
//! - no value is given twice, and none that was not put; one producer's values come out in order to each reader;
//! - no value is lost: what was put and not taken is what the report says the open queue holds (`queues.open`), and a
//!   closed queue holds no more than its capacity; a `queue.closed` seen by a reader means every value put was taken;
//! - an error is `queue.timeout` or `notifier.timeout` only on a call with a `timeout:`, `queue.closed` only when a close
//!   exists; a call that fails gives the default of `T` (a queue) or what the notifier holds;
//! - a waiter sees the values of the notifier in the order they were sent, each new one once;
//! - the run ends without a deadlock when every wait is bounded (a timeout, or a close that comes whatever the loops do);
//!   a deadlock (`LC8010`) lists only waits without a timeout.

use std::fmt::Write as _;
use std::sync::Arc;

use labcraft_engine::{Config, Memory, Session, Shipped, ShippedFile, ShippedLibrary, Still, run_to_end};
use labcraft_types::Limits;
use serde_json::{Value as Json, json};

/// The input, read a byte at a time; past its end, zeros.
struct Input<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Input<'_> {
    fn byte(&mut self) -> u8 {
        let byte = self.bytes.get(self.at).copied().unwrap_or(0);
        self.at += 1;
        byte
    }

    fn below(&mut self, n: u8) -> u8 {
        self.byte() % n
    }

    /// A time in ms, from 0 to 30.
    fn delay(&mut self) -> u32 {
        u32::from(self.below(4)) * 10
    }

    /// A `timeout:` in ms, from 5 to 35, or none, one time in three.
    fn timeout(&mut self) -> Option<u32> {
        let byte = self.byte();
        (!byte.is_multiple_of(3)).then(|| u32::from(byte / 3 % 4) * 10 + 5)
    }
}

struct Producer {
    delays: Vec<u32>,
    timeout: Option<u32>,
}

struct Reader {
    reads: u8,
    delay: u32,
    timeout: Option<u32>,
}

struct Waiter {
    waits: u8,
    timeout: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Close {
    Never,
    AfterProducers,
    At(u32),
}

struct Scenario {
    capacity: u8,
    producers: Vec<Producer>,
    close: Close,
    readers: Vec<Reader>,
    /// The time before each send, `1`, `2`, `3`… in order.
    sends: Vec<u32>,
    waiters: Vec<Waiter>,
    /// The order of the nodes ready at one time.
    seed: u32,
}

impl Scenario {
    fn read(bytes: &[u8]) -> Self {
        let mut input = Input { bytes, at: 0 };
        let capacity = input.below(4) + 1;
        let producers = (0..input.below(2) + 1)
            .map(|_| {
                let count = input.below(6) + 1;
                Producer { delays: (0..count).map(|_| input.delay()).collect(), timeout: input.timeout() }
            })
            .collect();
        let close = match input.below(3) {
            0 => Close::Never,
            1 => Close::AfterProducers,
            _ => Close::At(input.delay() + 5),
        };
        let readers = (0..input.below(3)).map(|_| Reader { reads: input.below(9), delay: input.delay(), timeout: input.timeout() }).collect();
        let sends = (0..input.below(4)).map(|_| input.delay()).collect();
        let waiters = (0..input.below(3)).map(|_| Waiter { waits: input.below(5), timeout: input.timeout() }).collect();
        let seed = u32::from_le_bytes([input.byte(), input.byte(), input.byte(), input.byte()]);
        Scenario { capacity, producers, close, readers, sends, waiters, seed }
    }

    /// The program, in the order of its loops.
    fn program(&self) -> String {
        let mut outputs = vec!["made: error".to_owned()];
        let mut body = String::new();
        let _ = writeln!(body, "    q, made = queue.new<i32>(capacity: {})", self.capacity);
        let _ = writeln!(body, "    n = notifier.new<i32>(initial: 0)");
        for (p, producer) in self.producers.iter().enumerate() {
            let values: Vec<String> = (0..producer.delays.len()).map(|i| value_of(p, i).to_string()).collect();
            let delays: Vec<String> = producer.delays.iter().map(|delay| format!("{delay} ms")).collect();
            let _ = writeln!(body, "    put{p} = for x in [{}], d in [{}] {{", values.join(", "), delays.join(", "));
            let _ = writeln!(body, "        w{p} = time.wait(d)");
            let _ = writeln!(body, "        pe{p} = queue.enqueue(q, x, {}err: w{p})", timeout_text(producer.timeout));
            let _ = writeln!(body, "        collect pe{p}\n    }}");
            outputs.push(format!("put{p}: [error]"));
        }
        match self.close {
            Close::Never => {}
            Close::AfterProducers => {
                let after: Vec<String> = (0..self.producers.len()).map(|p| format!("put{p}")).collect();
                let after = if after.len() == 1 { after.join("") } else { format!("({})", after.join(", ")) };
                let _ = writeln!(body, "    closed = queue.close(q, after: {after})");
                outputs.push("closed: error".to_owned());
            }
            Close::At(at) => {
                let _ = writeln!(body, "    tc = time.wait({at} ms)\n    closed = queue.close(q, err: tc)");
                outputs.push("closed: error".to_owned());
            }
        }
        for (r, reader) in self.readers.iter().enumerate() {
            let _ = writeln!(body, "    got{r}, errs{r} = for k in 0..{} {{", reader.reads);
            let _ = writeln!(body, "        z{r} = time.wait({} ms)", reader.delay);
            let _ = writeln!(body, "        v{r}, re{r} = queue.dequeue(q, {}err: z{r})", timeout_text(reader.timeout));
            let _ = writeln!(body, "        collect v{r}\n        collect re{r}\n    }}");
            outputs.push(format!("got{r}: [i32]"));
            outputs.push(format!("errs{r}: [error]"));
        }
        if !self.sends.is_empty() {
            let values: Vec<String> = (1..=self.sends.len()).map(|value| value.to_string()).collect();
            let delays: Vec<String> = self.sends.iter().map(|delay| format!("{delay} ms")).collect();
            let _ = writeln!(body, "    sent = for x in [{}], d in [{}] {{", values.join(", "), delays.join(", "));
            let _ = writeln!(body, "        s = time.wait(d)\n        ns = notifier.send(n, x, err: s)\n        collect ns\n    }}");
            outputs.push("sent: [error]".to_owned());
        }
        for (j, waiter) in self.waiters.iter().enumerate() {
            let timeout = waiter.timeout.map_or_else(String::new, |ms| format!(", timeout: {ms} ms"));
            let _ = writeln!(body, "    seen{j}, nerrs{j} = for k in 0..{} {{", waiter.waits);
            let _ = writeln!(body, "        nw{j}, ne{j} = notifier.wait(n{timeout})");
            let _ = writeln!(body, "        collect nw{j}\n        collect ne{j}\n    }}");
            outputs.push(format!("seen{j}: [i32]"));
            outputs.push(format!("nerrs{j}: [error]"));
        }
        format!("labcraft 1\n\nuse notifier\nuse queue\nuse time\n\nfn channels() -> ({}) {{\n{body}}}\n", outputs.join(", "))
    }

    /// The nodes that wait with no `timeout:`, by the name a report gives them: only they can be left in a deadlock.
    fn unbounded(&self) -> Vec<String> {
        let producers = self.producers.iter().enumerate().filter(|(_, producer)| producer.timeout.is_none()).map(|(p, _)| format!("pe{p}"));
        let readers =
            self.readers.iter().enumerate().filter(|(_, reader)| reader.timeout.is_none() && reader.reads > 0).map(|(r, _)| format!("v{r}"));
        let waiters =
            self.waiters.iter().enumerate().filter(|(_, waiter)| waiter.timeout.is_none() && waiter.waits > 0).map(|(j, _)| format!("nw{j}"));
        producers.chain(readers).chain(waiters).collect()
    }

    /// Whether every wait ends whatever the loops do: a timeout, or a close that comes. A close at a time ends every wait on the
    /// queue; a close after the producers, every read once the producers have ended, which they do when each has a timeout.
    fn must_end(&self) -> bool {
        let notifier = self.waiters.iter().all(|waiter| waiter.timeout.is_some() || waiter.waits == 0);
        let producers = self.producers.iter().all(|producer| producer.timeout.is_some());
        let readers = self.readers.iter().all(|reader| reader.timeout.is_some() || reader.reads == 0);
        let queue = match self.close {
            Close::At(_) => true,
            Close::AfterProducers => producers,
            Close::Never => producers && readers,
        };
        notifier && queue
    }
}

fn value_of(producer: usize, index: usize) -> i64 {
    i64::try_from((producer + 1) * 100 + index).unwrap_or(i64::MAX)
}

fn timeout_text(timeout: Option<u32>) -> String {
    timeout.map_or_else(String::new, |ms| format!("timeout: {ms} ms, "))
}

/// The libraries shipped with LabCraft, as `engine` is given them: one value for the process, cloned for each input (#431).
fn shipped() -> Shipped {
    static SHIPPED: std::sync::OnceLock<Shipped> = std::sync::OnceLock::new();
    SHIPPED
        .get_or_init(|| {
            let files = |files: &'static [labcraft_libs::File]| files.iter().map(|file| ShippedFile { name: file.name, bytes: file.bytes }).collect();
            Shipped::new(
                labcraft_libs::LIBRARIES
                    .iter()
                    .map(|library| ShippedLibrary {
                        name: library.name,
                        manifest: library.manifest,
                        files: files(library.files),
                        simulations: files(library.simulations),
                    })
                    .collect(),
            )
        })
        .clone()
}

/// The report, without what depends on the speed of the machine.
fn settled(mut report: Json) -> Json {
    if let Some(clock) = report.get_mut("clock").and_then(Json::as_object_mut) {
        clock.remove("real_ms");
    }
    report
}

/// The category of an error value, `None` for no error.
fn category(error: &Json) -> Option<&str> {
    if error.is_null() { None } else { Some(error["category"].as_str().unwrap_or("?")) }
}

/// An output of the report, by its name.
fn output<'r>(report: &'r Json, name: &str) -> &'r [Json] {
    let outputs = report["outputs"].as_array().map(Vec::as_slice).unwrap_or_default();
    let found = outputs.iter().find(|output| output["name"] == name).unwrap_or_else(|| panic!("no output `{name}`: {report}"));
    found["value"].as_array().map(Vec::as_slice).unwrap_or_default()
}

/// Runs the program of the input and holds its report against the model. Panics on a mismatch.
pub fn exercise(bytes: &[u8]) {
    let scenario = Scenario::read(bytes);
    let program = scenario.program();
    let memory = Memory::new();
    memory.put("/fuzz/channels.lcf", program.clone().into_bytes());
    let config = Config {
        root: "/".into(),
        lib_paths: Vec::new(),
        limits: Limits::default(),
        shipped: shipped(),
        natives: labcraft_libs::natives(),
        clock: Arc::new(Still),
        process: 0,
    };
    let session = Session::new(Arc::new(memory) as Arc<dyn labcraft_engine::Workspace>, config, false).expect("a session in memory");
    let params = json!({
        "function": "channels", "folder": "fuzz", "max_iterations": 200, "timeout": "60 s", "schedule_seed": scenario.seed
    });
    let report = run_to_end(&session, &params).unwrap_or_else(|error| panic!("a command error: {}", error.to_json()));
    let again = run_to_end(&session, &params).unwrap_or_else(|error| panic!("a command error: {}", error.to_json()));
    assert_eq!(settled(report.clone()), settled(again), "two runs differ:\n{program}");
    let status = report["status"].as_str().unwrap_or_default();
    match status {
        "ok" => {}
        "fault" if report["fault"]["code"] == "LC8010" => {
            assert!(!scenario.must_end(), "a deadlock where every wait is bounded:\n{program}\n{report}");
            let unbounded = scenario.unbounded();
            let waits = report["waits"].as_array().map(Vec::as_slice).unwrap_or_default();
            assert!(!waits.is_empty(), "a deadlock with no wait:\n{program}\n{report}");
            for wait in waits {
                let node = wait["node"].as_str().unwrap_or_default();
                assert!(unbounded.iter().any(|name| name == node), "a deadlock names `{node}`, which has a timeout:\n{program}\n{report}");
            }
            return;
        }
        _ => panic!("status {status}:\n{program}\n{report}"),
    }
    held_queue(&scenario, &report, &program);
    held_notifier(&scenario, &report, &program);
}

fn held_queue(scenario: &Scenario, report: &Json, program: &str) {
    let closes = scenario.close != Close::Never;
    let mut put = Vec::new();
    for (p, producer) in scenario.producers.iter().enumerate() {
        let errors = output(report, &format!("put{p}"));
        assert_eq!(errors.len(), producer.delays.len(), "{program}\n{report}");
        for (i, error) in errors.iter().enumerate() {
            match category(error) {
                None => put.push(value_of(p, i)),
                Some("queue.timeout") if producer.timeout.is_some() => {}
                Some("queue.closed") if closes => {}
                Some(other) => panic!("put{p}[{i}] fails with `{other}`:\n{program}\n{report}"),
            }
        }
    }
    let mut taken: Vec<i64> = Vec::new();
    let mut closed_seen = false;
    for (r, reader) in scenario.readers.iter().enumerate() {
        let values = output(report, &format!("got{r}"));
        let errors = output(report, &format!("errs{r}"));
        assert_eq!((values.len(), errors.len()), (usize::from(reader.reads), usize::from(reader.reads)), "{program}\n{report}");
        let mut last_of: Vec<Option<i64>> = vec![None; scenario.producers.len()];
        for (value, error) in values.iter().zip(errors) {
            let value = value.as_i64().unwrap_or_else(|| panic!("got{r} holds {value}:\n{program}"));
            match category(error) {
                None => {
                    assert!(put.contains(&value), "got{r} takes {value}, which no producer put:\n{program}\n{report}");
                    assert!(!taken.contains(&value), "{value} is taken twice:\n{program}\n{report}");
                    taken.push(value);
                    let producer = usize::try_from(value / 100 - 1).unwrap_or(usize::MAX);
                    if let Some(last) = last_of.get_mut(producer) {
                        assert!(last.is_none_or(|last| last < value), "got{r} takes {value} after a later value:\n{program}\n{report}");
                        *last = Some(value);
                    }
                }
                Some(failed) => {
                    assert_eq!(value, 0, "a read that fails gives the default of `i32`:\n{program}\n{report}");
                    match failed {
                        "queue.timeout" if reader.timeout.is_some() => {}
                        "queue.closed" if closes => closed_seen = true,
                        other => panic!("got{r} fails with `{other}`:\n{program}\n{report}"),
                    }
                }
            }
        }
    }
    let left: Vec<&i64> = put.iter().filter(|value| !taken.contains(value)).collect();
    if closed_seen {
        assert!(left.is_empty(), "the queue said it was closed with {left:?} still in it:\n{program}\n{report}");
    }
    // What was put and not taken is still in the queue: the report says how much when it is open.
    let open = report["queues"]["open"].as_array().map(Vec::as_slice).unwrap_or_default();
    match open.iter().find(|queue| queue["node"] == "q") {
        Some(queue) => assert_eq!(queue["items"].as_u64(), u64::try_from(left.len()).ok(), "{left:?} left:\n{program}\n{report}"),
        None => {
            assert!(closes, "the queue is not open, and nothing closes it:\n{program}\n{report}");
            assert!(left.len() <= usize::from(scenario.capacity), "{left:?} left in a queue of {}:\n{program}\n{report}", scenario.capacity);
        }
    }
}

fn held_notifier(scenario: &Scenario, report: &Json, program: &str) {
    let sent = i64::try_from(scenario.sends.len()).unwrap_or(i64::MAX);
    if sent > 0 {
        let errors = output(report, "sent");
        assert!(errors.iter().all(Json::is_null), "a send fails:\n{program}\n{report}");
    }
    for (j, waiter) in scenario.waiters.iter().enumerate() {
        let values = output(report, &format!("seen{j}"));
        let errors = output(report, &format!("nerrs{j}"));
        assert_eq!((values.len(), errors.len()), (usize::from(waiter.waits), usize::from(waiter.waits)), "{program}\n{report}");
        let (mut last, mut last_new) = (0, 0);
        for (value, error) in values.iter().zip(errors) {
            let value = value.as_i64().unwrap_or_else(|| panic!("seen{j} holds {value}:\n{program}"));
            assert!((0..=sent).contains(&value) && value >= last, "seen{j} gives {value} after {last}:\n{program}\n{report}");
            last = value;
            match category(error) {
                None => {
                    assert!(value > last_new, "seen{j} gives {value} as new, after {last_new}:\n{program}\n{report}");
                    last_new = value;
                }
                Some("notifier.timeout") if waiter.timeout.is_some() => {}
                Some(other) => panic!("seen{j} fails with `{other}`:\n{program}\n{report}"),
            }
        }
    }
}
