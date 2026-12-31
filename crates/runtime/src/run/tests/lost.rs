//! The errors that a run lost (spec 7.5; commands.md 7, `lost_errors`): which node says one, how many times, and when none does. Every expected
//! value is worked out by hand from the program and those rules: `errors.make` always gives its error, and `time.wait` passes on the one it receives
//! (spec 7.2).

use super::*;
use crate::run::LOST_MAX;

/// A function of these lines, which start at line 7 of its file.
fn program(lines: &str) -> String {
    let lines: String = lines.lines().map(|line| format!("    {line}\n")).collect();
    format!("labcraft 1\n\nuse errors\nuse time\n\nfn f() -> (err: error) {{\n{lines}}}\n")
}

/// What the run says that it lost: the function and the node, with what it calls when it has no name, the category and how many times.
fn lost(ran: &Ran) -> Vec<String> {
    let said = ran.end.lost.errors.iter().map(|at| {
        let function = &ran.program.functions[at.function.0 as usize].shown;
        let calls = at.calls.as_deref().map(|calls| format!(" ({calls})")).unwrap_or_default();
        format!("{function} {}{calls}: {} x{}", ran.names.resolve(at.node), at.error.category, at.count)
    });
    said.collect()
}

#[test]
fn a_run_says_each_error_that_came_out_of_an_err_output_wired_nowhere() {
    let late = "errors.make(message: \"late\", category: io.timeout)";
    let rows: [(&str, String, &[&str]); 14] = [
        ("a name that nothing reads", format!("e = {late}\nerr = none"), &["f e: io.timeout x1"]),
        ("a second name that nothing reads", format!("e = {late}\ne2 = e\nerr = none"), &["f e: io.timeout x1"]),
        ("`_`", format!("_ = {late}\nerr = none"), &["f @7 (errors.make): io.timeout x1"]),
        ("a call alone", format!("#stop: {late}\nerr = none"), &["f #stop: io.timeout x1"]),
        ("no error", "e = time.wait(1 ms)\nerr = none".to_owned(), &[]),
        (
            "the end of a chain",
            format!("e = {late}\ne1 = time.wait(1 ms, err: e)\ne2 = time.wait(1 ms, err: e1)\nerr = none"),
            &["f e2: io.timeout x1"],
        ),
        (
            "two nodes that pass one error on",
            format!("e = {late}\ne1 = time.wait(1 ms, err: e)\ne2 = time.wait(2 ms, err: e)\nerr = none"),
            &["f e1: io.timeout x1"],
        ),
        (
            "two errors",
            format!("e = {late}\ne1 = errors.make(message: \"closed\", category: visa.closed)\nerr = none"),
            &["f e: io.timeout x1", "f e1: visa.closed x1"],
        ),
        ("the error that the run ends with", format!("e = {late}\ne1 = time.wait(1 ms, err: e)\nerr = e"), &[]),
        (
            "one merged into it",
            format!(
                "a = errors.make(message: \"closed\", category: visa.closed)\ne = {late}\ne1 = time.wait(1 ms, err: e)\nerr = errors.merge(a, e)"
            ),
            &[],
        ),
        ("an order wire is a wire", format!("e = {late}\nerr = time.wait(1 ms, after: e)"), &[]),
        ("cleared on purpose", format!("e = {late}\n_ = errors.clear(e)\nerr = none"), &[]),
        ("handled", format!("e = {late}\nerr = handle e {{\n    _ => yield none\n}}"), &[]),
        (
            "in a loop",
            format!("_ = for i in 0..100 {{\n    e = {late}\n    e1 = time.wait(1 ms, err: e)\n    last i\n}}\nerr = none"),
            &["f e1: io.timeout x100"],
        ),
    ];
    for (what, lines, expected) in rows {
        let ran = ran(&program(&lines), vec![]);
        assert_eq!(lost(&ran), expected, "{what}");
        assert_eq!((ran.end.lost.more, ran.end.held), (0, 0), "{what}");
    }
}

/// An error lost in a function that is called is said there, once for its two calls, and not by its caller, to which nothing gives it. One that
/// the function returns is lost by the call.
#[test]
fn an_error_lost_in_a_function_called_is_said_where_it_was_lost() {
    let main = "labcraft 1\n\nfn f() -> (err: error) {\n    a = g()\n    b = g(after: a)\n    #lost: gives()\n    _ = gives()\n    err = none\n}\n";
    let g = "labcraft 1\n\nuse errors\n\nfn g() -> (err: error) {\n    e = errors.make(message: \"late\", category: io.timeout)\n    err = none\n}\n";
    let gives = "labcraft 1\n\nuse errors\n\nfn gives() -> (err: error) {\n    err = errors.make(message: \"late\", category: io.timeout)\n}\n";
    let files = [("f.lcf", main), ("g.lcf", g), ("gives.lcf", gives)];
    let ran = run_files(&files, vec![], Settings::default(), &Arc::default());
    let mut found = lost(&ran);
    found.sort_unstable();
    assert_eq!(found, ["f #lost: io.timeout x1", "f @7 (gives): io.timeout x1", "g e: io.timeout x2"]);
}

/// Past the bound, an error of another message is counted, not kept; one that a node said already still counts on its line.
#[test]
fn the_errors_lost_that_a_run_keeps_are_bounded() {
    let lines = "_ = for j in 0..2 {\n    _ = for n in 0..1002 {\n        text = string.format(\"no {n}\", n: n)\n        e = errors.make(message: text, category: io.timeout)\n    }\n}\nerr = none";
    let ran = ran(&program(lines).replace("use time", "use string"), vec![]);
    assert_eq!(ran.end.lost.errors.len(), LOST_MAX);
    assert!(ran.end.lost.errors.iter().all(|at| at.count == 2), "each message comes twice");
    assert_eq!(ran.end.lost.more, 4, "two messages past the bound, twice each");
}
