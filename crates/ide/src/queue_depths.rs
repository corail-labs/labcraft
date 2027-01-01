//! The queues of the run the window started, in the panel `Run` (ide.md 4): `run.queues` once per frame while the panel shows a run
//! that has some, and never more than one call going, as `panel_values` reads the panel. A run without an open queue is asked every
//! [`EVERY`], as its status is.

use kit_i18n::{Said, counts, says};
use serde_json::{Value, json};

use crate::host::{Host, Reply};
use crate::running::EVERY;

/// The queues that the panel lists: a program that keeps more open has a loop that makes them, whose count says enough.
const SHOWN: usize = 100;

#[derive(Default)]
pub struct QueueDepths {
    /// The panel `Run` shows this run at this frame: its queues are read at the next one.
    pub wanted: bool,
    /// The last answer said that the run ended.
    pub ended: bool,
    /// The call going, whose answer comes at a later frame: the window never waits on its session (architecture 12.7).
    asked: Option<Reply>,
    /// When to ask again, while no queue is open.
    next: f64,
    /// A line for each queue, in the order they were made.
    lines: Vec<Said>,
}

impl QueueDepths {
    /// Takes the answer of the session, when it came, and asks again when the panel shows the run `run` of `function`. Whether the
    /// panel has a depth to follow at the next frame.
    pub fn follow(&mut self, host: &dyn Host, run: &str, function: &str, now: f64) -> bool {
        if let Some(reply) = &self.asked
            && let Some(result) = reply.take()
        {
            self.asked = None;
            // An error, as once another run took its place in the session: what was read stays until the run is let go.
            if let Ok(answer) = result {
                self.ended = answer.get("ended").and_then(Value::as_bool).unwrap_or(false);
                self.lines = lines(&answer, function);
            }
            if self.lines.is_empty() {
                self.next = now + EVERY;
            }
        }
        let wanted = std::mem::take(&mut self.wanted);
        if wanted && self.asked.is_none() && now >= self.next {
            self.asked = Some(host.send("run.queues", json!({ "run": run })));
        }
        wanted && !self.lines.is_empty()
    }

    pub fn lines(&self) -> &[Said] {
        &self.lines
    }
}

/// `Queue readings: 2 of 8`, a queue made in a function called by its name too: `Queue helper.readings: 2 of 8`.
fn lines(answer: &Value, function: &str) -> Vec<Said> {
    let open = answer.get("open").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let count = |value: &Value, key: &str| value.get(key).and_then(Value::as_u64).unwrap_or(0);
    let mut lines: Vec<Said> = open
        .iter()
        .take(SHOWN)
        .map(|queue| {
            let text = |key: &str| queue.get(key).and_then(Value::as_str).unwrap_or_default();
            let within = if text("function") == function { String::new() } else { format!("{}.", text("function")) };
            let (queue_name, items, capacity) = (format!("{within}{}", text("node")), count(queue, "items"), count(queue, "capacity"));
            says!("Queue {queue}: {items} of {capacity}", queue = queue_name, items, capacity)
        })
        .collect();
    let more = u64::try_from(open.len().saturating_sub(SHOWN)).unwrap_or(u64::MAX).saturating_add(count(answer, "open_more"));
    if more > 0 {
        lines.push(counts!(more, "and {n} more", "and {n} more"));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The answers are written by hand as commands.md 6.4 says `run.queues` gives them.
    #[test]
    fn a_line_says_how_full_a_queue_is_and_names_the_function_that_made_it_when_it_is_another() {
        let answer = json!({ "run": "r1", "ended": false, "made": 3, "open": [
            { "function": "two_loops", "node": "readings", "items": 2, "capacity": 8 },
            { "function": "lib.pipe", "node": "q", "items": 0, "capacity": 1 }
        ] });
        let english = |lines: Vec<Said>| lines.iter().map(Said::english).collect::<Vec<_>>();
        assert_eq!(english(lines(&answer, "two_loops")), ["Queue readings: 2 of 8", "Queue lib.pipe.q: 0 of 1"]);
        assert!(lines(&json!({ "run": "r1", "ended": false, "made": 0, "open": [] }), "two_loops").is_empty());
        // 103 in the answer and 4 that it leaves out: 100 lines, and 7 more.
        let many = vec![json!({ "function": "f", "node": "q", "items": 1, "capacity": 1 }); 103];
        let shown = english(lines(&json!({ "open": many, "open_more": 4 }), "f"));
        assert_eq!((shown.len(), shown.last().map(String::as_str)), (101, Some("and 7 more")));
    }
}
