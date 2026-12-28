//! The commands of a type through the session (commands.md 6.7, `type.*`; scenario 8 of acceptance-0.8.0.md): steps, undo
//! byte for byte, batches, refusals that write nothing, and `type.uses`. The texts and the uses expected are worked out
//! by hand from the rows of the commands.

use super::*;

const STEP: &str =
    "labcraft 1\n\n/// A test step.\ntype Step = struct {\n    name: string, // as the report shows it\n    low: f64[V],\n    high: f64[V],\n}\n";
const VERDICT: &str = "labcraft 1\n\ntype Verdict = enum { Pass, Fail }\n";
/// Not canonical, and it reads `low` of a `Step` and of a `Limits`: undo must give these bytes back.
const WIDTH: &str = "labcraft 1\n\nuse core\n\nfn width(step: Step, limits: Limits) -> (width: f64[V]) {\n  low = core.add(step.low,   limits.low)\n  width = core.sub(step.high, low)\n}\n";
const JUDGE: &str = "labcraft 1\n\nuse bench\nuse core\n\nfn judge(step: bench.Step, v: f64[V]) -> (verdict: Verdict) {\n    ok = core.ge(v, step.low)\n    verdict = match ok {\n        true => yield Verdict.Pass\n        false => yield Verdict.Fail\n    }\n}\n";

/// Two libraries: `Step`, `Limits` and `width` in `bench`, `Verdict` and `judge` at the root.
fn bench() -> (Session, Arc<Memory>) {
    bench_with(Shipped::default())
}

fn bench_with(shipped: Shipped) -> (Session, Arc<Memory>) {
    let memory = Arc::new(Memory::new());
    memory.put("/p/bench/Step.lct", STEP);
    memory.put("/p/bench/Limits.lct", "labcraft 1\n\ntype Limits = struct { low: f64[V] }\n");
    memory.put("/p/bench/width.lcf", WIDTH);
    memory.put("/p/Verdict.lct", VERDICT);
    memory.put("/p/judge.lcf", JUDGE);
    let ws: Arc<dyn Workspace> = memory.clone();
    let config = Config { shipped, ..config(Vec::new()) };
    (Session::new(ws, config, false).unwrap_or_else(|error| panic!("{error:?}")), memory)
}

const FILES: [&str; 5] = ["bench/Step.lct", "bench/Limits.lct", "bench/width.lcf", "Verdict.lct", "judge.lcf"];

fn all(memory: &Memory) -> Vec<String> {
    FILES.iter().map(|file| text(memory, &format!("/p/{file}"))).collect()
}

fn files_of(result: &Value) -> Vec<&str> {
    result["files"].as_array().into_iter().flatten().filter_map(|file| file["file"].as_str()).collect()
}

#[test]
fn each_command_of_a_type_is_one_step_that_undo_gives_back() {
    let commands = [
        ("type.add_member", json!({ "file": "bench/Step.lct", "name": "route", "type": "string", "position": 1 })),
        ("type.add_member", json!({ "file": "Verdict.lct", "name": "Unknown", "values": ["string"] })),
        ("type.rename_member", json!({ "file": "bench/Step.lct", "member": "low", "name": "least" })),
        ("type.set_member", json!({ "file": "bench/Step.lct", "member": "high", "type": "f64[mV]" })),
        ("type.set_member", json!({ "file": "Verdict.lct", "member": "Fail", "values": ["string"] })),
        ("type.move_member", json!({ "file": "bench/Step.lct", "member": "high", "position": 0 })),
        ("type.remove_member", json!({ "file": "bench/Step.lct", "member": "low" })),
        ("type.set_doc", json!({ "file": "Verdict.lct", "doc": "What the test says." })),
    ];
    let (mut session, memory) = bench();
    let before = all(&memory);
    for (id, params) in commands {
        let result = ok(&mut session, id, params.clone());
        assert!(result["step"].is_u64(), "{id}: {result}");
        let after = all(&memory);
        assert_ne!(after, before, "{id}");
        ok(&mut session, "history.undo", json!({}));
        assert_eq!(all(&memory), before, "{id} {params}");
        ok(&mut session, "history.redo", json!({}));
        assert_eq!(all(&memory), after, "{id} {params}");
        ok(&mut session, "history.undo", json!({}));
    }
}

#[test]
fn a_field_renamed_follows_in_two_libraries_in_one_step_with_no_new_error() {
    let (mut session, memory) = bench();
    assert_eq!(ok(&mut session, "library.check", json!({}))["summary"]["errors"], 0);
    let result = ok(&mut session, "type.rename_member", json!({ "file": "bench/Step.lct", "member": "low", "name": "least" }));
    assert_eq!((result["step"].clone(), result["names"].clone()), (json!(1), json!({ "member": "least" })));
    assert_eq!(result["summary"]["errors"], 0, "{result}");
    let mut files = files_of(&result);
    files.sort_unstable();
    assert_eq!(files, ["bench/Step.lct", "bench/width.lcf", "judge.lcf"]);
    assert_eq!(text(&memory, "/p/bench/Step.lct"), STEP.replace("low:", "least:"));
    // In canonical form (spec 5.2), `limits.low` left as it is.
    let width = "labcraft 1\n\nuse core\n\nfn width(step: Step, limits: Limits) -> (width: f64[V]) {\n    low = core.add(step.least, limits.low)\n    width = core.sub(step.high, low)\n}\n";
    assert_eq!(text(&memory, "/p/bench/width.lcf"), width);
    assert_eq!(text(&memory, "/p/judge.lcf"), JUDGE.replace("step.low", "step.least"));
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/bench/width.lcf"), WIDTH);
}

/// Scenario 8, point 3: done at once, the uses that are now unknown counted, and put back.
#[test]
fn a_field_removed_leaves_its_uses_and_the_summary_counts_them() {
    let (mut session, memory) = bench();
    let result = ok(&mut session, "type.remove_member", json!({ "file": "bench/Step.lct", "member": "low" }));
    assert_eq!(text(&memory, "/p/judge.lcf"), JUDGE);
    // `step.low` of `width` and that of `judge`: two unknown fields (`LC2006`), and nothing else.
    let codes: Vec<&str> = result["diagnostics"].as_array().into_iter().flatten().filter_map(|found| found["code"].as_str()).collect();
    assert_eq!(codes, ["LC2006", "LC2006"], "{result}");
    assert_eq!(result["summary"]["errors"], 2);
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(ok(&mut session, "library.check", json!({}))["summary"]["errors"], 0);
}

#[test]
fn an_alias_changes_and_a_batch_of_a_type_is_one_step() {
    let (mut session, memory) = bench();
    memory.put("/p/Volts.lct", "labcraft 1\n\ntype Volts = f64[V]\n");
    ok(&mut session, "type.set_alias", json!({ "file": "Volts.lct", "type": "[bench.Step]" }));
    assert_eq!(text(&memory, "/p/Volts.lct"), "labcraft 1\n\nuse bench\n\ntype Volts = [bench.Step]\n");
    let before = all(&memory);
    // The second rename follows the first through the texts of the batch, and the third finds what the first wrote.
    let commands = json!([
        { "id": "type.add_member", "params": { "file": "bench/Step.lct", "name": "mid", "type": "f64[V]" } },
        { "id": "type.rename_member", "params": { "file": "bench/Step.lct", "member": "low", "name": "least" } },
        { "id": "type.rename_member", "params": { "file": "bench/Step.lct", "member": "high", "name": "low" } },
        { "id": "type.rename_member", "params": { "file": "bench/Step.lct", "member": "least", "name": "floor" } },
    ]);
    let result = ok(&mut session, "commands.batch", json!({ "commands": commands }));
    assert_eq!(result["step"], 2, "{result}");
    let width = "labcraft 1\n\nuse core\n\nfn width(step: Step, limits: Limits) -> (width: f64[V]) {\n    low = core.add(step.floor, limits.low)\n    width = core.sub(step.low, low)\n}\n";
    assert_eq!(text(&memory, "/p/bench/width.lcf"), width);
    assert_eq!(text(&memory, "/p/judge.lcf"), JUDGE.replace("step.low", "step.floor"));
    assert_eq!(
        text(&memory, "/p/bench/Step.lct"),
        STEP.replace("low:", "floor:").replace("high:", "low:").replace("\n}\n", "\n    mid: f64[V],\n}\n")
    );
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(all(&memory), before);
}

#[test]
fn a_refused_command_of_a_type_writes_nothing() {
    let (mut session, memory) = bench();
    let step = |rest: Value| {
        let mut params = json!({ "file": "bench/Step.lct" });
        for (key, value) in rest.as_object().unwrap() {
            params[key] = value.clone();
        }
        params
    };
    let before = all(&memory);
    for (id, params, code, parameter) in [
        ("type.add_member", step(json!({ "name": "low", "type": "bool" })), "name.taken", Some("name")),
        ("type.add_member", step(json!({ "name": "for", "type": "bool" })), "name.invalid", Some("name")),
        ("type.add_member", step(json!({ "name": "x" })), "params.missing", Some("type")),
        ("type.add_member", step(json!({ "name": "x", "type": "f64[" })), "params.invalid", Some("type")),
        ("type.add_member", step(json!({ "name": "x", "type": "bool", "position": 4 })), "params.invalid", Some("position")),
        ("type.add_member", step(json!({ "name": "x", "values": "bool" })), "params.invalid", Some("values")),
        ("type.rename_member", step(json!({ "member": "low", "name": "high" })), "name.taken", Some("name")),
        ("type.rename_member", step(json!({ "member": "lwo", "name": "x" })), "edit.unknown", Some("member")),
        ("type.set_member", step(json!({ "member": "low" })), "params.missing", Some("type")),
        ("type.set_member", step(json!({ "member": "nothing", "type": "bool" })), "edit.unknown", Some("member")),
        ("type.move_member", step(json!({ "member": "low", "position": 3 })), "params.invalid", Some("position")),
        ("type.move_member", step(json!({ "member": "low", "position": -1 })), "params.invalid", Some("position")),
        ("type.remove_member", step(json!({ "member": "nothing" })), "edit.unknown", Some("member")),
        ("type.set_alias", step(json!({ "type": "bool" })), "params.invalid", Some("file")),
        ("type.set_doc", step(json!({ "doc": "a\u{0}b" })), "params.invalid", Some("doc")),
        ("type.set_doc", json!({ "file": "judge.lcf", "doc": "x" }), "path.invalid", Some("file")),
        ("type.uses", json!({ "file": "judge.lcf" }), "path.invalid", Some("file")),
        ("type.remove_member", json!({ "file": "none.lct", "member": "x" }), "path.not_found", Some("file")),
        ("type.remove_member", json!({ "file": "<labcraft>/visa/Session.lct", "member": "x" }), "path.outside_project", Some("file")),
        ("type.set_doc", step(json!({ "doc": "x", "expected_revision": { "bench/Step.lct": sha("old") } })), "file.stale", Some("expected_revision")),
        ("type.uses", step(json!({ "member": "lwo" })), "edit.unknown", Some("member")),
    ] {
        let error = refused(&mut session, &Author::User, id, params.clone());
        assert_eq!((error.code, error.parameter.as_deref()), (code, parameter), "{id} {params}: {}", error.message);
    }
    memory.put("/p/Bad.lct", "labcraft 1\n\ntype Bad = struct {\n");
    for (id, params) in [
        ("type.add_member", json!({ "file": "Bad.lct", "name": "x", "type": "bool" })),
        ("type.rename_member", json!({ "file": "Bad.lct", "member": "x", "name": "y" })),
        ("type.set_doc", json!({ "file": "Bad.lct", "doc": "x" })),
        ("type.uses", json!({ "file": "Bad.lct" })),
    ] {
        assert_eq!(refused(&mut session, &Author::User, id, params).code, "file.unparsed", "{id}");
    }
    // A function that writes the name and does not parse stops the rename whole.
    memory.put("/p/broken.lcf", "labcraft 1\n\nfn broken(s: bench.Step) -> () {\n    y = core.neg(s.low\n}\n");
    let error = refused(&mut session, &Author::User, "type.rename_member", json!({ "file": "bench/Step.lct", "member": "low", "name": "least" }));
    assert_eq!(error.code, "file.unparsed");
    assert!(error.message.contains("broken.lcf"), "{}", error.message);
    assert_eq!(all(&memory), before);
}

#[test]
fn the_uses_of_a_member_and_of_a_type_name_their_nodes() {
    let (mut session, memory) = bench();
    let before = all(&memory);
    // The lines are counted from 1 in the texts above.
    let found = ok(&mut session, "type.uses", json!({ "file": "bench/Step.lct", "member": "low" }));
    let mut uses = found["uses"].as_array().cloned().unwrap_or_default();
    uses.sort_by_key(|found| found["file"].as_str().map(str::to_owned));
    assert_eq!(
        uses,
        [
            json!({ "function": "bench.width", "file": "bench/width.lcf", "node": "low", "line": 6 }),
            json!({ "function": "judge", "file": "judge.lcf", "node": "ok", "line": 7 }),
        ]
    );
    assert_eq!(found["truncated"], false);
    let found = ok(&mut session, "type.uses", json!({ "file": "Verdict.lct" }));
    assert_eq!(
        found["uses"],
        json!([
            { "function": "judge", "file": "judge.lcf", "terminal": "output verdict", "line": 6 },
            { "function": "judge", "file": "judge.lcf", "node": "verdict", "line": 8 },
        ])
    );
    let found = ok(&mut session, "type.uses", json!({ "file": "bench/Step.lct", "member": "name" }));
    assert_eq!(found, json!({ "uses": [], "unresolved": [], "unread": [], "truncated": false }));
    // It is not a step, and changes nothing.
    assert_eq!(ok(&mut session, "history.list", json!({}))["steps"], json!([]));
    assert_eq!(all(&memory), before);
    // A type that another one names, and one with an error, whose uses nothing tells.
    memory.put("/p/Plan.lct", "labcraft 1\n\nuse bench\n\ntype Plan = struct { steps: [bench.Step], last: Nothing }\n");
    let found = ok(&mut session, "type.uses", json!({ "file": "bench/Step.lct" }));
    assert!(found["uses"].as_array().unwrap().contains(&json!({ "type": "Plan", "file": "Plan.lct", "line": 5 })), "{found}");
    for id in ["type.uses", "type.rename_member"] {
        let mut params = json!({ "file": "Plan.lct", "member": "steps" });
        if id == "type.rename_member" {
            params["name"] = json!("all");
        }
        let error = refused(&mut session, &Author::User, id, params);
        assert_eq!((error.code, error.parameter.as_deref()), ("params.invalid", Some("file")), "{id}");
    }
}

#[test]
fn at_most_200_uses_are_given() {
    let (mut session, memory) = bench();
    let reads = |count: usize| {
        let lines: String = (0..count).map(|index| format!("    v{index} = core.neg(l.low)\n")).collect();
        format!("labcraft 1\n\nuse core\nuse bench\n\nfn many(l: bench.Limits) -> () {{\n{lines}}}\n")
    };
    // `width` reads it once: 199 more make 200, and 200 more are one too many.
    for (count, truncated) in [(199, false), (200, true)] {
        memory.put("/p/many.lcf", reads(count));
        let found = ok(&mut session, "type.uses", json!({ "file": "bench/Limits.lct", "member": "low" }));
        assert_eq!(found["uses"].as_array().map(Vec::len), Some(200), "{count}");
        assert_eq!(found["truncated"], truncated, "{count}");
    }
}

#[test]
fn the_uses_of_a_type_of_a_shipped_library_are_those_of_the_project() {
    let meter = "labcraft 1\n\ntype Range = enum { Low, High }\n";
    let file = crate::ShippedFile { name: "Range.lct", bytes: meter.as_bytes() };
    let library =
        crate::ShippedLibrary { name: "meter", manifest: "name = \"meter\"\nversion = \"0.1.0\"\n", files: vec![file], simulations: Vec::new() };
    let (mut session, memory) = bench_with(Shipped::new(vec![library]));
    let asked = json!({ "file": "<labcraft>/meter/Range.lct", "member": "High" });
    // Nothing imports the library yet.
    assert_eq!(ok(&mut session, "type.uses", asked.clone()), json!({ "uses": [], "unresolved": [], "unread": [], "truncated": false }));
    memory.put("/p/pick.lcf", "labcraft 1\n\nuse meter\n\nfn pick() -> (r: meter.Range) {\n    r = meter.Range.High\n}\n");
    let found = ok(&mut session, "type.uses", asked.clone());
    // `r = meter.Range.High` gives the output a constant, which draws no node (R-4).
    assert_eq!(found["uses"], json!([{ "function": "pick", "file": "pick.lcf", "terminal": "output r", "line": 5 }]));
    let error =
        refused(&mut session, &Author::User, "type.rename_member", json!({ "file": "<labcraft>/meter/Range.lct", "member": "High", "name": "Top" }));
    assert_eq!(error.code, "path.outside_project");
    // A folder of the project takes the name (`docs/cli.md`, 3): its type is the one used.
    memory.put("/p/meter/Range.lct", meter);
    assert_eq!(ok(&mut session, "type.uses", asked)["uses"], json!([]));
    assert_eq!(ok(&mut session, "type.uses", json!({ "file": "meter/Range.lct", "member": "High" }))["uses"], found["uses"]);
}

const PLAIN: &str = "labcraft 1\n\ntype Step = struct { name: string, low: f64, high: f64 }\n";

/// A project of these files alone, at the root.
pub(super) fn project(files: &[(&str, &str)]) -> (Session, Arc<Memory>) {
    let memory = Arc::new(Memory::new());
    for (file, text) in files {
        memory.put(format!("/p/{file}"), *text);
    }
    let ws: Arc<dyn Workspace> = memory.clone();
    (Session::new(ws, config(Vec::new()), false).unwrap_or_else(|error| panic!("{error:?}")), memory)
}

fn rename_low(session: &mut Session) -> Value {
    ok(session, "type.rename_member", json!({ "file": "Step.lct", "member": "low", "name": "least" }))
}

#[test]
fn a_generic_function_that_nothing_calls_follows_a_rename() {
    let generic = "labcraft 1\n\nuse core\n\nfn gen<T>(s: Step, x: T) -> (y: f64, z: T) {\n    made = Step { name: \"a\", low: 1.0, high: s.low }\n    y = core.add(made.low, s.low)\n    z = x\n}\n";
    let (mut session, memory) = project(&[("Step.lct", PLAIN), ("gen.lcf", generic)]);
    let result = rename_low(&mut session);
    // Each `low` of the function is that of a `Step`.
    assert_eq!(text(&memory, "/p/gen.lcf"), generic.replace("low", "least"));
    assert_eq!(result["unresolved"], json!([]));
    assert_eq!(ok(&mut session, "type.uses", json!({ "file": "Step.lct", "member": "least" }))["uses"].as_array().map(Vec::len), Some(2));
}

#[test]
fn what_a_rename_cannot_tell_stays_and_is_listed() {
    let cycle = "labcraft 1\n\nuse core\n\nfn cycle(s: Step) -> (y: f64) {\n    a = core.add(b, s.low)\n    made = Step { name: \"k\", low: a, high: 1.0 }\n    b = core.add(a, made.low)\n    y = made.low\n}\n";
    // Not canonical, so that the rename moves the lines of the file: `lost` is on line 7 before, and on line 8 after.
    let odd =
        "labcraft 1\nuse core\n\nfn odd(s: Step) -> (y: f64) {\n    z = core.neg(s.low)\n    lost = nothing(s)\n    y = core.neg(lost.low)\n}\n";
    let (mut session, memory) = project(&[("Step.lct", PLAIN), ("cycle.lcf", cycle), ("odd.lcf", odd)]);
    let asked = ok(&mut session, "type.uses", json!({ "file": "Step.lct", "member": "low" }));
    assert_eq!(asked["unresolved"], json!([{ "file": "odd.lcf", "line": 7 }]));
    let result = rename_low(&mut session);
    assert_eq!(text(&memory, "/p/cycle.lcf"), cycle.replace("low", "least"));
    let after = text(&memory, "/p/odd.lcf");
    assert!(after.contains("core.neg(s.least)") && after.contains("core.neg(lost.low)"), "{after}");
    let line = after.lines().position(|line| line.contains("lost.low")).unwrap() + 1;
    assert_eq!(result["unresolved"], json!([{ "file": "odd.lcf", "line": line }]), "a line of the file as it is now");
    assert_eq!(result["truncated"], false);
    // In a batch, with the result of its command.
    let commands = json!([{ "id": "type.set_doc", "params": { "file": "Step.lct", "doc": "A step." } }, { "id": "type.rename_member", "params": { "file": "Step.lct", "member": "least", "name": "low" } }]);
    let result = ok(&mut session, "commands.batch", json!({ "commands": commands }));
    assert_eq!(result["commands"][0].get("unresolved"), None);
    assert_eq!(result["commands"][1]["unresolved"], json!([]));
    assert_eq!(text(&memory, "/p/cycle.lcf"), cycle);
}

#[test]
fn at_most_200_unresolved_places_are_given() {
    let lines: String = (0..201).map(|index| format!("    v{index} = core.neg(lost.low)\n")).collect();
    let odd = format!("labcraft 1\n\nuse core\n\nfn odd() -> () {{\n    lost = nothing()\n{lines}}}\n");
    let (mut session, _) = project(&[("Step.lct", PLAIN), ("odd.lcf", &odd)]);
    for result in [ok(&mut session, "type.uses", json!({ "file": "Step.lct", "member": "low" })), rename_low(&mut session)] {
        assert_eq!(result["unresolved"].as_array().map(Vec::len), Some(200));
        assert_eq!(result["truncated"], true);
    }
}

#[test]
fn the_files_that_do_not_read_are_listed_beside_the_uses() {
    let (mut session, memory) =
        project(&[("Step.lct", PLAIN), ("broken.lcf", "labcraft 1\n\nfn broken(s: Step) -> () {\n"), ("Half.lct", "labcraft 1\n")]);
    memory.put("/p/latin.lcf", b"labcraft 1\n\n// caf\xe9\n".to_vec());
    let found = ok(&mut session, "type.uses", json!({ "file": "Step.lct" }));
    assert_eq!(found["unread"], json!(["Half.lct", "broken.lcf", "latin.lcf"]));
    assert_eq!(found["uses"], json!([]));
}

#[test]
fn only_a_file_that_writes_the_whole_name_stops_a_rename() {
    let (mut session, memory) = project(&[("Step.lct", PLAIN), ("broken.lcf", "labcraft 1\n\nfn broken() -> () {\n    slow = lower(below\n}\n")]);
    // `slow`, `lower` and `below` hold `low`, and are other names. In Latin-1, with a call and no `low`: no use either.
    memory.put("/p/latin.lcf", b"labcraft 1\n\n// caf\xe9 (slow)\n".to_vec());
    rename_low(&mut session);
    assert!(text(&memory, "/p/Step.lct").contains("least: f64"));
    ok(&mut session, "history.undo", json!({}));
    for broken in [b"labcraft 1\n\n// caf\xe9 s.low\n".to_vec(), b"labcraft 1\n\nfn latin(s: Step) -> () {\n    y = s.low\n".to_vec()] {
        memory.put("/p/latin.lcf", broken);
        let error = refused(&mut session, &Author::User, "type.rename_member", json!({ "file": "Step.lct", "member": "low", "name": "least" }));
        assert_eq!(error.code, "file.unparsed");
        assert!(error.message.contains("latin.lcf"), "{}", error.message);
    }
    assert_eq!(text(&memory, "/p/Step.lct"), PLAIN);
}

#[test]
fn a_name_is_the_same_whatever_its_normalization() {
    // `é` in one code point in the type, and as `e` with its accent in the function (R-20).
    let reads = "labcraft 1\n\nfn f(s: Café) -> (y: f64) {\n    y = s.é\n}\n".replace('é', "e\u{301}");
    let (mut session, memory) = project(&[("Café.lct", "labcraft 1\n\ntype Café = struct { é: f64 }\n"), ("f.lcf", &reads)]);
    ok(&mut session, "type.rename", json!({ "file": "Café.lct", "name": "Tea" }));
    ok(&mut session, "type.rename_member", json!({ "file": "Tea.lct", "member": "é", "name": "cup" }));
    assert_eq!(text(&memory, "/p/f.lcf"), "labcraft 1\n\nfn f(s: Tea) -> (y: f64) {\n    y = s.cup\n}\n");
}

#[test]
fn the_refusal_of_a_type_with_an_error_names_the_file_of_the_error() {
    let bad = ("Bad.lct", "labcraft 1\n\ntype Bad = struct { x: Nothing }\n");
    let (mut session, _) = project(&[("Good.lct", "labcraft 1\n\ntype Good = struct { bad: Bad, low: f64 }\n"), bad]);
    for (id, params) in
        [("type.uses", json!({ "file": "Good.lct" })), ("type.rename_member", json!({ "file": "Good.lct", "member": "low", "name": "least" }))]
    {
        let error = refused(&mut session, &Author::User, id, params);
        assert_eq!((error.code, error.parameter.as_deref()), ("params.invalid", Some("file")));
        assert!(error.message.contains("`Good.lct` holds a type that has an error, in `Bad.lct`"), "{id}: {}", error.message);
    }
    let error = refused(&mut session, &Author::User, "type.uses", json!({ "file": "Bad.lct" }));
    assert!(error.message.contains("`Bad.lct` has an error of its own"), "{}", error.message);
}

#[test]
fn the_uses_of_a_type_that_does_not_parse_are_not_an_edit() {
    let (mut session, _) = project(&[("Bad.lct", "labcraft 1\n\ntype Bad = struct {\n")]);
    let error = refused(&mut session, &Author::User, "type.uses", json!({ "file": "Bad.lct" }));
    assert!(error.message.contains("its uses cannot be found") && !error.message.contains("edited"), "{}", error.message);
}

/// In one arm, a labelled node and a second name of its value; in the other, a node of each of these two names, and a line that
/// draws no node.
const NAMED: &str = "labcraft 1\n\nuse core\n\nfn f(s: Step, go: bool) -> (y: f64) {\n    #m: y = match go {\n        true => {\n            #one: x = core.neg(s.low)\n            v = x\n            yield x\n        }\n        false => {\n            k = s.low\n            v = core.neg(s.low)\n            w = core.neg(s.low)\n            x = core.add(s.low, k)\n            yield x\n        }\n    }\n}\n";

#[test]
fn the_uses_name_the_nodes_as_the_drawing_does() {
    let (mut session, _) = project(&[("Step.lct", PLAIN), ("f.lcf", NAMED)]);
    let found = ok(&mut session, "type.uses", json!({ "file": "Step.lct", "member": "low" }));
    // `x` is the name of two nodes, whatever their labels: each is named by its line. So is `v`, the name of a node and of a
    // line that draws none.
    let use_of = |key: &str, name: &str, line: u32| json!({ "function": "f", "file": "f.lcf", key: name, "line": line });
    let expected = [("node", "@8", 8), ("value", "k", 13), ("node", "@14", 14), ("node", "w", 15), ("node", "@16", 16)];
    assert_eq!(found["uses"], json!(expected.map(|(key, name, line)| use_of(key, name, line))));
    let drawing = drawn(&mut session, "f.lcf", NAMED);
    for used in found["uses"].as_array().unwrap() {
        let placed = drawing.placed.iter().find(|placed| json!(placed.line) == used["line"]);
        assert_eq!(placed.map(|placed| json!(placed.name)), used.get("node").cloned(), "{used}");
    }
}

#[test]
fn a_comma_is_no_part_of_a_type() {
    let (mut session, memory) =
        project(&[("Step.lct", PLAIN), ("V.lct", "labcraft 1\n\ntype V = enum { A }\n"), ("W.lct", "labcraft 1\n\ntype W = f64\n")]);
    for (id, params, parameter) in [
        ("type.add_member", json!({ "file": "Step.lct", "name": "x", "type": "f64," }), "type"),
        ("type.set_member", json!({ "file": "Step.lct", "member": "low", "type": "f64 , " }), "type"),
        ("type.add_member", json!({ "file": "V.lct", "name": "B", "values": ["f64,"] }), "values"),
        ("type.set_alias", json!({ "file": "W.lct", "type": "f64," }), "type"),
    ] {
        let error = refused(&mut session, &Author::User, id, params);
        assert_eq!((error.code, error.parameter.as_deref()), ("params.invalid", Some(parameter)), "{id}");
    }
    assert_eq!(text(&memory, "/p/Step.lct"), PLAIN);
}

#[test]
fn a_wire_entry_follows_by_any_name_of_its_wire() {
    // `v2` is another name of the wire of `v` (spec 5.1), and `k` is a `Step` in one arm and an `Other` in the other.
    let arms = "labcraft 1\n\nuse core\n\nfn arms(go: bool, x: f64) -> (y: f64) {\n    v = core.neg(x)\n    v2 = v\n    y = match go {\n        true => {\n            k = Step { name: \"x\", low: v2, high: 1.0 }\n            yield k.low\n        }\n        false => {\n            k = Other { low: 1.0, high: v }\n            yield k.low\n        }\n    }\n}\n\nlayout {\n    wire v -> k.low via (10, 20)\n}\n";
    let other = "labcraft 1\n\ntype Other = struct { low: f64, high: f64 }\n";
    let (mut session, memory) = project(&[("Step.lct", PLAIN), ("Other.lct", other), ("arms.lcf", arms)]);
    let warnings = ok(&mut session, "library.check", json!({}))["summary"]["warnings"].clone();
    let result = rename_low(&mut session);
    let expected = arms.replace("low: v2", "least: v2").replacen("yield k.low", "yield k.least", 1).replace("v -> k.low", "v -> k.least");
    assert_eq!(text(&memory, "/p/arms.lcf"), expected);
    assert_eq!((&result["summary"]["errors"], &result["summary"]["warnings"]), (&json!(0), &warnings), "the entry still names a wire");
}

#[test]
fn an_open_wire_and_the_size_of_a_constant_stay_through_a_rename() {
    // Spec 11 (0.8.0): the open wire starts at the value `low`, which is no field, and `note` is a text enlarged by hand.
    let held = "labcraft 1\n\nuse core\n\nfn held(s: Step) -> (made: Step) {\n    low = core.neg(s.low)\n    note = \"a long text\"\n    made = Step { name: note, low: low, high: s.high }\n}\n\nlayout {\n    node note at (40, 160) size (160, 48)\n    wire low -> ? via (200, 40) at (240, 80)\n    wire low -> made.low via (200, 120)\n}\n";
    let (mut session, memory) = project(&[("Step.lct", PLAIN), ("held.lcf", held)]);
    let formatted = ok(&mut session, "file.format", json!({ "path": "held.lcf" }));
    assert_eq!(text(&memory, "/p/held.lcf"), held, "the text is in canonical form: {formatted}");
    rename_low(&mut session);
    let expected = held.replace("s.low", "s.least").replace("low: low", "least: low").replace("made.low", "made.least");
    assert_eq!(text(&memory, "/p/held.lcf"), expected);
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/held.lcf"), held);
    let uses = ok(&mut session, "type.uses", json!({ "file": "Step.lct", "member": "low" }))["uses"].clone();
    let nodes: Vec<&str> = uses.as_array().unwrap().iter().filter_map(|found| found["node"].as_str()).collect();
    assert_eq!(nodes, ["low", "made"], "a wire that nothing reads is no use");
}
