//! The answers are written by hand as commands.md 6.4 says `run.panel` gives them.

use std::cell::RefCell;
use std::sync::mpsc::Sender;

use labcraft_engine::CommandError;
use labcraft_engine::view::Published;

use super::*;
use crate::host::{Snapshot, Texts};

/// A session whose answers the test gives when it chooses, as at a later frame.
#[derive(Default)]
struct Later {
    asked: RefCell<Vec<Value>>,
    senders: RefCell<Vec<Sender<Result<Value, CommandError>>>>,
}

impl Later {
    /// Answers the call going.
    fn answer(&self, answer: Result<Value, CommandError>) {
        let sender = self.senders.borrow_mut().remove(0);
        sender.send(answer).unwrap();
    }
}

impl Host for Later {
    fn send(&self, id: &str, params: Value) -> Reply {
        assert_eq!(id, "run.panel");
        self.asked.borrow_mut().push(params);
        let (sender, reply) = Reply::channel();
        self.senders.borrow_mut().push(sender);
        reply
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot { view: std::sync::Arc::new(Published::default()), ..Snapshot::default() }
    }

    fn set_zoom(&self, _function: &str, _zoom: f32) {}

    fn set_user_settings(&self, _keys: &serde_json::Map<String, Value>) {}

    fn set_gesture(&self, _gesture: Option<labcraft_engine::Gesture>) {}

    fn output_texts(&self, _run: &str) -> Texts {
        Texts::ready(Vec::new())
    }
}

#[test]
fn one_call_at_a_time_from_the_seq_of_the_last_answer() {
    let host = Later::default();
    let mut values = PanelValues::new("pump", "r2", None);
    values.follow(&host);
    values.follow(&host);
    assert_eq!(*host.asked.borrow(), [json!({ "run": "r2", "since": 0 })], "the answer has not come: no second call");
    host.answer(Ok(json!({ "run": "r2", "seq": 3, "ended": false, "more": false, "elements": [
        { "element": "count", "frame": 0, "value": 0, "at_ms": null, "by": null },
        { "element": "trend", "frame": 0, "points": [0], "from_start": true, "kept": 1, "at_ms": null, "by": null }
    ] })));
    values.follow(&host);
    assert_eq!(host.asked.borrow().last(), Some(&json!({ "run": "r2", "since": 3 })));
    assert_eq!(values.value("count"), Some(&json!(0)));
    assert_eq!(values.value("trend"), Some(&json!([0])));
    assert_eq!(values.value("stop"), None);
}

#[test]
fn a_chart_adds_the_points_and_keeps_as_many_as_the_run() {
    let host = Later::default();
    let mut values = PanelValues::new("pump", "r1", None);
    values.follow(&host);
    host.answer(Ok(json!({ "seq": 5, "ended": false, "more": false, "elements": [
        { "element": "trend", "points": [1, 2, 3], "from_start": true, "kept": 3 }
    ] })));
    values.follow(&host);
    host.answer(Ok(json!({ "seq": 7, "ended": false, "more": false, "elements": [
        { "element": "trend", "points": [4, 5], "from_start": false, "kept": 3 },
        { "element": "count", "value": 5 }
    ] })));
    values.follow(&host);
    assert_eq!(values.value("trend"), Some(&json!([3, 4, 5])), "added, then the last 3");
    host.answer(Ok(json!({ "seq": 12, "ended": false, "more": false, "elements": [
        { "element": "trend", "points": [8, 9, 10], "from_start": true, "kept": 3 }
    ] })));
    values.follow(&host);
    assert_eq!(values.value("trend"), Some(&json!([8, 9, 10])), "its whole history, in place of what it held");
    assert_eq!(values.value("count"), Some(&json!(5)), "an element that did not change keeps its value");
}

#[test]
fn it_stops_once_the_end_is_read_and_keeps_the_values() {
    let host = Later::default();
    let mut values = PanelValues::new("pump", "r1", None);
    values.follow(&host);
    host.answer(Ok(json!({ "seq": 9, "ended": true, "more": true, "elements": [{ "element": "count", "value": 8 }] })));
    values.follow(&host);
    assert!(!values.ended(), "more to read");
    host.answer(Ok(json!({ "seq": 10, "ended": true, "more": false, "elements": [{ "element": "count", "value": 9 }] })));
    values.follow(&host);
    values.follow(&host);
    assert!(values.ended());
    assert_eq!(host.asked.borrow().len(), 2, "nothing asked after the end");
    assert_eq!(values.value("count"), Some(&json!(9)));
}

#[test]
fn a_panel_the_session_no_longer_keeps_is_not_asked_again() {
    let host = Later::default();
    let mut values = PanelValues::new("pump", "r1", None);
    values.follow(&host);
    host.answer(Err(CommandError::new("run.unknown", "the panel of `r1` is not kept")));
    values.follow(&host);
    values.follow(&host);
    assert_eq!(host.asked.borrow().len(), 1);
}
