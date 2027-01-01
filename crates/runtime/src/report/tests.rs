//! The report and the trace of small programs, run through `check`, `ir` and the scheduler. Every expected text is worked out
//! by hand from the program and section 5 of `docs/commands.md`, which says how each value is written.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::borrow::Cow;

use labcraft_check::{Checked, Content, Found, Libraries, LibrarySource, Origin, SourceFile, check_for_run};
use labcraft_ir::{Program, lower_for_run};
use labcraft_trace::{Header, WriteLimits};
use labcraft_types::{Interner, Limits};

use super::{RESULT_MAX, ReportOf, Whole, refused, report};
use crate::convert::Env;
use crate::native::Context;
use crate::run::{Control, Run, RunEnd, Settings, Unobserved, run};
use crate::trace::TraceObserver;
use crate::value::Value;

struct Nothing;

impl Libraries for Nothing {
    fn find(&self, _: &str, _: Origin) -> Found {
        Found::NotFound
    }
}

struct Still;

impl Control for Still {
    fn real_ns(&mut self) -> u64 {
        0
    }
}

fn checked(files: &[(&str, &str)], names: &mut Interner) -> (Checked, Program) {
    let mut root = LibrarySource::new(String::new(), String::new(), Origin::Project);
    for (shown, text) in files {
        root.files.push(SourceFile { shown: (*shown).to_owned(), content: Content::Bytes(Cow::Owned(text.as_bytes().to_vec())) });
    }
    let checked = check_for_run(root, &Nothing, names, &Limits::default());
    assert_eq!(checked.report.errors(), 0, "{:?}", checked.report.diagnostics());
    let start = checked.files.iter().position(|file| file.shown == files[0].0).unwrap();
    let program = lower_for_run(&checked, start, names).unwrap();
    (checked, program)
}

fn report_of(end: &RunEnd, checked: &Checked, program: &Program, names: &Interner) -> String {
    let of = ReportOf {
        run: "r1",
        program,
        names,
        files: &checked.files,
        natives: &[],
        real_ms: 0,
        real_time: false,
        check: &Whole("{}"),
        trace: None,
        limit: RESULT_MAX,
    };
    report(end, &of)
}

/// The run of a program with these inputs, and its trace.
fn traced(checked: &Checked, program: &Program, names: &Interner, inputs: Vec<Value>) -> (RunEnd, String) {
    let env = Env { program, names };
    let header = Header { run: "r1", function: "f", mode: "deterministic", files: &[("f.lcf", "0")], libraries: &[] };
    let mut observer = TraceObserver::new(Vec::new(), &header, env, &checked.files, WriteLimits::default());
    let given = Run { program, names, files: &checked.files, natives: &[], inputs, settings: Settings::default(), context: Context::default() };
    let end = run(given, &mut Still, &mut observer);
    let text = String::from_utf8(observer.finish(&end).sink).unwrap();
    (end, text)
}

/// The JSON between `"outputs":` and the field after it.
fn outputs(report: &str) -> &str {
    let (_, rest) = report.split_once("\"outputs\":").unwrap();
    let (outputs, _) = rest.split_once("],\"").unwrap();
    // The `]` that `split_once` took ends the outputs.
    rest.get(..outputs.len() + 1).unwrap()
}

/// The three lines of the program of #1216, then a unit inside a type: two spellings of one unit in a declared struct, an alias, an array.
/// What the body makes, `made`, has a unit that no type writes.
#[test]
fn the_inputs_and_the_outputs_show_their_units_as_their_type_writes_them() {
    let files = [
        (
            "f.lcf",
            "labcraft 1\n\nuse core\n\nfn f(bridge: f64[mV/V], ramp: f64[mV/s], energy: f64[kW*h], cell: Cell, all: [Strain]) -> (bridge_out: f64[mV/V], ramp_out: f64[mV/s], energy_out: f64[kW*h], cell_out: Cell, all_out: [Strain], thrice: f64[mV/s]) {\n    \
             bridge_out = bridge\n    ramp_out = ramp\n    energy_out = energy\n    cell_out = cell\n    all_out = all\n    made = core.add(ramp, ramp)\n    thrice = core.add(made, ramp)\n}\n",
        ),
        ("Cell.lct", "labcraft 1\n\ntype Cell = struct {\n    ratio: f64[mV/V],\n    slope: f64[mm/m],\n}\n"),
        ("Strain.lct", "labcraft 1\n\ntype Strain = f64[mV/V]\n"),
    ];
    let mut names = Interner::new();
    let (checked, program) = checked(&files, &mut names);
    let cell = Value::Struct(std::sync::Arc::from([Value::F64(1.0), Value::F64(4.0)]));
    let all = Value::Array(std::sync::Arc::new(crate::value::Items::new(vec![Value::F64(6.0)])));
    let inputs = vec![Value::F64(2.0), Value::F64(5.0), Value::F64(3.0), cell, all];
    let (end, trace) = traced(&checked, &program, &names, inputs);
    let report = report_of(&end, &checked, &program, &names);
    let wanted = [
        r#"{"name":"bridge_out","type":"f64[mV/V]","value":"2.0 mV/V"}"#,
        r#"{"name":"ramp_out","type":"f64[mV/s]","value":"5.0 mV/s"}"#,
        r#"{"name":"energy_out","type":"f64[kW*h]","value":"3.0 kW*h"}"#,
        r#"{"name":"cell_out","type":"Cell","value":{"ratio":"1.0 mV/V","slope":"4.0 mm/m"}}"#,
        r#"{"name":"all_out","type":"[f64[mV/V]]","value":["6.0 mV/V"]}"#,
        r#"{"name":"thrice","type":"f64[mV/s]","value":"15.0 mV/s"}"#,
    ];
    assert_eq!(outputs(&report), format!("[{}]", wanted.join(",")));
    assert!(trace.contains(r#""made":"10.0 m^2*g/s^4/A""#), "{trace}");
    for shown in [r#""5.0 mV/s""#, r#""f64[mV/s]""#, r#""thrice":"15.0 mV/s""#] {
        assert!(trace.contains(shown), "{shown} in {trace}");
    }
}

/// A name of a body inside that is also the name of an output is another value, with the unit by its name (spec 3.3); the frame then binds
/// that name with two types, so each event says its own (commands.md 8).
#[test]
fn a_name_inside_a_loop_is_not_the_output_of_its_name() {
    let text = "labcraft 1\n\nuse core\n\nfn f(vs: [f64[mV/V]]) -> (y: f64[mV/V]) {\n    _, y = for v in vs, carry acc = 0.0 mm/m {\n        y = core.add(v, acc)\n        next acc = y\n        last y\n    }\n}\n";
    let mut names = Interner::new();
    let (checked, program) = checked(&[("f.lcf", text)], &mut names);
    let vs = Value::Array(std::sync::Arc::new(crate::value::Items::new(vec![Value::F64(1.0), Value::F64(2.0)])));
    let (_, trace) = traced(&checked, &program, &names, vec![vs]);
    for (shown, times) in [
        (r#""y":"1.0 mm/m""#, 1),
        (r#""y":"3.0 mm/m""#, 1),
        (r#""y":"3.0 mV/V""#, 1),
        (r#""y":"1.0 mV/V""#, 0),
        (r#""y":"f64[mm/m]""#, 2),
        (r#""y":"f64[mV/V]""#, 1),
    ] {
        assert_eq!(trace.matches(shown).count(), times, "{shown} in {trace}");
    }
}

#[test]
fn a_report_writes_each_value_against_its_type() {
    let files = [
        (
            "f.lcf",
            "labcraft 1\n\nuse array\n\nfn f(x: f64[V]) -> (pair: Pair, r: Reading, many: [i32], d: duration, err: error) {\n    \
             pair = Pair { low: x, name: \"t\" }\n    r = Reading.Value(x)\n    many, err = array.repeat(7, 70)\n    d = 100 ms\n}\n",
        ),
        ("Pair.lct", "labcraft 1\n\ntype Pair = struct {\n    low: f64[V],\n    name: string,\n}\n"),
        ("Reading.lct", "labcraft 1\n\ntype Reading = enum { Value(f64[V]), Missing }\n"),
    ];
    let mut names = Interner::new();
    let (checked, program) = checked(&files, &mut names);
    let given = Run {
        program: &program,
        names: &names,
        files: &checked.files,
        natives: &[],
        inputs: vec![Value::F64(1.5)],
        settings: Settings::default(),
        context: Context::default(),
    };
    let end = run(given, &mut Still, &mut Unobserved);
    let text = report_of(&end, &checked, &program, &names);
    // By hand, from commands.md 5: a struct is an object of its fields in declared order, a number with a unit a string in
    // that unit; a variant with values an object of one key; an array of 70 elements, past 64, its length and its first 16;
    // a duration in seconds; `none` is null.
    let head = ["7"; 16].join(",");
    assert_eq!(
        outputs(&text),
        format!(
            "[{{\"name\":\"pair\",\"type\":\"Pair\",\"value\":{{\"low\":\"1.5 V\",\"name\":\"t\"}}}},\
             {{\"name\":\"r\",\"type\":\"Reading\",\"value\":{{\"Reading.Value\":[\"1.5 V\"]}}}},\
             {{\"name\":\"many\",\"type\":\"[i32]\",\"value\":{{\"$len\":70,\"$head\":[{head}]}}}},\
             {{\"name\":\"d\",\"type\":\"duration\",\"value\":\"0.1 s\"}},\
             {{\"name\":\"err\",\"type\":\"error\",\"value\":null}}]"
        )
    );
    assert!(text.starts_with(r#"{"schema":"labcraft-run/1","status":"ok","run":"r1","function":"f","mode":"deterministic","#), "{text}");
    assert!(text.contains(r#""clock":{"simulated_ms":0.0,"real_ms":0},"resources":{"opened":0,"open":[],"leaked":[]}"#), "{text}");
    assert!(text.ends_with(r#","check":{}}"#), "{text}");
}

/// commands.md 7: the `callers` of a resource still open are written as those of the origin of an error, and a list of 70,
/// past 64, keeps its length and its first 16, as section 5 cuts an array. The resource is given to the end by hand: the
/// program opens none.
#[test]
fn the_callers_of_a_resource_left_open_are_cut_as_a_list() {
    use std::sync::Arc;

    use crate::native::HandleInfo;
    use crate::run::Resource;
    use crate::value::{Handle, Place};

    let files = [("f.lcf", "labcraft 1\n\nfn f() -> (x: i32) {\n    x = 1\n}\n")];
    let mut names = Interner::new();
    let (checked, program) = checked(&files, &mut names);
    let given = Run {
        program: &program,
        names: &names,
        files: &checked.files,
        natives: &[],
        inputs: vec![],
        settings: Settings::default(),
        context: Context::default(),
    };
    let mut end = run(given, &mut Still, &mut Unobserved);
    let place = |line: u64| Place { function: Arc::from("g"), node: Arc::from("c"), file: Arc::from("g.lcf"), line };
    let resource = |callers: Vec<Place>, callers_len: usize| Resource {
        handle: Handle { library: 0, number: 1 },
        info: Some(HandleInfo { kind: "port", designates: "COM3".to_owned(), open: true }),
        function: labcraft_ir::FunctionId(0),
        node: None,
        origin: None,
        callers: callers.into(),
        callers_len,
        released: false,
        leaked: false,
    };
    // A run keeps only the callers that show: the first 16 of 70.
    end.resources = vec![resource(vec![place(4), place(9)], 2), resource((1..=16).map(place).collect(), 70)];
    let text = report_of(&end, &checked, &program, &names);
    let caller = |line: u64| format!("{{\"function\":\"g\",\"node\":\"c\",\"file\":\"g.lcf\",\"line\":{line}}}");
    let two = format!("\"callers\":[{},{}]}}", caller(4), caller(9));
    let head: Vec<String> = (1..=16).map(caller).collect();
    let cut = format!("\"callers\":{{\"$len\":70,\"$head\":[{}]}}}}", head.join(","));
    assert!(text.contains(&two), "{text}");
    assert!(text.contains(&cut), "{text}");
    assert!(!text.contains(r#""leaked":[],"truncated":true"#), "{text}");

    // 1,000 resources, each with 64 callers of 700 bytes or so: about 45 MB of callers, which share 256 KiB (`CALLERS_MAX`).
    // Past it, a list is the mark of a cut, and `resources` says `truncated`; the report stays far below its bound.
    let long = |line: u64| Place { function: Arc::from("f".repeat(200)), node: Arc::from("n".repeat(500)), file: Arc::from("g.lcf"), line };
    end.resources = (0..1000).map(|_| resource((1..=64).map(long).collect(), 64)).collect();
    let text = report_of(&end, &checked, &program, &names);
    assert!(text.contains(r#""leaked":[],"truncated":true}"#), "{}", text.get(..2000).unwrap());
    assert!(text.contains(r#""callers":{"$cut":true}}"#));
    assert!(text.len() < 2 << 20, "{}", text.len());
}

/// commands.md 2: a report stays within its bound however many outputs the function has, and says it was cut; the status
/// and the clock, which are never cut, are still there. Each of the 200 outputs holds 64 strings of 1,000 tabs, which JSON
/// writes as 2,000 bytes each: about 128 KiB per value, cut to 64 KiB, so about 13 MB without the bound of 1 MiB given.
#[test]
fn a_report_stays_within_its_bound() {
    let count = 200;
    let outputs: Vec<String> = (0..count).map(|index| format!("o{index}: [string]")).collect();
    let body: Vec<String> = (0..count).map(|index| format!("    o{index} = a\n")).collect();
    let source = format!(
        "labcraft 1\n\nuse array\n\nfn f(s: string) -> ({}, err: error) {{\n    a, err = array.repeat(s, 64)\n{}}}\n",
        outputs.join(", "),
        body.concat()
    );
    let files = [("f.lcf", source.as_str())];
    let mut names = Interner::new();
    let (checked, program) = checked(&files, &mut names);
    let inputs = vec![Value::string("\t".repeat(1000))];
    let given = Run {
        program: &program,
        names: &names,
        files: &checked.files,
        natives: &[],
        inputs,
        settings: Settings::default(),
        context: Context::default(),
    };
    let end = run(given, &mut Still, &mut Unobserved);
    let limit = 1 << 20;
    let of = ReportOf {
        run: "r1",
        program: &program,
        names: &names,
        files: &checked.files,
        natives: &[],
        real_ms: 0,
        real_time: false,
        check: &Whole("{}"),
        trace: None,
        limit,
    };
    let text = report(&end, &of);
    assert!(text.len() <= limit, "{} bytes", text.len());
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!((json["status"].as_str(), json["truncated"].as_bool()), (Some("ok"), Some(true)));
    assert_eq!(json["outputs"].as_array().unwrap().len(), count + 1, "every output is named, its value cut");
    assert!(json["outputs"][count - 1]["value"].to_string().contains("\"$cut\":true"), "{}", json["outputs"][count - 1]);
    assert_eq!(json["clock"]["simulated_ms"], 0.0);
    assert_eq!(json["outputs"][count]["value"], serde_json::Value::Null, "the `none` of `err` is short: never cut");
}

/// commands.md 2: the list of outputs itself stays within the bound: past what fits, the outputs are counted in
/// `outputs_more`. 3,000 outputs `oN: i8` take about 40 bytes each without their value, 120 KB, past a bound of 64 KiB.
#[test]
fn a_report_of_many_outputs_counts_those_that_do_not_fit() {
    let count = 3000;
    let outputs: Vec<String> = (0..count).map(|index| format!("o{index}: i8")).collect();
    let body: Vec<String> = (0..count).map(|index| format!("    o{index} = x\n")).collect();
    let source = format!("labcraft 1\n\nfn f(x: i8) -> ({}) {{\n{}}}\n", outputs.join(", "), body.concat());
    let mut names = Interner::new();
    let (checked, program) = checked(&[("f.lcf", source.as_str())], &mut names);
    let given = Run {
        program: &program,
        names: &names,
        files: &checked.files,
        natives: &[],
        inputs: vec![Value::I8(0)],
        settings: Settings::default(),
        context: Context::default(),
    };
    let end = run(given, &mut Still, &mut Unobserved);
    let limit = 64 << 10;
    let of = ReportOf {
        run: "r1",
        program: &program,
        names: &names,
        files: &checked.files,
        natives: &[],
        real_ms: 0,
        real_time: false,
        check: &Whole("{}"),
        trace: None,
        limit,
    };
    let text = report(&end, &of);
    assert!(text.len() <= limit, "{} bytes", text.len());
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    let shown = json["outputs"].as_array().unwrap().len();
    assert!(shown > 0 && shown < count, "{shown}");
    assert_eq!(json["outputs_more"].as_u64(), Some((count - shown) as u64));
    assert_eq!(json["truncated"].as_bool(), Some(true));
    // A short value is written whole, never replaced by the mark of a cut: each shown output is 0.
    assert!(json["outputs"].as_array().unwrap().iter().all(|output| output["value"] == 0), "{text}");
}

/// commands.md 7: `error` is the error of the output `err`, and only when the status is `error`.
#[test]
fn the_error_of_a_report_is_that_of_err() {
    let source = "labcraft 1\n\nuse errors\n\nfn f(first: error, second: error) -> (one: error, err: error) {\n    one = errors.merge(first)\n    \
                  err = errors.merge(second)\n}\n";
    let mut names = Interner::new();
    let (checked, program) = checked(&[("f.lcf", source)], &mut names);
    let error = |category: &str| {
        Value::Error(Some(std::sync::Arc::new(crate::value::ErrorData {
            category: category.into(),
            code: 1,
            message: "m".into(),
            origin: None,
            others: std::sync::Arc::default(),
        })))
    };
    for (second, status, field) in [(error("visa.closed"), "error", Some("visa.closed")), (Value::Error(None), "ok", None)] {
        let inputs = vec![error("io.timeout"), second];
        let given = Run {
            program: &program,
            names: &names,
            files: &checked.files,
            natives: &[],
            inputs,
            settings: Settings::default(),
            context: Context::default(),
        };
        let end = run(given, &mut Still, &mut Unobserved);
        let json: serde_json::Value = serde_json::from_str(&report_of(&end, &checked, &program, &names)).unwrap();
        assert_eq!(json["status"].as_str(), Some(status));
        assert_eq!(json.get("error").map(|error| error["category"].as_str().unwrap()), field);
    }
}

/// commands.md 7: `timings` gives the functions and the nodes with their times, in the order of the run's, and counts those past 1,000. The
/// line and the columns are counted by hand in the source, the times are given here.
#[test]
fn the_times_of_a_run_are_given_with_their_nodes_within_their_bound() {
    let source = "labcraft 1\n\nuse core\n\nfn f(x: f64) -> (y: f64) {\n    y = core.add(x, 1.0)\n}\n";
    let mut names = Interner::new();
    let (checked, program) = checked(&[("f.lcf", source)], &mut names);
    let given = |timings| Run {
        program: &program,
        names: &names,
        files: &checked.files,
        natives: &[],
        inputs: vec![Value::F64(1.0)],
        settings: Settings { timings, ..Settings::default() },
        context: Context::default(),
    };
    let without = report_of(&run(given(false), &mut Still, &mut Unobserved), &checked, &program, &names);
    assert!(!without.contains("timings"), "{without}");
    let mut end = run(given(true), &mut Still, &mut Unobserved);
    let times = end.timings.as_mut().unwrap();
    times.functions[0].spent = crate::run::Spent { total: 2_500_000, own: 1_500_000, waited: 7 };
    times.nodes[0].spent = times.functions[0].spent;
    let node = times.nodes[0].clone();
    let json: serde_json::Value = serde_json::from_str(&report_of(&end, &checked, &program, &names)).unwrap();
    assert_eq!(
        json["timings"],
        serde_json::json!({
            "nodes_run": 1,
            "own_ms": 1.5,
            "functions": [{ "function": "f", "calls": 1, "total_ms": 2.5, "own_ms": 1.5 }],
            "nodes": [{
                "function": "f", "node": "y", "file": "f.lcf",
                "span": { "start": { "line": 6, "column": 5 }, "end": { "line": 6, "column": 25 } },
                "runs": 1, "total_ms": 2.5, "own_ms": 1.5
            }]
        })
    );
    end.timings.as_mut().unwrap().nodes = vec![node; super::TIMINGS_MAX + 2];
    let json: serde_json::Value = serde_json::from_str(&report_of(&end, &checked, &program, &names)).unwrap();
    assert_eq!(json["timings"]["nodes"].as_array().unwrap().len(), super::TIMINGS_MAX);
    assert_eq!((&json["timings"]["nodes_more"], json["timings"].get("functions_more")), (&2.into(), None));
}

/// commands.md 7: `lost_errors` gives the node that lost an error, where it is, how many times and the error, as section 5 writes one. What the
/// report has no room for is counted. Lines and columns counted by hand in the source.
#[test]
fn the_errors_lost_are_given_with_their_node_within_the_bound_of_the_report() {
    let source = "labcraft 1\n\nuse errors\n\nfn f() -> (n: i32) {\n    n = for i in 0..3 {\n        e = errors.make(code: 7, message: \"late\", category: io.timeout)\n        \
                  last i\n    }\n}\n";
    let mut names = Interner::new();
    let (checked, program) = checked(&[("f.lcf", source)], &mut names);
    let given = Run {
        program: &program,
        names: &names,
        files: &checked.files,
        natives: &[],
        inputs: vec![],
        settings: Settings::default(),
        context: Context::default(),
    };
    let end = run(given, &mut Still, &mut Unobserved);
    let text = report_of(&end, &checked, &program, &names);
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json["status"], "ok");
    assert_eq!(
        json["lost_errors"],
        serde_json::json!([{
            "function": "f", "node": "e", "file": "f.lcf",
            "span": { "start": { "line": 7, "column": 9 }, "end": { "line": 7, "column": 72 } },
            "count": 3,
            "error": {
                "category": "io.timeout", "code": 7, "message": "late",
                "origin": { "function": "f", "node": "e", "file": "f.lcf", "line": 7, "callers": [] },
                "others": []
            }
        }])
    );
    assert!(json.get("lost_errors_more").is_none() && json.get("truncated").is_none(), "{text}");
    let limited = |limit: usize| {
        let of = ReportOf {
            run: "r1",
            program: &program,
            names: &names,
            files: &checked.files,
            natives: &[],
            real_ms: 0,
            real_time: false,
            check: &Whole("{}"),
            trace: None,
            limit,
        };
        let text = report(&end, &of);
        assert!(text.len() <= limit, "{} bytes, past {limit}", text.len());
        serde_json::from_str::<serde_json::Value>(&text).unwrap()
    };
    let cut = limited(text.len() - 60);
    assert_eq!((&cut["lost_errors"], &cut["lost_errors_more"], &cut["truncated"]), (&serde_json::json!([]), &3.into(), &true.into()), "{cut}");
}

#[test]
fn a_refused_report_gives_no_outputs_and_its_check() {
    let text = refused("r1", "f", 3, false, r#"{"summary":{"errors":1},"diagnostics":[]}"#);
    assert_eq!(
        text,
        r#"{"schema":"labcraft-run/1","status":"refused","run":"r1","function":"f","mode":"deterministic","outputs":[],"clock":{"simulated_ms":0.0,"real_ms":3},"resources":{"opened":0,"open":[],"leaked":[]},"check":{"summary":{"errors":1},"diagnostics":[]}}"#
    );
}

/// A loop of two iterations: its nodes give their iteration, the loop node its outputs once it ends, and the frame the type
/// of each value its body binds, the carry `next.i` included.
#[test]
fn the_trace_gives_the_iteration_of_each_node_in_a_loop() {
    let files = [(
        "g.lcf",
        "labcraft 1\n\nuse core\n\nfn g() -> (n: f64) {\n    n = loop carry i = 0.0 {\n        next i = core.add(i, 1.0)\n        \
         done = core.ge(i, 1.0)\n        until done\n    }\n}\n",
    )];
    let mut names = Interner::new();
    let (checked, program) = checked(&files, &mut names);
    let env = Env { program: &program, names: &names };
    let header = Header { run: "r1", function: "g", mode: "deterministic", files: &[("g.lcf", "0")], libraries: &[] };
    let mut observer = TraceObserver::new(Vec::new(), &header, env, &checked.files, WriteLimits::default());
    let given = Run {
        program: &program,
        names: &names,
        files: &checked.files,
        natives: &[],
        inputs: vec![],
        settings: Settings::default(),
        context: Context::default(),
    };
    let end = run(given, &mut Still, &mut observer);
    let traced = observer.finish(&end);
    let text = String::from_utf8(traced.sink).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    // By hand: iteration 0 binds next.i = 1.0 and done = false, iteration 1 next.i = 2.0 and done = true; the loop then gives
    // n = 2.0. The line of `next i` has no name of its own: the trace names it by its line, `@7`.
    assert_eq!(lines[0], r#"{"schema":"labcraft-trace/1","run":"r1","function":"g","mode":"deterministic","files":[{"file":"g.lcf","sha256":"0"}]}"#);
    assert!(lines[1].starts_with(r#"{"seq":1,"t_ms":0.0,"event":"call","frame":0,"function":"g","in":[],"types":{"#), "{}", lines[1]);
    for entry in [r#""n":"f64""#, r#""i":"f64""#, r#""next.i":"f64""#, r#""done":"bool""#] {
        assert!(lines[1].contains(entry), "{entry} in {}", lines[1]);
    }
    for event in [
        r#""event":"ran","frame":0,"node":"@7","loops":["n"],"iter":[0],"out":{"next.i":1.0}}"#,
        r#""event":"ran","frame":0,"node":"done","loops":["n"],"iter":[0],"out":{"done":false}}"#,
        r#""event":"ran","frame":0,"node":"@7","loops":["n"],"iter":[1],"out":{"next.i":2.0}}"#,
        r#""event":"ran","frame":0,"node":"done","loops":["n"],"iter":[1],"out":{"done":true}}"#,
        r#""event":"ran","frame":0,"node":"n","out":{"n":2.0}}"#,
    ] {
        assert_eq!(lines.iter().filter(|line| line.ends_with(event)).count(), 1, "{event} in\n{text}");
    }
    assert_eq!(*lines.last().unwrap(), format!(r#"{{"seq":{},"t_ms":0.0,"event":"end","status":"ok"}}"#, lines.len() - 1));
    assert_eq!(traced.events, lines.len() as u64 - 1);
    assert!(!traced.truncated && traced.error.is_none());
}

/// An `events` in the trace and the report (commands.md 7 and 8): 66 settings of `level` at 10 ms, while it waits, fill its queue
/// of 64 and drop the two oldest, each a `dropped` line with the `seq` of its `set`; the arm takes the oldest left, 3, with the
/// `seq` of its `set` as `from`; the report counts the two by source.
#[test]
fn an_events_writes_the_event_it_takes_and_those_it_drops() {
    let files = [(
        "g.lcf",
        "labcraft 1\n\nfn g() -> (first: i32) {\n    first = events {\n        level(l) => yield l\n    }\n}\n\npanel {\n    control level: numeric(default: 0)\n}\n",
    )];
    let mut names = Interner::new();
    let (checked, program) = checked(&files, &mut names);
    let env = Env { program: &program, names: &names };
    let header = Header { run: "r1", function: "g", mode: "deterministic", files: &[("g.lcf", "0")], libraries: &[] };
    let mut observer = TraceObserver::new(Vec::new(), &header, env, &checked.files, WriteLimits::default());
    let panel = (1..=66)
        .map(|value| crate::run::PanelSetting {
            element: labcraft_ir::ElementId(0),
            value: Value::I32(value),
            at: 10_000_000,
            by: crate::run::SetBy::Set,
        })
        .collect();
    let given = Run {
        program: &program,
        names: &names,
        files: &checked.files,
        natives: &[],
        inputs: vec![],
        settings: Settings { panel, ..Settings::default() },
        context: Context::default(),
    };
    let end = run(given, &mut Still, &mut observer);
    let traced = observer.finish(&end);
    let text = String::from_utf8(traced.sink).unwrap();
    let lines: Vec<serde_json::Value> = text.lines().skip(1).map(|line| serde_json::from_str(line).unwrap()).collect();
    let seq_of_set =
        |value: i64| lines.iter().find(|line| line["event"] == "set" && line["value"] == value).map(|line| line["seq"].as_u64().unwrap()).unwrap();
    let dropped: Vec<&serde_json::Value> = lines.iter().filter(|line| line["event"] == "dropped").collect();
    assert_eq!(dropped.len(), 2, "{text}");
    for (line, value) in dropped.iter().zip([1, 2]) {
        assert_eq!((line["node"].as_str(), line["source"].as_str(), line["value"].as_i64()), (Some("first"), Some("level"), Some(value)));
        assert_eq!(line["from"].as_u64(), Some(seq_of_set(value)), "{line}");
    }
    let arm = lines.iter().find(|line| line["event"] == "arm").unwrap();
    assert_eq!((arm["node"].as_str(), arm["arm"].as_str(), arm["value"].as_i64()), (Some("first"), Some("level(l)"), Some(3)));
    assert_eq!(arm["from"].as_u64(), Some(seq_of_set(3)), "{arm}");
    let json: serde_json::Value = serde_json::from_str(&report_of(&end, &checked, &program, &names)).unwrap();
    assert_eq!(json["outputs"][0]["value"], 3);
    assert_eq!(json["events"][0]["node"], "first");
    assert_eq!(json["events"][0]["frame"], 0);
    assert_eq!(json["events"][0]["dropped"], serde_json::json!({ "level": 2 }));
}

/// A `check` of many diagnostics, which gives them up to fit, as `engine` writes it.
struct Diagnostics(usize);

impl super::Part for Diagnostics {
    fn least(&self) -> String {
        "{\"summary\":{},\"diagnostics\":[]}".to_owned()
    }

    fn within(&self, bytes: usize) -> (String, bool) {
        let one = "{\"code\":\"LC2001\"},";
        let fit = (bytes.saturating_sub(self.least().len()) / one.len()).min(self.0);
        let listed = one.repeat(fit);
        (format!("{{\"summary\":{{}},\"diagnostics\":[{}]}}", listed.trim_end_matches(',')), fit < self.0)
    }
}

/// commands.md 2: the diagnostics give way before the values of the outputs. A value of about 30 KB and 100,000
/// diagnostics of 18 bytes, within 64 KiB: the value stays whole, the diagnostics take what is left.
#[test]
fn the_diagnostics_give_way_before_the_values() {
    let source = "labcraft 1\n\nuse array\n\nfn f(s: string) -> (a: [string], err: error) {\n    a, err = array.repeat(s, 30)\n}\n";
    let mut names = Interner::new();
    let (checked, program) = checked(&[("f.lcf", source)], &mut names);
    let inputs = vec![Value::string("x".repeat(990))];
    let given = Run {
        program: &program,
        names: &names,
        files: &checked.files,
        natives: &[],
        inputs,
        settings: Settings::default(),
        context: Context::default(),
    };
    let end = run(given, &mut Still, &mut Unobserved);
    let limit = 64 << 10;
    let diagnostics = Diagnostics(100_000);
    let of = ReportOf {
        run: "r1",
        program: &program,
        names: &names,
        files: &checked.files,
        natives: &[],
        real_ms: 0,
        real_time: false,
        check: &diagnostics,
        trace: None,
        limit,
    };
    let text = report(&end, &of);
    assert!(text.len() <= limit, "{} bytes", text.len());
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json["outputs"][0]["value"].as_array().map(Vec::len), Some(30), "the value is whole");
    let listed = json["check"]["diagnostics"].as_array().unwrap().len();
    assert!(listed > 1000 && listed < 100_000, "{listed}");
    assert_eq!(json["truncated"], true);
}

/// commands.md 7 and io.md 6: an entry of a stream is a write, its `sent` and an `answer` of `null`, or a read, its `answer`
/// and a `sent` of `null`; bytes that are not text are in hexadecimal, with `"hex": true`. A command of `visa` is written as
/// before: no `hex`. Each expected text is written by hand from those rules.
#[test]
fn the_entries_of_a_stream_say_which_way_they_went_and_whether_they_are_hexadecimal() {
    use crate::native::{CommandLog, InstrumentLog, LogText};
    let mut names = Interner::new();
    let (checked, program) = checked(&[("f.lcf", "labcraft 1\n\nfn f() -> (x: i32) {\n    x = 1\n}\n")], &mut names);
    let given = Run {
        program: &program,
        names: &names,
        files: &checked.files,
        natives: &[],
        inputs: vec![],
        settings: Settings::default(),
        context: Context::default(),
    };
    let mut end = run(given, &mut Still, &mut Unobserved);
    let entry = |sent: Option<&str>, answer: Option<&str>, hex: bool| {
        let logged = |text: &str| LogText { kept: text.to_owned(), length: text.chars().count() as u64, hex };
        CommandLog { at: 0, sent: sent.map(logged), answer: answer.map(logged) }
    };
    end.instruments = vec![
        InstrumentLog { resource: "SIM::DMM0".to_owned(), commands: vec![entry(Some("*IDN?"), Some("SIM"), false)], ..InstrumentLog::default() },
        InstrumentLog {
            resource: "tcp:10.0.0.7:502".to_owned(),
            commands: vec![entry(Some("000100000006010300000002"), None, true), entry(None, Some("OK\r\n"), false)],
            ..InstrumentLog::default()
        },
    ];
    let text = report_of(&end, &checked, &program, &names);
    assert!(
        text.contains(
            r#""instruments":[{"resource":"SIM::DMM0","commands":[{"t_ms":0.0,"sent":"*IDN?","answer":"SIM"}]},{"resource":"tcp:10.0.0.7:502","commands":[{"t_ms":0.0,"sent":"000100000006010300000002","answer":null,"hex":true},{"t_ms":0.0,"sent":null,"answer":"OK\r\n"}]}]"#
        ),
        "{text}"
    );
}

/// Decision of the owner (2026-11-20): an open whose settings the simulated device does not expect is said on the entry of
/// its resource in `instruments`, as `settings`, one item per open, each with its `t_ms` and only the settings that differ,
/// `{"expected": X, "opened": Y}`; a resource with no command is listed for it. By hand: an open at 1.5 ms at 9,600 bauds
/// and odd parity of a device that expects 115,200 and none.
#[test]
fn an_open_with_settings_the_device_does_not_expect_is_said_on_its_resource() {
    use crate::native::{InstrumentLog, Setting, SettingDiff, SettingsLog};
    let mut names = Interner::new();
    let (checked, program) = checked(
        &[(
            "f.lcf",
            "labcraft 1

fn f() -> (x: i32) {
    x = 1
}
",
        )],
        &mut names,
    );
    let given = Run {
        program: &program,
        names: &names,
        files: &checked.files,
        natives: &[],
        inputs: vec![],
        settings: Settings::default(),
        context: Context::default(),
    };
    let mut end = run(given, &mut Still, &mut Unobserved);
    let differ = vec![
        SettingDiff { name: "baud", expected: Setting::Integer(115_200), opened: Setting::Integer(9600) },
        SettingDiff { name: "parity", expected: Setting::Text("none"), opened: Setting::Text("odd") },
    ];
    end.instruments = vec![InstrumentLog {
        resource: "serial:COM3".to_owned(),
        settings: vec![SettingsLog { at: 1_500_000, differ }],
        settings_more: 2,
        ..InstrumentLog::default()
    }];
    let text = report_of(&end, &checked, &program, &names);
    assert!(
        text.contains(
            r#""instruments":[{"resource":"serial:COM3","commands":[],"settings":[{"t_ms":1.5,"baud":{"expected":115200,"opened":9600},"parity":{"expected":"none","opened":"odd"}}],"truncated":true,"settings_more":2}]"#
        ),
        "{text}"
    );
}

/// Code review: when the list of `settings` of a resource does not fit, after commands cut (`said`), only
/// `,"settings_more":N` is written, within the room; with less room than it and the `}]` that close the resource, nothing.
/// By hand: the list needs its head, 13 bytes, and 57 to close it: 70; the tail `,"settings_more":1` is 18 bytes, and 20
/// with `}]`. In 40 bytes the tail is written; in 19, nothing; both say that something was left out.
#[test]
fn settings_that_do_not_fit_are_counted_within_the_room() {
    use crate::native::{InstrumentLog, Setting, SettingDiff, SettingsLog};
    let differ = vec![SettingDiff { name: "baud", expected: Setting::Integer(115_200), opened: Setting::Integer(9600) }];
    let log = InstrumentLog { settings: vec![SettingsLog { at: 0, differ }], ..InstrumentLog::default() };
    let mut out = String::new();
    assert!(super::settings(&mut out, &log, 0, 40, true));
    assert_eq!(out, r#","settings_more":1"#);
    let mut out = String::new();
    assert!(super::settings(&mut out, &log, 0, 19, true));
    assert_eq!(out, "");
    let mut out = String::new();
    assert!(super::settings(&mut out, &log, 0, 40, false));
    assert_eq!(out, r#","truncated":true,"settings_more":1"#, "35 bytes and two to close: 37, within 40");
}

/// commands.md 7, `console`: `{ "lines": [{ "t_ms": 12.5, "text": "T = 23.5" }], "truncated": false }`, in order; the field is
/// absent when the run wrote none; past the lines kept, `truncated` is true and `more` counts them; a text past 1,000 code points
/// is cut as a string is (commands.md 5). Each expected text is written by hand from those rules: 12.5 ms is 12,500,000 ns.
#[test]
fn the_console_is_a_field_of_lines_with_their_times() {
    use crate::native::{ConsoleLine, ConsoleLines, LogText};
    let mut names = Interner::new();
    let (checked, program) = checked(&[("f.lcf", "labcraft 1\n\nfn f() -> (x: i32) {\n    x = 1\n}\n")], &mut names);
    let given = Run {
        program: &program,
        names: &names,
        files: &checked.files,
        natives: &[],
        inputs: vec![],
        settings: Settings::default(),
        context: Context::default(),
    };
    let mut end = run(given, &mut Still, &mut Unobserved);
    let text = report_of(&end, &checked, &program, &names);
    assert!(!text.contains("\"console\""), "absent when the run wrote none: {text}");
    let line = |at: i64, text: &str| ConsoleLine { at, text: LogText { kept: text.to_owned(), length: text.chars().count() as u64, hex: false } };
    end.console = ConsoleLines { lines: vec![line(12_500_000, "T = 23.5"), line(13_000_000, "x\ny \"q\"")].into(), more: 0 };
    let text = report_of(&end, &checked, &program, &names);
    assert!(text.contains(r#","console":{"lines":[{"t_ms":12.5,"text":"T = 23.5"},{"t_ms":13.0,"text":"x\ny \"q\""}],"truncated":false}"#), "{text}");
    // Lines counted, not kept: `more` after `truncated`.
    end.console.more = 3;
    let text = report_of(&end, &checked, &program, &names);
    assert!(text.contains(r#"}],"truncated":true,"more":3}"#), "{text}");
    assert!(text.ends_with(",\"truncated\":true}"), "the report says it left something out: {text}");
    // A text of 1,500 code points is kept as its first 1,000 with its length.
    let head = "é".repeat(1000);
    end.console = ConsoleLines { lines: vec![ConsoleLine { at: 0, text: LogText { kept: head.clone(), length: 1500, hex: false } }].into(), more: 0 };
    let text = report_of(&end, &checked, &program, &names);
    assert!(text.contains(&format!(r#""text":{{"$len":1500,"$head":"{head}"}}"#)), "{text}");
}

/// commands.md 4 and 7: a run going gives the lines so far in its report, `console` as it is in the final one.
#[test]
fn a_run_going_gives_the_lines_so_far() {
    use crate::native::{ConsoleLine, ConsoleLines, LogText};
    use crate::run::Progress;
    let mut names = Interner::new();
    let (checked, program) = checked(&[("f.lcf", "labcraft 1\n\nfn f() -> (x: i32) {\n    x = 1\n}\n")], &mut names);
    let of = ReportOf {
        run: "r1",
        program: &program,
        names: &names,
        files: &checked.files,
        natives: &[],
        real_ms: 0,
        real_time: true,
        check: &Whole("{}"),
        trace: None,
        limit: RESULT_MAX,
    };
    let none = super::running(&Progress::default(), &of);
    assert!(!none.contains("console"), "{none}");
    let line = ConsoleLine { at: 2_000_000, text: LogText { kept: "hello".to_owned(), length: 5, hex: false } };
    let progress = Progress { console: ConsoleLines { lines: vec![line].into(), more: 0 }, ..Progress::default() };
    let text = super::running(&progress, &of);
    assert!(text.contains(r#""status":"running""#), "{text}");
    assert!(text.contains(r#","console":{"lines":[{"t_ms":2.0,"text":"hello"}],"truncated":false},"check""#), "{text}");
}
