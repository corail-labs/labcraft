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
    session_and_files().0
}

/// [`session`], and its files, for a change from outside.
fn session_and_files() -> (Session, Arc<Memory>) {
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
    let mut session = Session::new(memory.clone(), config, false).unwrap();
    session.with_window();
    session.open_on(Some("a".to_owned()));
    ok(&mut session, "view.open", json!({ "folder": "." }));
    assert_eq!(shown(&session), "a");
    (session, memory)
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
    assert_eq!(window::view_of_file(session.view(), "Level.lct"), ViewKind::Text);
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

/// The tabs, by name, and the one in preview.
fn tabs(session: &Session) -> (Vec<String>, Option<String>) {
    let name = |tab: &Opened| tab.name().to_owned();
    (session.view().opened.iter().map(name).collect(), session.view().preview.as_ref().map(name))
}

/// A single click in `Project` on a file.
fn glance_at_file(session: &mut Session, file: &str) {
    ok(session, "view.show_file", json!({ "file": file, "preview": true, "jump": {} }));
}

fn move_p(file: &str) -> Value {
    json!({ "file": file, "nodes": ["p"], "by": [16, 0] })
}

fn text_of(session: &mut Session, file: &str) -> String {
    ok(session, "file.read", json!({ "path": file }))["text"].as_str().unwrap().to_owned()
}

/// By hand from ide.md 3: a preview is "kept when the user edits it", so the next one opens beside it, and Back goes to where it was
/// opened from. Each way to edit the function in preview, `b`, under the name it has after.
#[test]
fn a_preview_that_the_user_edits_stays() {
    let typed = LEAF.replace("NAME", "b").replace("1.0", "2.0");
    let ways = [
        ("node.move", move_p("b.lcf"), "b"),
        ("node.move", move_p("./b.lcf"), "b"),
        (
            "commands.batch",
            json!({ "commands": [{ "id": "node.move", "params": move_p("d.lcf") }, { "id": "node.move", "params": move_p("b.lcf") }] }),
            "b",
        ),
        ("commands.execute", json!({ "id": "node.move", "params": move_p("b.lcf") }), "b"),
        ("text.save", json!({ "path": "b.lcf", "text": typed }), "b"),
        ("file.write", json!({ "path": "b.lcf", "text": typed }), "b"),
        ("function.extract", json!({ "file": "b.lcf", "nodes": ["p"], "name": "part" }), "b"),
        ("function.rename", json!({ "file": "b.lcf", "name": "fresh" }), "fresh"),
    ];
    for (id, params, name) in ways {
        let mut session = session();
        glance(&mut session, "b");
        assert_eq!(tabs(&session), (vec!["a".to_owned(), "b".to_owned()], Some("b".to_owned())));
        ok(&mut session, id, params);
        // In the publication of the edit itself, before the folder is read again.
        assert_eq!(session.view().preview, None, "{id}");
        glance(&mut session, "c");
        assert_eq!(tabs(&session), (vec!["a".to_owned(), name.to_owned(), "c".to_owned()], Some("c".to_owned())), "{id}");
        assert_eq!((back(&mut session), back(&mut session)), (name.to_owned(), "a".to_owned()), "{id}");
    }
}

/// The same for a type, by a command of its form and by its text.
#[test]
fn a_type_in_preview_that_the_user_edits_stays() {
    for (id, params) in [
        ("type.set_doc", json!({ "file": "Volts.lct", "doc": "A voltage." })),
        ("text.save", json!({ "path": "Volts.lct", "text": "labcraft 1\n\ntype Volts = f64[mV]\n" })),
    ] {
        let mut session = session();
        glance_at_file(&mut session, "Volts.lct");
        ok(&mut session, id, params);
        assert_eq!(session.view().preview, None, "{id}");
        glance(&mut session, "b");
        assert_eq!(tabs(&session), (vec!["a".to_owned(), "Volts.lct".to_owned(), "b".to_owned()], Some("b".to_owned())), "{id}");
    }
}

/// What does not edit the function in preview, `b`, by the user leaves it in preview: the next one takes its place, and Back goes to `a`.
#[test]
fn a_preview_that_the_user_does_not_edit_is_replaced() {
    let same = LEAF.replace("NAME", "b");
    let agent = Author::Agent("claude".to_owned());
    let ways = [
        // By an agent; on another function.
        (&agent, "node.move", move_p("b.lcf"), true),
        (&Author::User, "node.move", move_p("c.lcf"), true),
        // Refused, or with nothing to change.
        (&Author::User, "node.move", json!({ "file": "b.lcf", "nodes": ["nowhere"], "by": [16, 0] }), false),
        (&Author::User, "file.write", json!({ "path": "b.lcf", "text": same }), true),
        (&Author::User, "text.save", json!({ "path": "b.lcf", "text": same }), true),
        // Typed, and not written.
        (&Author::User, "text.save", json!({ "path": "b.lcf", "text": "labcraft 1\n\nfn (" }), true),
        // No edit.
        (&Author::User, "view.select", json!({ "function": "b", "nodes": ["p"] }), true),
        (&Author::User, "file.read", json!({ "path": "b.lcf" }), true),
    ];
    for (author, id, params, done) in ways {
        let mut session = session();
        glance(&mut session, "b");
        assert_eq!(session.execute_as(author, id, &params).is_ok(), done, "{id} {params}");
        assert_eq!(session.view().preview, Some(Opened::Function("b".to_owned())), "{id} {params}");
        glance(&mut session, "d");
        assert_eq!(tabs(&session), (vec!["a".to_owned(), "d".to_owned()], Some("d".to_owned())), "{id} {params}");
        assert_eq!(back(&mut session), "a", "{id} {params}");
        nowhere(&mut session, "view.back");
    }
}

/// `a` calls `b`: the rename of `b` writes `a`, which the user did not name.
#[test]
fn a_caller_in_preview_that_a_rename_updates_stays_in_preview() {
    let mut session = session();
    jump(&mut session, "c");
    ok(&mut session, "view.close_function", json!({ "function": "a" }));
    glance(&mut session, "a");
    ok(&mut session, "function.rename", json!({ "file": "b.lcf", "name": "fresh" }));
    assert!(text_of(&mut session, "a.lcf").contains("p = fresh(x)"));
    assert_eq!(session.view().preview, Some(Opened::Function("a".to_owned())));
}

/// An undo takes the edit back, not the tab; a function deleted has none, and leaves no jump.
#[test]
fn an_undo_leaves_the_tab_kept_and_a_deletion_keeps_none() {
    let mut session = session();
    glance(&mut session, "b");
    ok(&mut session, "node.move", move_p("b.lcf"));
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text_of(&mut session, "b.lcf"), LEAF.replace("NAME", "b"));
    glance(&mut session, "c");
    assert_eq!(tabs(&session), (vec!["a".to_owned(), "b".to_owned(), "c".to_owned()], Some("c".to_owned())));
    ok(&mut session, "file.delete", json!({ "path": "c.lcf" }));
    session.files_changed();
    assert_eq!(tabs(&session), (vec!["a".to_owned(), "b".to_owned()], None));
    assert_eq!(session.view().jumps.back, [Opened::Function("a".to_owned())]);
}

#[test]
fn a_type_in_preview_that_the_user_renames_stays() {
    let mut session = session();
    glance_at_file(&mut session, "Volts.lct");
    ok(&mut session, "type.rename", json!({ "file": "Volts.lct", "name": "Level" }));
    glance(&mut session, "b");
    assert_eq!(tabs(&session), (vec!["a".to_owned(), "Level.lct".to_owned(), "b".to_owned()], Some("b".to_owned())));
}

/// Neither an undo of an edit of `b`, made before it was in preview, nor a change of its file outside LabCraft is an edit by the user.
#[test]
fn an_undo_or_a_change_from_outside_leaves_the_preview() {
    let (mut session, memory) = session_and_files();
    ok(&mut session, "node.move", move_p("b.lcf"));
    glance(&mut session, "b");
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text_of(&mut session, "b.lcf"), LEAF.replace("NAME", "b"));
    assert_eq!(session.view().preview, Some(Opened::Function("b".to_owned())), "undo");
    ok(&mut session, "history.redo", json!({}));
    assert_eq!(session.view().preview, Some(Opened::Function("b".to_owned())), "redo");
    memory.put("/p/b.lcf", LEAF.replace("NAME", "b").replace("1.0", "3.0"));
    ok(&mut session, "node.move", move_p("c.lcf"));
    session.files_changed();
    assert_eq!(session.view().preview, Some(Opened::Function("b".to_owned())), "outside");
}

/// Kept on the screen, it is a jump, and Forward has nowhere to go; renamed from `Project` behind the tab of `a`, it is none.
#[test]
fn a_preview_edited_is_a_jump_only_when_it_is_shown() {
    for behind in [false, true] {
        let mut session = session();
        jump(&mut session, "d");
        assert_eq!(back(&mut session), "a");
        glance(&mut session, "b");
        if behind {
            title(&mut session, "a");
        }
        ok(&mut session, "function.rename", json!({ "file": "b.lcf", "name": "fresh" }));
        assert_eq!(session.view().preview, None);
        if behind {
            assert_eq!(forward(&mut session), "d");
        } else {
            nowhere(&mut session, "view.forward");
            assert_eq!(back(&mut session), "a");
        }
    }
}
