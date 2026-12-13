//! An agent attached to the window (ide.md 8; scenario 2 of acceptance-m1.md, points 1, 3, 4 and 5): the session of a
//! project on its thread, as the app runs it, its channel open, and clients that speak MCP to it over the loopback as
//! `labcraft-cli mcp` relays them. The answers and the gestures of the user are given by the test, as the window would
//! give them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use std::io::{BufRead, BufReader, Write};
use std::net::{Shutdown, TcpStream};
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use common::agents::{Scratch, Window};
use labcraft::agents::Agents;
use labcraft_cli::attach;
use labcraft_ide::Host;
use labcraft_ide::agents::{Answer, Asks, Policy};
use serde_json::{Value, json};

/// A folder of its own for a test: the project, and the folder of the channel.
fn scratch(name: &str) -> Scratch {
    let scratch = Scratch::new("agents", name);
    scratch.add_project("project");
    scratch
}

impl Scratch {
    fn project(&self) -> std::path::PathBuf {
        self.0.join("project")
    }
}

impl Window {
    /// Opens the project; `answer` is what the user answers to each question, as it comes.
    fn open(scratch: &Scratch, answer: impl Fn(&Asks, &str) -> Answer + Send + 'static) -> Window {
        Window::open_waiting(scratch, answer, labcraft_engine::gesture::WAIT)
    }

    /// As [`Window::open`], an editing command of an agent waiting at most `gesture_wait` for the end of a gesture.
    fn open_waiting(scratch: &Scratch, answer: impl Fn(&Asks, &str) -> Answer + Send + 'static, gesture_wait: Duration) -> Window {
        let user: common::agents::User = Box::new(move |asks, signed| Some(answer(asks, signed)));
        Window::open_at(&scratch.channel(), &scratch.project(), labcraft::agents::ANSWER_WAIT, gesture_wait, user)
    }
}

/// A client, as `labcraft-cli mcp` relays it: one socket, which it reads through `lines` and writes through
/// [`Client::stream`], never a clone of it, which a process spawned meanwhile would inherit on Windows (#652).
struct Client {
    lines: BufReader<TcpStream>,
    next: i64,
    /// The ids of the answers that came to no request waited for.
    strays: Vec<Value>,
}

impl Client {
    fn attach(window: &Window, name: &str) -> Client {
        let entry = attach::read_entry(&window.channel.as_ref().unwrap().file()).unwrap();
        let stream = attach::connect(&entry).unwrap();
        let mut client = Client { lines: BufReader::new(stream), next: 0, strays: Vec::new() };
        let init = client
            .request("initialize", json!({ "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": { "name": name, "version": "1" } }));
        assert_eq!(init["result"]["serverInfo"]["name"], "labcraft", "{init}");
        client
    }

    /// Its socket, shared with `lines`.
    fn stream(&self) -> &TcpStream {
        self.lines.get_ref()
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.request_told(method, params).0
    }

    /// As [`Client::request`]: the answer, and the messages of the notifications that came before it.
    fn request_told(&mut self, method: &str, params: Value) -> (Value, Vec<String>) {
        self.next += 1;
        let id = self.next;
        writeln!(self.stream(), "{}", json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })).unwrap();
        self.stream().flush().unwrap();
        let mut told = Vec::new();
        loop {
            let mut line = String::new();
            assert_ne!(self.lines.read_line(&mut line).unwrap(), 0, "the window answers");
            let message: Value = serde_json::from_str(&line).unwrap();
            if message.get("id") == Some(&json!(id)) {
                return (message, told);
            }
            if let Some(stray) = message.get("id") {
                self.strays.push(stray.clone());
            }
            if let Some(text) = message["params"]["message"].as_str() {
                told.push(text.to_owned());
            }
        }
    }

    /// Calls a tool: its object, and whether it failed.
    fn call(&mut self, tool: &str, arguments: Value) -> (Value, bool) {
        let answer = self.request("tools/call", json!({ "name": tool, "arguments": arguments }));
        let result = &answer["result"];
        (result["structuredContent"].clone(), result["isError"] == true)
    }

    fn ok(&mut self, tool: &str, arguments: Value) -> Value {
        let (value, failed) = self.call(tool, arguments);
        assert!(!failed, "{tool}: {value}");
        value
    }

    fn code(&mut self, tool: &str, arguments: Value) -> String {
        let (value, failed) = self.call(tool, arguments);
        assert!(failed, "{tool} fails: {value}");
        value["error"]["code"].as_str().unwrap_or_else(|| panic!("{value}")).to_owned()
    }
}

fn edits(asks: &Asks, _: &str) -> Answer {
    match asks {
        Asks::Connect => Answer::Policy { policy: Policy::Edits, keep: false },
        Asks::Command { .. } => Answer::Refuse,
        Asks::Project { .. } => Answer::Leave,
    }
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn the_agent_edits_through_the_session_of_the_window_signed_with_its_name() {
    let scratch = scratch("edits");
    let window = Window::open(&scratch, edits);
    let mut agent = Client::attach(&window, "claude");
    let before = read(&scratch.project().join("check_voltage.lcf"));
    // A direct tool, and a command that is not one through `commands_execute` (mcp.md 2).
    agent.ok("node_add", json!({ "file": "check_voltage.lcf", "call": "core.not" }));
    agent.ok("commands_execute", json!({ "id": "file.write", "params": { "path": "notes.lcf", "text": "labcraft 1\n\nfn notes() -> () {}\n" } }));
    let listed = window.user("history.list", json!({}));
    let authors: Vec<&str> = listed["steps"].as_array().unwrap().iter().map(|step| step["author"].as_str().unwrap()).collect();
    assert_eq!(authors, ["claude", "claude"], "{listed}");
    // Point 2 by command: the user's undo takes back the agent's last step; and the one before, byte for byte.
    window.user("history.undo", json!({}));
    window.user("history.undo", json!({}));
    assert_eq!(read(&scratch.project().join("check_voltage.lcf")), before);
    // A run asks under `Edits`, and the user refused it.
    assert_eq!(agent.code("run_start", json!({ "function": "check_voltage" })), "agent.not_allowed");
    // The window's state is read; what the user sees is not changed (ide.md 8).
    agent.ok("view_get_state", json!({}));
    assert_eq!(agent.code("commands_execute", json!({ "id": "view.select", "params": { "nodes": [] } })), "agent.not_allowed");
    // The settings of AI are the user's.
    assert_eq!(agent.code("commands_execute", json!({ "id": "settings.get", "params": { "key": "ai.policies" } })), "agent.not_allowed");
    // And the projects kept for a client started elsewhere (commands.md 9.7; #303): neither read, nor set, nor listed.
    assert_eq!(agent.code("commands_execute", json!({ "id": "settings.get", "params": { "key": "ai.projects" } })), "agent.not_allowed");
    let set = json!({ "id": "settings.set", "params": { "key": "ai.projects", "value": { "claude": { "/w": "/p" } } } });
    assert_eq!(agent.code("commands_execute", set), "agent.not_allowed");
    let listed = agent.ok("commands_execute", json!({ "id": "settings.get", "params": {} }));
    assert!(listed.to_string().contains("appearance.theme") && !listed.to_string().contains("ai."), "{listed}");
    // Nor chooses the project it works on.
    let answer = json!({ "id": "agents.answer_project", "params": { "question": 1, "answer": "here" } });
    assert_eq!(agent.code("commands_execute", answer), "agent.not_allowed");
    let asked = window.close();
    assert_eq!(asked.iter().filter(|asks| **asks == Asks::Connect).count(), 1, "{asked:?}");
    assert!(
        asked.iter().any(|asks| matches!(asks, Asks::Command { effects, .. } if effects.contains(&labcraft_engine::registry::Effect::Run))),
        "{asked:?}"
    );
}

#[test]
fn the_agent_does_not_undo_a_step_of_the_user() {
    let scratch = scratch("not-yours");
    let window = Window::open(&scratch, edits);
    let mut agent = Client::attach(&window, "claude");
    agent.ok("node_add", json!({ "file": "check_voltage.lcf", "call": "core.not" }));
    window.user("node.add", json!({ "file": "check_voltage.lcf", "call": "core.not" }));
    // Point 4: `history.not_yours`.
    assert_eq!(agent.code("history_undo", json!({})), "history.not_yours");
    window.close();
}

#[test]
fn under_ask_an_edit_waits_for_the_user_and_a_refusal_changes_nothing() {
    let scratch = scratch("ask");
    let window = Window::open(&scratch, |asks, _| match asks {
        Asks::Connect => Answer::Policy { policy: Policy::Ask, keep: false },
        Asks::Command { label, .. } if label == "Add Node" => Answer::Refuse,
        Asks::Command { .. } => Answer::Allow,
        Asks::Project { .. } => Answer::Leave,
    });
    let mut agent = Client::attach(&window, "claude");
    let before = read(&scratch.project().join("check_voltage.lcf"));
    // A read runs without asking.
    agent.ok("file_read", json!({ "path": "check_voltage.lcf" }));
    // Point 5: refused, `agent.not_allowed`, and the file is as it was.
    assert_eq!(agent.code("node_add", json!({ "file": "check_voltage.lcf", "call": "core.not" })), "agent.not_allowed");
    assert_eq!(read(&scratch.project().join("check_voltage.lcf")), before);
    // Allowed, it runs.
    agent.ok("constant_add", json!({ "file": "check_voltage.lcf", "value": "1" }));
    assert_ne!(read(&scratch.project().join("check_voltage.lcf")), before);
    window.close();
}

#[test]
fn a_refused_connection_gets_nothing_and_two_clients_of_one_name_are_numbered() {
    let scratch = scratch("refused");
    let window = Window::open(&scratch, |asks, client| match (asks, client) {
        (Asks::Connect, "agent 2") => Answer::Refuse,
        (Asks::Connect, _) => Answer::Policy { policy: Policy::All, keep: false },
        _ => Answer::Refuse,
    });
    let mut first = Client::attach(&window, "agent");
    let mut second = Client::attach(&window, "agent");
    first.ok("file_read", json!({ "path": "check_voltage.lcf" }));
    assert_eq!(second.code("file_read", json!({ "path": "check_voltage.lcf" })), "agent.not_allowed");
    first.ok("node_add", json!({ "file": "check_voltage.lcf", "call": "core.not" }));
    let listed = window.user("history.list", json!({}));
    assert_eq!(listed["steps"][0]["author"], "agent", "{listed}");
    window.close();
    assert!(window_gone(&scratch), "the file of the channel goes with the window");
}

fn window_gone(scratch: &Scratch) -> bool {
    std::fs::read_dir(scratch.0.join("channel")).unwrap().next().is_none()
}

const DOUBLE: &str = "labcraft 1\n\nuse core\n\n/// Doubles a number.\nfn double(x: f64) -> (y: f64) {\n    y = core.mul(x, 2)\n}\n";
const FOREVER: &str = "labcraft 1\n\nuse core\n\n/// Counts for ever.\nfn forever() -> (n: f64) {\n    n = loop carry i = 0.0 {\n        m = core.add(i, 1.0)\n        done = core.ge(0.0, m)\n        next i = m\n        until done\n    }\n}\n";

#[test]
fn under_all_a_run_of_the_agent_is_waited_for_off_the_session_and_aborted_as_it_leaves() {
    let scratch = scratch("runs");
    let window = Window::open(&scratch, |_, _| Answer::Policy { policy: Policy::All, keep: false });
    let mut agent = Client::attach(&window, "claude");
    agent.ok("file_write", json!({ "path": "double.lcf", "text": DOUBLE }));
    agent.ok("file_write", json!({ "path": "forever.lcf", "text": FOREVER }));
    // `run.start` waits, as it does headless, but not on the session: the window still answers meanwhile.
    let report = agent.ok("run_start", json!({ "function": "double", "args": { "x": 21.0 } }));
    assert_eq!((report["status"].as_str(), report["outputs"][0]["value"].as_f64()), (Some("ok"), Some(42.0)), "{report}");
    let long = json!({ "function": "forever", "max_iterations": null, "max_nodes": null, "wait": "0 s", "trace": "none" });
    let going = agent.ok("run_start", long);
    assert_eq!(going["status"], "running", "{going}");
    assert!(window.user("history.list", json!({}))["steps"].is_array(), "the session answers the user while the run goes");
    let run = going["run"].as_str().unwrap().to_owned();
    // The agent leaves: its run is aborted.
    drop(agent);
    let mut status = Value::Null;
    for _ in 0..200 {
        status = window.user("run.status", json!({ "run": run }));
        if status["status"] != "running" {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    assert_eq!(status["status"], "aborted", "{status}");
    window.close();
}

const START: &str = "labcraft 1\n\nfn f(x: f64) -> (y: f64) {\n    y = x\n}\n";

/// Scenario 2, point 1: a node added, wired and given a constant, through the direct tools.
#[test]
fn the_agent_adds_a_node_wires_it_and_sets_a_constant() {
    let scratch = scratch("wire");
    std::fs::write(scratch.project().join("f.lcf"), START).unwrap();
    let window = Window::open(&scratch, edits);
    let mut agent = Client::attach(&window, "claude");
    agent.ok("node_add", json!({ "file": "f.lcf", "call": "core.add" }));
    agent.ok("wire_connect", json!({ "file": "f.lcf", "from": "x", "to": "sum.a" }));
    agent.ok("input_set_constant", json!({ "file": "f.lcf", "to": "sum.b", "value": "1.0" }));
    // Worked out by hand from commands.md 6.7: the call takes its inputs in order, the wire then the constant.
    assert!(read(&scratch.project().join("f.lcf")).contains("    sum = core.add(x, 1.0)\n"), "{}", read(&scratch.project().join("f.lcf")));
    let listed = window.user("history.list", json!({}));
    assert_eq!(listed["steps"].as_array().unwrap().len(), 3, "{listed}");
    window.close();
}

/// A wait on a run through `commands_execute` does not hold the session of the window, and an agent under `Edits`
/// stops its own run at once, without a question; not one of the user.
#[test]
#[expect(clippy::disallowed_methods, reason = "a test of the desktop app, never built for WASM")]
fn a_wait_through_commands_execute_does_not_hold_the_window_and_an_agent_stops_its_own_run() {
    let scratch = scratch("own-run");
    std::fs::write(scratch.project().join("forever.lcf"), FOREVER).unwrap();
    let window = Window::open(&scratch, |asks, _| match asks {
        Asks::Connect => Answer::Policy { policy: Policy::Edits, keep: false },
        Asks::Command { .. } => Answer::Allow,
        Asks::Project { .. } => Answer::Leave,
    });
    let mut agent = Client::attach(&window, "claude");
    let long = json!({ "function": "forever", "max_iterations": null, "max_nodes": null, "wait": "0 s", "trace": "none" });
    let going = agent.ok("run_start", long);
    let run = going["run"].as_str().unwrap().to_owned();
    let waiting = std::thread::spawn(move || {
        let waited = agent.ok("commands_execute", json!({ "id": "run.wait", "params": { "run": run, "wait": "3 s" } }));
        (agent, waited)
    });
    std::thread::sleep(Duration::from_millis(300));
    let asked = std::time::Instant::now();
    window.user("history.list", json!({}));
    assert!(asked.elapsed() < Duration::from_secs(2), "the session answered the user while the agent waited: {:?}", asked.elapsed());
    let (mut agent, waited) = waiting.join().unwrap();
    assert_eq!(waited["status"], "running", "{waited}");
    // `run_abort` is answered at once: its own run, under `Edits`.
    let aborted = agent.ok("run_abort", json!({}));
    assert_eq!(aborted["status"], "aborted", "{aborted}");
    window.close();
}

/// The test above tells an answer within 2 s from one held until the wait of the agent ends: it runs last and alone
/// (`.config/nextest.toml`).
#[test]
fn the_runner_runs_the_measured_answer_last_and_alone() {
    common::in_the_clock_group(Some((
        stringify!(a_wait_through_commands_execute_does_not_hold_the_window_and_an_agent_stops_its_own_run),
        a_wait_through_commands_execute_does_not_hold_the_window_and_an_agent_stops_its_own_run,
    )));
}

fn revision_of(path: &Path) -> String {
    labcraft_engine::revision(&std::fs::read(path).unwrap())
}

/// Waits until the session publishes that `agent` waits for the end of the gesture, by its name, or that none does: it
/// publishes once it has answered.
#[expect(clippy::disallowed_methods, reason = "a test of the desktop app, never built for WASM")]
fn wait_until_waiting(window: &Window, agent: Option<&str>) {
    let since = std::time::Instant::now();
    while window.handle().snapshot().waiting.as_deref() != agent {
        assert!(since.elapsed() < Duration::from_secs(10), "the session publishes that {agent:?} waits");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Scenario 2, point 3: while the user draws a wire, an editing command of the agent waits, told so, and runs when the
/// gesture ends; a read does not wait; a command whose `expected_revision` is stale by then is `file.stale`.
#[test]
fn an_edit_of_the_agent_waits_for_the_end_of_a_gesture_and_is_judged_then() {
    let scratch = scratch("gesture");
    let file = scratch.project().join("f.lcf");
    std::fs::write(&file, START).unwrap();
    let window = Window::open(&scratch, edits);
    let mut agent = Client::attach(&window, "claude");
    window.handle().set_gesture(Some(labcraft_engine::Gesture::Wire));
    // A read does not wait, and says the gesture.
    assert_eq!(agent.ok("view_get_state", json!({}))["gesture"], "wire");
    let before = read(&file);
    let adding = std::thread::spawn(move || {
        let told = agent.request_told(
            "tools/call",
            json!({ "name": "node_add", "arguments": { "file": "f.lcf", "call": "core.not" }, "_meta": { "progressToken": "t" } }),
        );
        (agent, told)
    });
    wait_until_waiting(&window, Some("claude"));
    std::thread::sleep(Duration::from_millis(1200));
    assert_eq!(read(&file), before, "nothing is written during the gesture");
    // The window's own commands go on meanwhile.
    window.user("history.list", json!({}));
    window.handle().set_gesture(None);
    let (mut agent, (answer, told)) = adding.join().unwrap();
    assert_ne!(answer["result"]["isError"], true, "{answer}");
    assert!(told.iter().any(|text| text == "waiting for the user"), "{told:?}");
    assert_ne!(read(&file), before);
    wait_until_waiting(&window, None);
    // Stale by the end of the gesture: the user changed the file during it.
    let revision = revision_of(&file);
    window.handle().set_gesture(Some(labcraft_engine::Gesture::Field));
    let stale = std::thread::spawn(move || {
        let code = agent.code("node_add", json!({ "file": "f.lcf", "call": "core.not", "expected_revision": { "f.lcf": revision } }));
        (agent, code)
    });
    wait_until_waiting(&window, Some("claude"));
    window.user("node.add", json!({ "file": "f.lcf", "call": "core.add" }));
    let by_the_user = read(&file);
    window.handle().set_gesture(None);
    let (_agent, code) = stale.join().unwrap();
    assert_eq!(code, "file.stale");
    assert_eq!(read(&file), by_the_user, "the stale command changed nothing");
    window.close();
}

/// Scenario 2, point 3: a gesture that lasts longer than the wait gives the agent `gesture.busy`, and nothing changes.
#[test]
fn a_gesture_longer_than_the_wait_gives_gesture_busy() {
    let scratch = scratch("busy");
    let file = scratch.project().join("f.lcf");
    std::fs::write(&file, START).unwrap();
    let window = Window::open_waiting(&scratch, edits, Duration::from_millis(500));
    let mut agent = Client::attach(&window, "claude");
    window.handle().set_gesture(Some(labcraft_engine::Gesture::Move));
    assert_eq!(agent.code("node_add", json!({ "file": "f.lcf", "call": "core.not" })), "gesture.busy");
    assert_eq!(read(&file), START);
    wait_until_waiting(&window, None);
    // The gesture ends: nothing that waited runs then.
    window.handle().set_gesture(None);
    let listed = window.user("history.list", json!({}));
    assert_eq!(listed["steps"].as_array().unwrap().len(), 0, "{listed}");
    window.close();
}

/// An editing command that waits for the end of a gesture and that its client cancels never runs, and gets no answer
/// (mcp.md 4).
#[test]
fn an_edit_cancelled_while_it_waits_for_a_gesture_never_runs() {
    let scratch = scratch("cancel");
    let file = scratch.project().join("f.lcf");
    std::fs::write(&file, START).unwrap();
    let window = Window::open(&scratch, edits);
    let mut agent = Client::attach(&window, "claude");
    window.handle().set_gesture(Some(labcraft_engine::Gesture::Field));
    let call = json!({ "jsonrpc": "2.0", "id": 100, "method": "tools/call", "params": { "name": "node_add", "arguments": { "file": "f.lcf", "call": "core.not" } } });
    writeln!(agent.stream(), "{call}").unwrap();
    wait_until_waiting(&window, Some("claude"));
    let cancel = json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": 100 } });
    writeln!(agent.stream(), "{cancel}").unwrap();
    agent.stream().flush().unwrap();
    // The next call is answered once the cancelled one is dropped.
    let state = agent.request("tools/call", json!({ "name": "view_get_state", "arguments": {} }));
    assert_eq!(state["result"]["structuredContent"]["gesture"], "field", "{state}");
    window.handle().set_gesture(None);
    let listed = agent.ok("commands_execute", json!({ "id": "history.list", "params": {} }));
    assert_eq!(listed["steps"].as_array().unwrap().len(), 0, "{listed}");
    assert_eq!(read(&file), START);
    assert!(agent.strays.is_empty(), "the cancelled request got an answer: {:?}", agent.strays);
    window.close();
}

/// Whether the window closed the connection of `client`: what it reads next is the end.
fn closed(client: &mut Client) -> bool {
    client.stream().set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let mut line = String::new();
    match client.lines.read_line(&mut line) {
        Ok(read) => read == 0,
        // Windows may reset the connection rather than end it; a read that times out is no closing.
        Err(error) => matches!(error.kind(), std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::ConnectionAborted),
    }
}

/// The pill of the window (ide.md 8): the agents attached by name and policy; another policy for this connection; a
/// disconnection, which closes its connection.
#[test]
fn the_user_changes_the_policy_of_an_agent_and_disconnects_it() {
    let scratch = scratch("pill");
    let window = Window::open(&scratch, |asks, _| match asks {
        Asks::Connect => Answer::Policy { policy: Policy::Ask, keep: false },
        Asks::Command { .. } => Answer::Refuse,
        Asks::Project { .. } => Answer::Leave,
    });
    let mut agent = Client::attach(&window, "claude");
    let agents = window.channel.as_ref().unwrap().agents();
    agent.ok("file_read", json!({ "path": "check_voltage.lcf" }));
    let listed = agents.connected_list();
    assert_eq!(listed.iter().map(|agent| (agent.signed.as_str(), agent.policy)).collect::<Vec<_>>(), [("claude", Some(Policy::Ask))]);
    // Under `Ask` the edit is refused by the user; under `Edits`, given from the pill, it runs without asking.
    assert_eq!(agent.code("node_add", json!({ "file": "check_voltage.lcf", "call": "core.not" })), "agent.not_allowed");
    agents.set_policy(listed[0].id, Policy::Edits);
    agent.ok("node_add", json!({ "file": "check_voltage.lcf", "call": "core.not" }));
    agents.disconnect(listed[0].id);
    assert!(closed(&mut agent), "the connection closes");
    window.close();
}

/// The switch of AI off (ide.md 8): the agents attached are disconnected, and a new one is refused, with the reason
/// that `labcraft-cli mcp` gives as it stops.
#[test]
fn ai_off_disconnects_the_agents_and_refuses_a_new_one() {
    let scratch = scratch("ai-off");
    let window = Window::open(&scratch, edits);
    let mut agent = Client::attach(&window, "claude");
    agent.ok("file_read", json!({ "path": "check_voltage.lcf" }));
    let channel = window.channel.as_ref().unwrap();
    channel.agents().set_enabled(false);
    assert!(closed(&mut agent), "the agent attached is disconnected");
    let entry = attach::read_entry(&channel.file()).unwrap();
    match attach::connect(&entry) {
        Err(attach::NotAttached::Refused(why)) => assert_eq!(why, labcraft::agents::AI_OFF),
        other => panic!("refused: {other:?}"),
    }
    // On again, an agent attaches.
    channel.agents().set_enabled(true);
    let mut again = Client::attach(&window, "claude");
    again.ok("file_read", json!({ "path": "check_voltage.lcf" }));
    window.close();
}

/// Issue #399 (ide.md 8): a client disconnected by the user that keeps its socket open, then a new connection of the
/// same client: the window freed its name as it refused it, so the new one signs `claude`, without a number.
#[test]
fn a_client_disconnected_that_stays_attached_gives_its_name_back_at_once() {
    let scratch = scratch("name-back");
    let window = Window::open(&scratch, edits);
    let mut old = Client::attach(&window, "claude");
    old.ok("file_read", json!({ "path": "check_voltage.lcf" }));
    let agents = agents_of(&window);
    let id = agents.connected_list()[0].id;
    agents.disconnect(id);
    // The old client does not close its end: it is kept, open, until the end of the test.
    let mut again = Client::attach(&window, "claude");
    again.ok("file_read", json!({ "path": "check_voltage.lcf" }));
    let listed = agents.connected_list();
    assert_eq!(listed.iter().map(|agent| agent.signed.as_str()).collect::<Vec<_>>(), ["claude"], "{listed:?}");
    assert_ne!(listed[0].id, id);
    assert!(closed(&mut old), "the old connection was closed by the window");
    drop(old);
    window.close();
}

/// A process that lasts, as a second window opened from this one does (`another_window` of the app): it inherits
/// whatever handle of this process is inheritable as it starts. Killed as it drops.
struct Lasting(std::process::Child);

impl Lasting {
    /// Started now, for a minute: far longer than [`closed`] waits.
    fn start() -> Lasting {
        #[cfg(windows)]
        let mut command = std::process::Command::new("ping");
        #[cfg(windows)]
        command.args(["-n", "61", "127.0.0.1"]);
        #[cfg(not(windows))]
        let mut command = std::process::Command::new("sleep");
        #[cfg(not(windows))]
        command.arg("60");
        let child = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        Lasting(child)
    }
}

impl Drop for Lasting {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Issue #652, its own case, shown not to happen: a process started while an agent is attached, as a second window
/// opened from this one, then the window closes. The client reads the end of its connection at once (within the 10 s
/// of [`closed`]), not when that process ends, a minute later, since `Channel::drop` shuts every stream, which ends the
/// connection whatever handle another process holds; this passed before the fix of #652 too. It guards that path.
#[test]
fn a_window_that_closes_ends_its_agents_while_a_process_it_started_lasts() {
    let scratch = scratch("lasting-close");
    let window = Window::open(&scratch, edits);
    let mut agent = Client::attach(&window, "claude");
    agent.ok("file_read", json!({ "path": "check_voltage.lcf" }));
    let second = Lasting::start();
    window.close();
    assert!(closed(&mut agent), "the connection ends as the window closes, before the process it started");
    drop(second);
}

/// Issue #652, the other way: the client goes, its end shut for writing as `labcraft-cli mcp` shuts it once its stdin
/// closes (`attach::relay`); the window, which still shows its project, ends the connection at once, not when a
/// process it started meanwhile ends.
#[test]
fn a_client_that_goes_is_ended_at_once_while_a_process_of_the_window_lasts() {
    let scratch = scratch("lasting-go");
    let window = Window::open(&scratch, edits);
    let mut agent = Client::attach(&window, "claude");
    agent.ok("file_read", json!({ "path": "check_voltage.lcf" }));
    let second = Lasting::start();
    agent.stream().shutdown(Shutdown::Write).unwrap();
    assert!(closed(&mut agent), "the window ends the connection of a client that went, before the process it started");
    drop(second);
    window.close();
}

/// `labcraft FILE` for a project that a window shows (cli.md 8): the window is given the file to show, once the proofs
/// are made, even with AI off, and no agent comes of it; a process that does not hold the token gives it nothing.
#[test]
fn a_file_to_show_reaches_the_window_with_ai_off_and_makes_no_agent() {
    let scratch = scratch("show");
    let window = Window::open(&scratch, edits);
    let channel = window.channel.as_ref().unwrap();
    channel.agents().set_enabled(false);
    let entry = attach::read_entry(&channel.file()).unwrap();
    attach::show(&entry, "check_voltage.lcf").unwrap();
    assert_eq!(shows_once_there(channel.agents(), 1), ["check_voltage.lcf"]);
    attach::show(&entry, "Verdict.lct").unwrap();
    assert_eq!(shows_once_there(channel.agents(), 1), ["Verdict.lct"]);
    assert!(channel.agents().take_shows().is_empty(), "each is taken once");
    assert!(channel.agents().connected_list().is_empty(), "no agent");
    let forged = attach::Entry { token: "0".repeat(64), ..entry };
    assert!(matches!(attach::show(&forged, "check_voltage.lcf"), Err(attach::NotAttached::Refused(_))));
    assert!(channel.agents().take_shows().is_empty());
    assert!(window.close().is_empty(), "the user was asked nothing");
}

/// The files the window was asked to show, gathered until there are `count`: the server records a file once it has
/// answered its client, so `attach::show` can return before the file is there (#382).
#[expect(clippy::disallowed_methods, reason = "a test of the desktop app, never built for WASM")]
fn shows_once_there(agents: &Agents, count: usize) -> Vec<String> {
    let since = std::time::Instant::now();
    let mut shows = agents.take_shows();
    while shows.len() < count {
        assert!(since.elapsed() < Duration::from_secs(10), "the window has {count} files to show, not {shows:?}");
        std::thread::sleep(Duration::from_millis(10));
        shows.extend(agents.take_shows());
    }
    shows
}

/// The program of the tests of consent: it opens a TCP connection, then closes it (as `labcraft-cli`'s tests of #232).
const REACH: &str = "labcraft 1\n\nuse net\n\n/// Opens a connection and closes it.\nfn reach(host: string, port: u16) -> (err: error) {\n    c, e1 = net.connect(host, port)\n    err = net.close(c, err: e1)\n}\n";

/// A TCP server on `127.0.0.1` that takes every connection (io.md 7: the CI runs `net` against such a server): its port.
fn listener() -> u16 {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            drop(stream);
        }
    });
    port
}

/// The agents of the window.
fn agents_of(window: &Window) -> &Agents {
    window.channel.as_ref().unwrap().agents()
}

/// The parameters of a run of `reach` against `port`, in real time, waiting `wait`.
fn reach_params(port: u16, wait: &str) -> Value {
    json!({ "function": "reach", "mode": "real_time", "wait": wait, "trace": "none", "args": { "host": "127.0.0.1", "port": port } })
}

/// The question that waits on the desk of the window, once it does.
fn consent_asked(window: &Window) -> labcraft_engine::consent::Asked {
    let desk = agents_of(window).desk();
    for _ in 0..2_000 {
        if let Some(question) = desk.pending().into_iter().next() {
            return question;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("no question came");
}

/// The run `reach` of `agent`, in real time, with its question answered `answer`, or none asked: its final report.
fn reach(window: &Window, agent: &mut Client, port: u16, answer: Option<labcraft_engine::consent::ConsentAnswer>) -> Value {
    // The name its steps are signed with, which the question gives: `claude`, the one client of these tests.
    let signed = "claude";
    let params = reach_params(port, "0 s");
    let started = agent.ok("run_start", params);
    let run = started["run"].as_str().unwrap().to_owned();
    if let Some(answer) = answer {
        let question = consent_asked(window);
        // io.md 4, the question: the run, the client, the project, the endpoint and the name the program gave.
        assert_eq!(question.run, run);
        assert_eq!(question.client, signed);
        assert!(question.project.as_ref().is_some_and(|project| project.ends_with("project")), "{question:?}");
        let labcraft_engine::consent::Reaches::Endpoint { endpoint, given } = &question.reaches else { panic!("{question:?}") };
        assert_eq!(*endpoint, format!("tcp:127.0.0.1:{port}"));
        assert!(given.contains("127.0.0.1") && given.contains(&port.to_string()), "{given}");
        // The run waits for the answer.
        assert_eq!(window.user("run.status", json!({ "run": run }))["status"], "running");
        assert!(agents_of(window).desk().answer(question.id, answer));
    }
    agent.ok("run_wait", json!({ "run": run, "wait": "30 s" }))
}

fn err_of(report: &Value) -> Value {
    report["outputs"].as_array().unwrap().iter().find(|output| output["name"] == "err").map(|output| output["value"].clone()).unwrap()
}

/// Issue #239, "How to check" (io.md 4; ide.md 8): under the policy All, a run of the agent that opens `tcp:127.0.0.1:PORT`
/// waits for the question of the window. For this run lets it through and a new run asks again; Until the window closes
/// lets the next runs through without a question, until the client is disconnected; Refuse gives `io.not_allowed`, code
/// 0, on the wire `err`, and the run goes on to its end (status `error`, spec 8.2). A run of the user asks nothing.
#[test]
fn a_run_of_the_agent_asks_the_window_before_it_reaches_a_real_endpoint() {
    use labcraft_engine::consent::ConsentAnswer;
    let scratch = scratch("consent");
    let port = listener();
    let window = Window::open(&scratch, |_, _| Answer::Policy { policy: Policy::All, keep: false });
    let mut agent = Client::attach(&window, "claude");
    agent.ok("file_write", json!({ "path": "reach.lcf", "text": REACH }));
    let report = reach(&window, &mut agent, port, Some(ConsentAnswer::ThisRun));
    assert_eq!((report["status"].as_str(), err_of(&report)), (Some("ok"), Value::Null), "{report}");
    // A new run asks again; Until the window closes holds for the next one.
    let report = reach(&window, &mut agent, port, Some(ConsentAnswer::UntilClosed));
    assert_eq!(err_of(&report), Value::Null, "{report}");
    let report = reach(&window, &mut agent, port, None);
    assert_eq!(err_of(&report), Value::Null, "no question: {report}");
    assert!(agents_of(&window).desk().pending().is_empty());
    // Its policy changed, even to the same one, its answers are forgotten: asked again.
    let agents = agents_of(&window);
    let id = agents.connected_list()[0].id;
    agents.set_policy(id, Policy::All);
    let report = reach(&window, &mut agent, port, Some(ConsentAnswer::UntilClosed));
    assert_eq!(err_of(&report), Value::Null, "{report}");
    // Disconnected, its answers are forgotten: the client attached again is asked, and refused.
    agents.disconnect(id);
    assert!(closed(&mut agent));
    // Its relay, `labcraft-cli mcp`, ends as the window closes the connection: so does this client.
    drop(agent);
    // Attached again under the same name `claude`, which it had Until the window closes, and which the disconnection
    // freed at once (#399): it is asked again.
    let mut agent = Client::attach(&window, "claude");
    let listed = agents_of(&window).connected_list();
    assert_eq!(listed.iter().map(|agent| agent.signed.as_str()).collect::<Vec<_>>(), ["claude"], "{listed:?}");
    let report = reach(&window, &mut agent, port, Some(ConsentAnswer::Refuse));
    let err = err_of(&report);
    assert_eq!(
        (report["status"].as_str(), err["category"].as_str(), err["code"].as_i64()),
        (Some("error"), Some("io.not_allowed"), Some(0)),
        "{report}"
    );
    // A run of the user, the same program: no question (io.md 9).
    let user = reach_params(port, "30 s");
    let report = window.user("run.start", user);
    assert_eq!((report["status"].as_str(), err_of(&report)), (Some("ok"), Value::Null), "{report}");
    assert!(agents_of(&window).desk().pending().is_empty());
    window.close();
}

/// The program of the test of files: it writes `text` to `path` (libs/file).
const PUT: &str = "labcraft 1\n\nuse file\n\n/// Writes `text` to `path`.\nfn put(path: string, text: string) -> (err: error) {\n    err = file.write_text(path, text)\n}\n";

/// Issue #235 through the window (io.md 4 and 5): a run of the agent that writes a file outside the project waits for the
/// question of the window. The question names the path, in its real form, and the folder that the answer covers, the one
/// that holds the file. The answer For this run lets the write through. A file of the project asks nothing.
#[test]
fn a_run_of_the_agent_asks_the_window_before_it_writes_a_file_outside_the_project() {
    use labcraft_engine::consent::{ConsentAnswer, Reaches};
    let scratch = scratch("consent-file");
    let outside = scratch.0.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    let outside = outside.canonicalize().unwrap();
    let window = Window::open(&scratch, |_, _| Answer::Policy { policy: Policy::All, keep: false });
    let mut agent = Client::attach(&window, "claude");
    agent.ok("file_write", json!({ "path": "put.lcf", "text": PUT }));
    let args = json!({ "path": "../outside/r.csv", "text": "1" });
    let started = agent.ok("run_start", json!({ "function": "put", "mode": "real_time", "wait": "0 s", "trace": "none", "args": args }));
    let run = started["run"].as_str().unwrap().to_owned();
    let question = consent_asked(&window);
    assert_eq!((question.run.as_str(), question.client.as_str()), (run.as_str(), "claude"));
    assert_eq!(question.reaches, Reaches::Path { path: outside.join("r.csv"), folder: outside.clone() });
    assert!(!outside.join("r.csv").exists(), "the run waits for the answer");
    assert!(agents_of(&window).desk().answer(question.id, ConsentAnswer::ThisRun));
    let report = agent.ok("run_wait", json!({ "run": run, "wait": "30 s" }));
    assert_eq!((report["status"].as_str(), err_of(&report)), (Some("ok"), Value::Null), "{report}");
    assert_eq!(std::fs::read_to_string(outside.join("r.csv")).unwrap(), "1");
    let inside = json!({ "function": "put", "wait": "30 s", "trace": "none", "args": { "path": "r.csv", "text": "2" } });
    let report = agent.ok("run_start", inside);
    assert_eq!(err_of(&report), Value::Null, "{report}");
    assert!(agents_of(&window).desk().pending().is_empty(), "no question inside the project");
    window.close();
}

/// A run of the agent aborted while its question waits ends as any abort, and the question goes (io.md 4).
#[test]
fn an_abort_while_the_question_waits_takes_it_away() {
    let scratch = scratch("consent-abort");
    let port = listener();
    let window = Window::open(&scratch, |_, _| Answer::Policy { policy: Policy::All, keep: false });
    let mut agent = Client::attach(&window, "claude");
    agent.ok("file_write", json!({ "path": "reach.lcf", "text": REACH }));
    let params = reach_params(port, "0 s");
    let run = agent.ok("run_start", params)["run"].as_str().unwrap().to_owned();
    consent_asked(&window);
    let report = agent.ok("run_abort", json!({ "run": run }));
    assert_eq!(report["status"], "aborted", "{report}");
    assert!(agents_of(&window).desk().pending().is_empty());
    window.close();
}

/// Real hardware in the `Run` panel (ide.md 4; io.md 9) starts `run.start` with no `sim` and `mode: "real_time"`; then, by
/// the table of io.md 3 ("Without `--sim`, real time"), a `SIM::` name is not found: `visa.resource_not_found`, the category
/// of the library (libs/visa, "Where a name goes"), after the timeout of the open.
#[test]
fn on_real_hardware_a_sim_name_is_not_found() {
    let scratch = scratch("real-hardware");
    let program = "labcraft 1\n\nuse visa\n\n/// Opens a simulated instrument.\nfn sim_name() -> (err: error) {\n    s, e = visa.open(\"SIM::DMM0\", timeout: 100 ms)\n    err = visa.close(s, err: e)\n}\n";
    std::fs::write(scratch.project().join("sim_name.lcf"), program).unwrap();
    let window = Window::open(&scratch, edits);
    let report = window.user("run.start", json!({ "function": "sim_name", "wait": "30 s", "trace": "none", "mode": "real_time" }));
    assert_eq!(err_of(&report)["category"], "visa.resource_not_found", "{report}");
    window.close();
}
