//! `project.uses` (commands.md 6.2) through the session: what uses a function, a type and an element of a panel, their texts,
//! what is refused, and the limit. Every use expected is counted by hand in the texts below, their lines from 1.

use super::members::project;
use super::*;

const SCALE: &str = "labcraft 1\n\nuse core\n\nfn scale(x: f64) -> (y: f64) {\n    y = core.mul(x, 2.0)\n}\n";
const APPLY: &str = "labcraft 1\n\nuse core\n\nfn apply(f: fn(f64) -> (f64), x: f64) -> (y: f64) {\n    y = core.call(f, x)\n}\n";
/// It calls the `scale` of each library, passes that of `a` by its name, and names it in a comment.
const MAIN: &str = "labcraft 1

use a
use b

fn main(x: f64) -> (y: f64) {
    // a.scale(x)
    one = a.scale(x)
    two = b.scale(one)
    y = apply(a.scale, two)
}
";

fn uses(session: &mut Session, params: Value) -> Value {
    let found = ok(session, "project.uses", params);
    assert_eq!((&found["unread"], &found["truncated"]), (&json!([]), &json!(false)), "{found}");
    found["uses"].clone()
}

#[test]
fn the_uses_of_a_function_are_those_of_its_library_alone() {
    let (mut session, memory) = project(&[("a/scale.lcf", SCALE), ("b/scale.lcf", SCALE), ("apply.lcf", APPLY), ("main.lcf", MAIN)]);
    assert_eq!(
        uses(&mut session, json!({ "function": "a.scale" })),
        json!([
            { "function": "main", "file": "main.lcf", "node": "one", "line": 8, "text": "one = a.scale(x)" },
            { "function": "main", "file": "main.lcf", "node": "y", "line": 10, "text": "y = apply(a.scale, two)" },
        ])
    );
    let of_b = json!([{ "function": "main", "file": "main.lcf", "node": "two", "line": 9, "text": "two = b.scale(one)" }]);
    assert_eq!(uses(&mut session, json!({ "function": "b.scale" })), of_b);
    // It is no step, and what the session holds follows an edit.
    assert_eq!(ok(&mut session, "history.list", json!({}))["steps"], json!([]));
    memory.put("/p/main.lcf", MAIN.replace("b.scale(one)", "a.scale(one)"));
    assert_eq!(uses(&mut session, json!({ "function": "b.scale" })), json!([]));
    assert_eq!(uses(&mut session, json!({ "function": "a.scale" })).as_array().map(Vec::len), Some(3));
    let cut = ok(&mut session, "project.uses", json!({ "function": "a.scale", "limit": 2 }));
    assert_eq!((cut["uses"].as_array().map(Vec::len), &cut["truncated"]), (Some(2), &json!(true)));
}

#[test]
fn a_type_is_used_in_a_signature_and_in_a_field_of_another_type() {
    let verdict = "labcraft 1\n\ntype Verdict = enum { Pass, Fail }\n";
    let report = "labcraft 1\n\nuse bench\n\ntype Report = struct {\n    last: bench.Verdict,\n    count: i64,\n}\n";
    let twin = "labcraft 1\n\nfn twin(v: Verdict) -> (out: Verdict) {\n    out = v\n}\n";
    let judge = "labcraft 1\n\nuse bench\n\nfn judge(last: bench.Verdict) -> (out: bench.Verdict) {\n    out = last\n}\n";
    let (mut session, _) =
        project(&[("bench/Verdict.lct", verdict), ("Verdict.lct", verdict), ("Report.lct", report), ("twin.lcf", twin), ("judge.lcf", judge)]);
    let found = uses(&mut session, json!({ "type": "bench.Verdict" }));
    let text_of = |found: &Value| found["text"].as_str().unwrap_or_default().to_owned();
    let mut said: Vec<(String, u64, String)> = found
        .as_array()
        .into_iter()
        .flatten()
        .map(|found| (found["file"].as_str().unwrap_or_default().to_owned(), found["line"].as_u64().unwrap_or_default(), text_of(found)))
        .collect();
    said.sort();
    // A type that holds it is one use, where that type starts.
    let expected = [("Report.lct", 5, "type Report = struct {"), ("judge.lcf", 5, "last: bench.Verdict"), ("judge.lcf", 5, "out: bench.Verdict")];
    assert_eq!(said, expected.map(|(file, line, text)| (file.to_owned(), line, text.to_owned())));
    // As `type.uses` gives them, without what only a member has.
    let same = ok(&mut session, "type.uses", json!({ "file": "bench/Verdict.lct" }));
    let without: Vec<Value> = found
        .as_array()
        .into_iter()
        .flatten()
        .map(|found| {
            let mut found = found.clone();
            found.as_object_mut().map(|found| found.remove("text"));
            found
        })
        .collect();
    assert_eq!(same["uses"], json!(without));
}

#[test]
fn an_element_is_used_by_the_nodes_that_name_it() {
    let panel = "\npanel {\n    control level: numeric()\n    indicator shown: numeric()\n}\n";
    let main = format!("labcraft 1\n\nuse ui\n\nfn main() -> () {{\n    a = ui.get(level)\n    #out: ui.set(shown, a)\n}}\n{panel}");
    // The `level` of another function is not this one.
    let twin = format!("labcraft 1\n\nuse ui\n\nfn twin() -> (y: f64) {{\n    y = ui.get(level)\n}}\n{panel}");
    let (mut session, _) = project(&[("main.lcf", &main), ("twin.lcf", &twin)]);
    let of_main = |node: &str, line: u32, text: &str| json!([{ "function": "main", "file": "main.lcf", "node": node, "line": line, "text": text }]);
    assert_eq!(uses(&mut session, json!({ "function": "main", "element": "level" })), of_main("a", 6, "a = ui.get(level)"));
    assert_eq!(uses(&mut session, json!({ "function": "main", "element": "shown" })), of_main("#out", 7, "#out: ui.set(shown, a)"));
}

#[test]
fn a_function_of_a_shipped_library_has_the_uses_of_the_project() {
    let file = crate::ShippedFile { name: "scale.lcf", bytes: SCALE.as_bytes() };
    let library =
        crate::ShippedLibrary { name: "meter", manifest: "name = \"meter\"\nversion = \"0.1.0\"\n", files: vec![file], simulations: Vec::new() };
    let memory = Arc::new(Memory::new());
    memory.put("/p/f.lcf", START);
    let ws: Arc<dyn Workspace> = memory.clone();
    let config = Config { shipped: Shipped::new(vec![library]), ..config(Vec::new()) };
    let mut session = Session::new(ws, config, false).unwrap_or_else(|error| panic!("{error:?}"));
    // Nothing imports it yet.
    assert_eq!(uses(&mut session, json!({ "function": "meter.scale" })), json!([]));
    memory.put("/p/read.lcf", "labcraft 1\n\nuse meter\n\nfn read(x: f64) -> (y: f64) {\n    y = meter.scale(x)\n}\n");
    let expected = json!([{ "function": "read", "file": "read.lcf", "node": "y", "line": 6, "text": "y = meter.scale(x)" }]);
    assert_eq!(uses(&mut session, json!({ "function": "meter.scale" })), expected);
}

#[test]
fn a_file_that_does_not_read_is_listed_and_its_function_is_refused() {
    let broken = "labcraft 1\n\nuse a\n\nfn broken(x: f64) -> (y: f64) {\n    y = a.scale(x\n}\n";
    let (mut session, _) =
        project(&[("a/scale.lcf", SCALE), ("b/scale.lcf", SCALE), ("apply.lcf", APPLY), ("main.lcf", MAIN), ("broken.lcf", broken)]);
    let found = ok(&mut session, "project.uses", json!({ "function": "a.scale" }));
    assert_eq!((found["uses"].as_array().map(Vec::len), &found["unread"]), (Some(2), &json!(["broken.lcf"])));
    let error = refused(&mut session, &Author::User, "project.uses", json!({ "function": "broken" }));
    assert_eq!((error.code, error.parameter.as_deref()), ("file.unparsed", Some("function")));
}

#[test]
fn what_names_nothing_is_refused_with_the_nearest_name() {
    let main = "labcraft 1\n\nuse ui\n\nfn main() -> (y: f64) {\n    y = ui.get(level)\n}\n\npanel {\n    control level: numeric()\n}\n";
    let (mut session, _) = project(&[("a/scale.lcf", SCALE), ("main.lcf", main), ("Step.lct", "labcraft 1\n\ntype Step = struct { low: f64 }\n")]);
    for (params, code, parameter, says) in [
        (json!({}), "params.missing", "function", "type"),
        (json!({ "element": "level" }), "params.missing", "function", "front panel"),
        (json!({ "function": "main", "type": "Step" }), "params.invalid", "type", "alone"),
        (json!({ "function": "a.scal" }), "params.invalid", "function", "a.scale"),
        (json!({ "type": "Stp" }), "params.invalid", "type", "Step"),
        (json!({ "function": "main", "element": "levl" }), "params.invalid", "element", "level"),
        (json!({ "function": "core.add", "element": "level" }), "params.invalid", "function", "front panel"),
        (json!({ "function": "main", "limit": 1001 }), "params.invalid", "limit", ""),
        (json!({ "function": "main", "limit": 0 }), "params.invalid", "limit", ""),
    ] {
        let error = refused(&mut session, &Author::User, "project.uses", params.clone());
        assert_eq!((error.code, error.parameter.as_deref()), (code, Some(parameter)), "{params}: {}", error.message);
        assert!(error.message.contains(says), "{params}: {}", error.message);
    }
}

#[test]
fn ten_thousand_calls_stop_at_the_limit() {
    // Ten functions of a thousand calls each.
    let calls: String = (0..1000).map(|index| format!("    v{index} = a.scale(x)\n")).collect();
    let files: Vec<(String, String)> =
        (0..10).map(|index| (format!("f{index}.lcf"), format!("labcraft 1\n\nuse a\n\nfn f{index}(x: f64) -> () {{\n{calls}}}\n"))).collect();
    let mut all: Vec<(&str, &str)> = files.iter().map(|(file, text)| (file.as_str(), text.as_str())).collect();
    all.push(("a/scale.lcf", SCALE));
    let (mut session, _) = project(&all);
    for (params, count) in [(json!({ "function": "a.scale" }), 200), (json!({ "function": "a.scale", "limit": 1000 }), 1000)] {
        let found = ok(&mut session, "project.uses", params);
        assert_eq!((found["uses"].as_array().map(Vec::len), &found["truncated"]), (Some(count), &json!(true)));
        // The first line of a function is 6: its call number `n` is on line `6 + n`.
        let first = &found["uses"][0];
        assert_eq!((&first["function"], &first["line"], &first["text"]), (&json!("f0"), &json!(6), &json!("v0 = a.scale(x)")));
    }
}

/// `docs/cli.md`, section 3: a library of a `--lib-path` takes the name of a shipped one, and its types are used as those of the project.
#[test]
fn a_type_of_a_library_of_a_lib_path_has_the_uses_of_the_project() {
    let session_type = "labcraft 1\n\ntype Session = struct { x: f64 }\n";
    let file = crate::ShippedFile { name: "Session.lct", bytes: session_type.as_bytes() };
    let library =
        crate::ShippedLibrary { name: "meter", manifest: "name = \"meter\"\nversion = \"0.1.0\"\n", files: vec![file], simulations: Vec::new() };
    let memory = Arc::new(Memory::new());
    memory.put("/libs/meter/Session.lct", session_type);
    memory.put("/libs/bench/Step.lct", "labcraft 1\n\ntype Step = struct { low: f64 }\n");
    memory.put("/p/f.lcf", "labcraft 1\n\nuse bench\nuse meter\n\nfn f(a: meter.Session, b: bench.Step) -> () {}\n");
    let ws: Arc<dyn Workspace> = memory.clone();
    let config = Config { shipped: Shipped::new(vec![library]), ..config(vec![PathBuf::from("/libs")]) };
    let mut session = Session::new(ws, config, false).unwrap_or_else(|error| panic!("{error:?}"));
    for (ty, input, text) in [("meter.Session", "input a", "a: meter.Session"), ("bench.Step", "input b", "b: bench.Step")] {
        let expected = json!([{ "function": "f", "file": "f.lcf", "terminal": input, "line": 6, "text": text }]);
        assert_eq!(uses(&mut session, json!({ "type": ty })), expected);
    }
    let error = refused(&mut session, &Author::User, "project.uses", json!({ "type": "bench.Stp" }));
    assert_eq!((error.code, error.parameter.as_deref()), ("params.invalid", Some("type")));
}
