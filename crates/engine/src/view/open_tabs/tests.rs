//! What a project had open, put back by `view.open`. What is expected is written by hand from ide.md 3 and 9.

use std::path::PathBuf;
use std::sync::Arc;

use labcraft_types::Limits;
use serde_json::{Value, json};

use super::*;
use crate::{Config, Memory, Shipped, ShippedFile, ShippedLibrary, Still};

const FUNCTION: &str = "labcraft 1\n\nuse core\n\nfn NAME(x: f64) -> (y: f64) {\n    y = core.neg(x)\n}\n";
const SCALE: &str = "labcraft 1\n\nuse core\n\nfn scale(x: f64) -> (y: f64) {\n    y = core.mul(x, 2.0)\n}\n";

/// `a`, `b` and `c`, and the shipped library `meter` with `scale`; nothing open yet.
fn session() -> Session {
    let memory = Arc::new(Memory::new());
    for name in ["a", "b", "c"] {
        memory.put(format!("/p/{name}.lcf"), FUNCTION.replace("NAME", name));
    }
    let meter = ShippedLibrary {
        name: "meter",
        manifest: "name = \"meter\"\nversion = \"0.1.0\"\n",
        files: vec![ShippedFile { name: "scale.lcf", bytes: SCALE.as_bytes() }],
        simulations: Vec::new(),
    };
    let config = Config {
        root: PathBuf::from("/p"),
        lib_paths: Vec::new(),
        limits: Limits::default(),
        shipped: Shipped::new(vec![meter]),
        natives: Vec::new(),
        clock: Arc::new(Still),
        process: 0,
    };
    let mut session = Session::new(memory, config, false).unwrap();
    session.with_window();
    session
}

fn ok(session: &mut Session, id: &str, params: Value) {
    session.execute(id, &params).unwrap_or_else(|error| panic!("{id}: {error:?}"));
}

fn open(session: &mut Session, left: OpenTabs) {
    session.reopen(Some(left));
    ok(session, "view.open", json!({ "folder": "." }));
}

fn function(name: &str) -> Opened {
    Opened::Function(name.to_owned())
}

fn tab(name: &str) -> OpenTab {
    OpenTab { tab: function(name), view: None, split: None, divider: None }
}

fn tabs(names: &[&str], shown: &str) -> OpenTabs {
    OpenTabs { tabs: names.iter().map(|name| tab(name)).collect(), windows: Vec::new(), shown: Some(function(shown)) }
}

fn windows(session: &Session) -> Vec<Opened> {
    session.view().detached.iter().filter_map(|window| window.tab()).collect()
}

/// A preview is left out; when it is shown, the tab after it is the one shown, else the one before it.
#[test]
fn a_preview_is_not_among_what_is_open() {
    let mut session = session();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_function", json!({ "function": "b", "preview": true }));
    ok(&mut session, "view.show_function", json!({ "function": "c" }));
    ok(&mut session, "view.show_function", json!({ "function": "b", "preview": true }));
    assert_eq!(OpenTabs::of(session.view()), tabs(&["a", "c"], "c"));
    // The preview last: the tab before it.
    ok(&mut session, "view.move_tab", json!({ "function": "b", "to": 2 }));
    assert_eq!(OpenTabs::of(session.view()), tabs(&["a", "c"], "c"));
}

/// While every function has its window, tabs kept from before the mode was turned on come back as windows, after those
/// kept, the one shown last.
#[test]
fn with_every_function_in_its_window_the_tabs_come_back_as_windows() {
    let mut session = session();
    session.set_user_settings(&[(crate::settings::FUNCTIONS_IN_WINDOWS.to_owned(), json!(true))].into_iter().collect());
    session.with_windows();
    open(&mut session, OpenTabs { windows: vec![tab("c")], ..tabs(&["a", "b"], "a") });
    assert_eq!(session.view().opened, Vec::<Opened>::new());
    assert_eq!(windows(&session), [function("c"), function("b"), function("a")]);
}

/// A tab of a function of a shipped library comes back too, its library read.
#[test]
fn a_tab_of_a_shipped_library_comes_back() {
    let mut session = session();
    open(&mut session, tabs(&["meter.scale", "b"], "meter.scale"));
    assert_eq!(session.view().opened, [function("meter.scale"), function("b")]);
    assert_eq!(session.view().main.function.as_deref(), Some("meter.scale"));
    assert!(session.view().main.drawing.is_some());
}

/// What no tab can show is left as a tab opens, and a tab kept twice is one.
#[test]
fn what_no_tab_can_show_is_left_out() {
    let mut session = session();
    let odd = OpenTab { view: Some(ViewKind::Type), split: Some(ViewKind::Block), divider: Some(7.0), ..tab("a") };
    let lone = OpenTab { view: Some(ViewKind::Text), split: Some(ViewKind::Diagram), divider: Some(1.5), ..tab("b") };
    open(&mut session, OpenTabs { tabs: vec![odd, lone, tab("a")], windows: vec![tab("b")], shown: None });
    let view = session.view();
    assert_eq!(view.opened, [function("a"), function("b")]);
    assert_eq!(view.tabs.get("a"), None);
    assert_eq!(view.tabs.get("b"), Some(&Tab { view: ViewKind::Text, split: Some(ViewKind::Diagram), divider: 0.5 }));
    assert_eq!(windows(&session), Vec::<Opened>::new());
    assert_eq!(session.view().main.function.as_deref(), Some("a"));
}
