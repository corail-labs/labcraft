//! `node.add` of a function with a variadic parameter (commands.md 9, spec 5.4): two holes, and
//! with `into` the value, then a hole. `makes` checks that one undo takes the node away.

use serde_json::json;

use super::entering::makes;
use super::{ok, session, text};

/// The file whose function takes `a` and gives it back, `body` in place of `out = a`.
fn file(library: &str, ty: &str, body: &str) -> String {
    format!("labcraft 1\n{library}\nfn t(a: {ty}) -> (out: {ty}) {{\n{body}}}\n")
}

#[test]
fn a_variadic_function_is_placed_with_two_holes() {
    for (call, library, node) in [
        ("string.concat", "string", "text"),
        // `array` names the library: the value is numbered (9.2).
        ("array.concat", "array", "array2"),
        ("bytes.concat", "bytes", "data"),
        ("errors.merge", "errors", "err"),
    ] {
        let (after, result) = makes(&file("", "f64", "    out = a\n"), "node.add", json!({ "call": call }));
        let body = format!("    {node} = {call}(?, ?)\n    out = a\n");
        assert_eq!(after, file(&format!("\nuse {library}\n"), "f64", &body), "{call}");
        assert_eq!(result["names"]["node"], node, "{call}");
    }
}

#[test]
fn a_value_enters_the_first_place_of_a_variadic_parameter() {
    for (call, library, ty) in [("string.concat", "string", "string"), ("errors.merge", "errors", "error")] {
        let params = json!({ "call": call, "into": "a -> out" });
        let (after, _) = makes(&file("", ty, "    out = a\n"), "node.add", params);
        let body = format!("    out = {call}(a, ?)\n");
        assert_eq!(after, file(&format!("\nuse {library}\n"), ty, &body), "{call}");
    }
}

/// The rule is about the parameter: a function of the project has it too. The parameter before the
/// variadic one is then given by position (R-11), and keeps its hole when it does not take the value.
#[test]
fn a_parameter_before_the_variadic_one_gets_a_hole() {
    let g = "labcraft 1\n\nfn g(k: f64, v: string...) -> (r: string) {\n    r = \"\"\n}\n";
    for (params, body) in [
        (json!({ "file": "h.lcf", "call": "g" }), "    r = g(?, ?, ?)\n    out = a\n"),
        (json!({ "file": "h.lcf", "call": "g", "into": "a -> out" }), "    out = g(?, a, ?)\n"),
    ] {
        let (mut session, memory) = session();
        memory.put("/p/g.lcf", g);
        memory.put("/p/h.lcf", file("", "string", "    out = a\n"));
        ok(&mut session, "node.add", params);
        assert_eq!(text(&memory, "/p/h.lcf"), file("", "string", body));
    }
}
