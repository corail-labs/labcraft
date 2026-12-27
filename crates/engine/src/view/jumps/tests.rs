//! `view.back` and `view.forward` (commands.md 6.7), without a window. What is expected is worked out by hand from ide.md 3.

use std::path::PathBuf;
use std::sync::Arc;

use labcraft_types::Limits;

use super::*;
use crate::{Author, Config, Memory, Shipped, Still};

const A: &str = "labcraft 1\n\nuse core\n\nfn a(x: f64) -> (y: f64) {\n    p = b(x)\n    q = core.mul(p, 2.0)\n    y = core.add(q, 1.0)\n}\n";
const LEAF: &str = "labcraft 1\n\nuse core\n\nfn NAME(x: f64) -> (y: f64) {\n    p = core.neg(x)\n    y = core.add(p, 1.0)\n}\n";

/// `a`, which calls `b`, then `b`, `c`, `d` and the type `Volts`; `a` is shown.
fn session() -> Session {
    let memory = Arc::new(Memory::new());
    memory.put("/p/a.lcf", A);
    for name in ["b", "c", "d"] {
        memory.put(format!("/p/{name}.lcf"), LEAF.replace("NAME", name));
    }
    memory.put("/p/Volts.lct", "labcraft 1\n\ntype Volts = f64[V]\n");
    let config = Config {
        root: PathBuf::from("/p"),
        lib_paths: Vec::new(),
        limits: Limits::default(),
        shipped: Shipped::default(),
        natives: Vec::new(),
        clock: Arc::new(Still),
        process: 0,
    };
    let mut session = Session::new(memory, config, false).unwrap();
    session.with_window();
    session.open_on(Some("a".to_owned()));
    ok(&mut session, "view.open", json!({ "folder": "." }));
    assert_eq!(shown(&session), "a");
    session
}

fn ok(session: &mut Session, id: &str, params: Value) -> Value {
    session.execute(id, &params).unwrap_or_else(|error| panic!("{id}: {error:?}"))
}

/// What the window of the project shows.
fn shown(session: &Session) -> String {
    session.view().main.tab().map(|tab| tab.name().to_owned()).unwrap_or_default()
}

/// A double click on a call, or F12: from the tab that the window of the project shows.
fn jump(session: &mut Session, to: &str) {
    ok(session, "view.show_function", json!({ "function": to, "jump": {} }));
}

/// A single click in `Project`.
fn glance(session: &mut Session, to: &str) {
    ok(session, "view.show_function", json!({ "function": to, "preview": true, "jump": {} }));
}

/// A click on the title of a tab.
fn title(session: &mut Session, to: &str) {
    ok(session, "view.show_function", json!({ "function": to }));
}

fn back(session: &mut Session) -> String {
    ok(session, "view.back", json!({}));
    shown(session)
}

fn forward(session: &mut Session) -> String {
    ok(session, "view.forward", json!({}));
    shown(session)
}

fn nowhere(session: &mut Session, id: &str) {
    let error = session.execute(id, &json!({})).expect_err(id);
    assert_eq!(error.code, "history.empty", "{id}");
}

fn select(session: &mut Session, function: &str, nodes: &[&str]) {
    ok(session, "view.select", json!({ "function": function, "nodes": nodes }));
}

fn selected(session: &Session) -> Vec<String> {
    session.view().main.selection.nodes.clone()
}

#[test]
fn back_gives_the_selection_back_and_forward_goes_again() {
    let mut session = session();
    nowhere(&mut session, "view.back");
    select(&mut session, "a", &["q"]);
    jump(&mut session, "b");
    select(&mut session, "b", &["p"]);
    jump(&mut session, "c");
    assert_eq!(ok(&mut session, "view.back", json!({})), json!({ "function": "b" }));
    assert_eq!(selected(&session), ["p"]);
    assert_eq!(back(&mut session), "a");
    assert_eq!(selected(&session), ["q"]);
    nowhere(&mut session, "view.back");
    assert_eq!(forward(&mut session), "b");
    assert_eq!(selected(&session), ["p"]);
    assert_eq!(forward(&mut session), "c");
    nowhere(&mut session, "view.forward");
}

#[test]
fn a_new_jump_leaves_nothing_to_go_forward_to() {
    let mut session = session();
    jump(&mut session, "b");
    assert_eq!(back(&mut session), "a");
    jump(&mut session, "c");
    nowhere(&mut session, "view.forward");
    assert_eq!(back(&mut session), "a");
}

/// From A to B, then a click on the title of C: Back goes to A, and Forward to C, the tab left.
#[test]
fn a_click_on_a_title_is_no_jump() {
    let mut session = session();
    jump(&mut session, "c");
    assert_eq!(back(&mut session), "a");
    jump(&mut session, "b");
    title(&mut session, "c");
    assert_eq!(back(&mut session), "a");
    assert_eq!(forward(&mut session), "c");
    // The tab already shown is never where Back goes.
    title(&mut session, "a");
    nowhere(&mut session, "view.back");
}

#[test]
fn a_single_click_counts_once_it_is_kept_or_left() {
    let mut session = session();
    // Left for another preview: the user is still in `a`.
    glance(&mut session, "b");
    glance(&mut session, "c");
    assert_eq!(back(&mut session), "a");
    nowhere(&mut session, "view.back");
    assert_eq!(forward(&mut session), "c");
    assert_eq!(back(&mut session), "a");
    // Left by a jump.
    glance(&mut session, "b");
    jump(&mut session, "d");
    assert_eq!((back(&mut session), back(&mut session)), ("b".to_owned(), "a".to_owned()));
    // Kept, by the second click of a double click.
    glance(&mut session, "b");
    jump(&mut session, "b");
    title(&mut session, "c");
    assert_eq!(back(&mut session), "a");
}

/// A preview left by the title of another tab was no jump: only what is kept, or gone on from, counts.
#[test]
fn a_preview_left_by_a_title_does_not_count() {
    let mut session = session();
    jump(&mut session, "c");
    glance(&mut session, "b");
    title(&mut session, "a");
    nowhere(&mut session, "view.back");
}

/// Back from a window of its own leaves the preview of the other window as it was: Back from it goes to where it was opened from.
#[test]
fn back_in_another_window_keeps_where_a_preview_was_opened_from() {
    let mut session = session();
    jump(&mut session, "d");
    ok(&mut session, "view.detach", json!({ "function": "d" }));
    title(&mut session, "c");
    glance(&mut session, "b");
    ok(&mut session, "view.back", json!({ "function": "d" }));
    assert_eq!(shown(&session), "a");
    ok(&mut session, "view.show_function", json!({ "function": "b", "preview": true }));
    assert_eq!(back(&mut session), "c");
}

/// A jump from a window that shows no tab adds no place, and leaves Forward nowhere to go, as any jump; a single click does once
/// the user goes on from it.
#[test]
fn a_jump_from_an_empty_window_leaves_nothing_to_go_forward_to() {
    for by_click in [false, true] {
        let mut session = session();
        jump(&mut session, "b");
        assert_eq!(back(&mut session), "a");
        ok(&mut session, "view.close_all", json!({}));
        assert_eq!(shown(&session), "");
        if by_click {
            glance(&mut session, "c");
            assert_eq!(session.view().jumps.forward, [Opened::Function("b".to_owned())]);
            jump(&mut session, "c");
        } else {
            jump(&mut session, "c");
        }
        nowhere(&mut session, "view.forward");
        nowhere(&mut session, "view.back");
    }
}

#[test]
fn a_tab_closed_opens_again_on_its_view() {
    let mut session = session();
    jump(&mut session, "b");
    ok(&mut session, "view.set_view", json!({ "function": "b", "view": "diagram", "split": "text" }));
    select(&mut session, "b", &["p"]);
    jump(&mut session, "c");
    ok(&mut session, "view.close_function", json!({ "function": "b" }));
    assert_eq!(back(&mut session), "b");
    let view = session.view();
    assert_eq!(window::tab_of(view, "b").split, Some(ViewKind::Text));
    assert_eq!(selected(&session), ["p"]);
    assert_eq!(session.view().preview, None);
}

#[test]
fn a_rename_and_its_undo_are_followed() {
    let mut session = session();
    jump(&mut session, "b");
    select(&mut session, "b", &["p"]);
    jump(&mut session, "c");
    ok(&mut session, "function.rename", json!({ "file": "b.lcf", "name": "fresh" }));
    assert_eq!(back(&mut session), "fresh");
    assert_eq!(selected(&session), ["p"]);
    assert_eq!(forward(&mut session), "c");
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(back(&mut session), "b");
    assert_eq!(back(&mut session), "a");
}

#[test]
fn a_function_deleted_is_passed_over_and_comes_back_with_the_undo() {
    let mut session = session();
    jump(&mut session, "b");
    jump(&mut session, "c");
    ok(&mut session, "file.delete", json!({ "path": "b.lcf" }));
    session.files_changed();
    assert_eq!(session.view().jumps.back, [Opened::Function("a".to_owned())]);
    assert_eq!(back(&mut session), "a");
    assert_eq!(forward(&mut session), "c");
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(back(&mut session), "b");
    assert_eq!(back(&mut session), "a");
    assert_eq!((forward(&mut session), forward(&mut session)), ("b".to_owned(), "c".to_owned()));
}

#[test]
fn what_the_function_no_longer_has_leaves_the_selection() {
    let mut session = session();
    select(&mut session, "a", &["p", "q"]);
    jump(&mut session, "b");
    ok(&mut session, "value.rename", json!({ "file": "a.lcf", "value": "q", "name": "r" }));
    assert_eq!(back(&mut session), "a");
    assert_eq!(selected(&session), ["p"]);
}

/// The node of `y` by its line, 8: on line 9 once a line comes before it, it leaves the selection.
#[test]
fn a_node_named_by_its_line_stays_while_it_is_on_it() {
    let mut session = session();
    select(&mut session, "a", &["@8"]);
    jump(&mut session, "b");
    assert_eq!(back(&mut session), "a");
    assert_eq!(selected(&session), ["@8"]);
    assert_eq!(forward(&mut session), "b");
    let later = A.replace("    p = b(x)\n", "    n = core.neg(x)\n    p = b(x)\n");
    ok(&mut session, "file.write", json!({ "path": "a.lcf", "text": later }));
    assert_eq!(back(&mut session), "a");
    assert!(selected(&session).is_empty(), "line 8 is another node now");
}

#[test]
fn a_type_is_gone_to_as_a_function() {
    let mut session = session();
    ok(&mut session, "view.show_file", json!({ "file": "Volts.lct", "jump": { "function": "a" } }));
    ok(&mut session, "view.set_view", json!({ "file": "Volts.lct", "view": "text" }));
    jump(&mut session, "b");
    ok(&mut session, "view.close_function", json!({ "file": "Volts.lct" }));
    ok(&mut session, "type.rename", json!({ "file": "Volts.lct", "name": "Level" }));
    assert_eq!(ok(&mut session, "view.back", json!({})), json!({ "file": "Level.lct" }));
    assert_eq!(window::view_of_type(session.view(), "Level.lct"), ViewKind::Text);
    assert_eq!(back(&mut session), "a");
}

/// One history for all the windows: a jump from a window of its own goes back to it, and to a tab once it is closed.
#[test]
fn a_jump_from_a_window_goes_back_to_it() {
    let mut session = session();
    title(&mut session, "b");
    ok(&mut session, "view.detach", json!({ "function": "b" }));
    select(&mut session, "b", &["p"]);
    ok(&mut session, "view.show_function", json!({ "function": "c", "jump": { "function": "b" } }));
    assert_eq!(shown(&session), "c");
    assert_eq!(ok(&mut session, "view.back", json!({})), json!({ "function": "b" }));
    let detached = |session: &Session| session.view().detached.iter().map(|shown| shown.selection.nodes.clone()).collect::<Vec<_>>();
    assert_eq!((shown(&session).as_str(), detached(&session)), ("c", vec![vec!["p".to_owned()]]));
    // From the window of `b`.
    assert_eq!(ok(&mut session, "view.forward", json!({ "function": "b" })), json!({ "function": "c" }));
    ok(&mut session, "view.close_function", json!({ "function": "b" }));
    assert_eq!(back(&mut session), "b");
    assert!(session.view().detached.is_empty());
}

#[test]
fn an_agent_makes_no_jump_and_does_not_go_back() {
    let mut session = session();
    let agent = Author::Agent("claude".to_owned());
    session.execute_as(&agent, "view.show_function", &json!({ "function": "b", "jump": {} })).unwrap();
    nowhere(&mut session, "view.back");
    title(&mut session, "a");
    jump(&mut session, "c");
    for id in ["view.back", "view.forward"] {
        assert_eq!(session.execute_as(&agent, id, &json!({})).unwrap_err().code, "agent.not_allowed", "{id}");
    }
}

#[test]
fn the_oldest_place_goes_past_a_hundred_and_another_folder_forgets_all() {
    let mut session = session();
    jump(&mut session, "d");
    for _ in 0..50 {
        jump(&mut session, "b");
        jump(&mut session, "c");
    }
    let back = session.view().jumps.back.clone();
    assert_eq!(back.len(), 100);
    // Of the 101 places, that of `a` went.
    assert_eq!(back.first(), Some(&Opened::Function("d".to_owned())));
    ok(&mut session, "view.open", json!({ "folder": "." }));
    assert_eq!(session.view().jumps, Jumps::default());
}
