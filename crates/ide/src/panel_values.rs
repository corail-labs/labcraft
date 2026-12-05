//! The values of the panel of the run the window started (architecture 13.3): `run.panel` once per frame while a view of the
//! panel of the run is shown, from the `seq` of its last answer, and never more than one call going. The values on the wires
//! still come from the trace. Kept after the run ends, until the window starts another run.
//!
//! Each element keeps its value as `run.panel` gives it (commands.md 6.4), in the JSON of commands.md 5; a `chart` keeps its
//! history, an array of the values set, oldest first, as `panel::Element.value` takes it: the points of an answer are added to
//! it, or take its place with `from_start`, and it keeps as many of the last as the run says it keeps (`kept`).

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::host::{Host, Reply};

/// The values of the panel of one run.
pub struct PanelValues {
    /// The run, and the function it runs.
    pub run: String,
    pub function: String,
    /// The `seq` of the last answer: what the next call asks from.
    since: u64,
    /// The call going, whose answer comes at a later frame: the window never waits on its session (architecture 12.7).
    asked: Option<Reply>,
    /// By element: its value, or the history of a `chart`.
    values: HashMap<String, Value>,
    /// The run ended and every change it made is read, or the session no longer knows its panel: nothing more to ask.
    done: bool,
}

impl PanelValues {
    pub fn new(function: &str, run: &str) -> PanelValues {
        PanelValues { run: run.to_owned(), function: function.to_owned(), since: 0, asked: None, values: HashMap::new(), done: false }
    }

    /// Takes the answer of the session, when it came, and asks for what changed since: called once per frame while a view
    /// of the panel of the run is shown.
    pub fn follow(&mut self, host: &dyn Host) {
        if let Some(reply) = &self.asked {
            let Some(result) = reply.take() else { return };
            self.asked = None;
            match result {
                Ok(answer) => self.take(answer),
                // Another run took its place in the session, an agent's; the values read stay. Any other error, the next frame
                // asks again.
                Err(error) if error.code == "run.unknown" => self.done = true,
                Err(_) => {}
            }
        }
        if !self.done {
            self.asked = Some(host.send("run.panel", json!({ "run": self.run, "since": self.since })));
        }
    }

    /// Adds an answer of `run.panel` to the values held.
    fn take(&mut self, mut answer: Value) {
        let elements = match answer.get_mut("elements").map(Value::take) {
            Some(Value::Array(elements)) => elements,
            _ => Vec::new(),
        };
        for mut element in elements {
            let Some(name) = element.get("element").and_then(Value::as_str).map(str::to_owned) else { continue };
            let Some(Value::Array(points)) = element.get_mut("points").map(Value::take) else {
                self.values.insert(name, element.get_mut("value").map(Value::take).unwrap_or(Value::Null));
                continue;
            };
            let from_start = element.get("from_start").and_then(Value::as_bool).unwrap_or(true);
            let held = self.values.entry(name).or_insert_with(|| Value::Array(Vec::new()));
            if from_start || !held.is_array() {
                *held = Value::Array(Vec::new());
            }
            let Value::Array(history) = held else { continue };
            history.extend(points);
            let kept = element.get("kept").and_then(Value::as_u64).and_then(|kept| usize::try_from(kept).ok()).unwrap_or(history.len());
            let extra = history.len().saturating_sub(kept);
            history.drain(..extra);
        }
        if let Some(seq) = answer.get("seq").and_then(Value::as_u64) {
            self.since = seq;
        }
        let more = answer.get("more").and_then(Value::as_bool).unwrap_or(false);
        self.done = answer.get("ended").and_then(Value::as_bool).unwrap_or(false) && !more;
    }

    /// The value of an element of the run, or the history of a `chart`: none before the run gave it.
    pub fn value(&self, element: &str) -> Option<&Value> {
        self.values.get(element)
    }

    /// The run ended and the values are those of its end.
    pub fn ended(&self) -> bool {
        self.done
    }
}

#[cfg(test)]
mod tests;
