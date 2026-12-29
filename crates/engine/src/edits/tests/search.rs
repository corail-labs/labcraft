//! `project.search` (commands.md 6.2) through the session: what it finds in a name, a constant and the documentation, what holds
//! each, and where it stops. Every result expected is found by hand in the texts below, their lines from 1.

use super::members::project;
use super::*;

const STATE: &str = "labcraft 1\n\n/// The state of a bench.\ntype State = enum {\n    // Under volts.\n    Live,\n    Off,\n}\n";
const BROKEN: &str = "labcraft 1\n\nfn broken() -> (volt: f64) {\n    volt = \n}\n";

fn search(session: &mut Session, params: Value) -> Value {
    ok(session, "project.search", params)
}

/// Each result as `file:line holder kind text`, with what matches between `<` and `>`.
fn said(found: &Value) -> Vec<String> {
    let one = |found: &Value| {
        let text = |key: &str| found[key].as_str().unwrap_or_default().to_owned();
        let holder = ["node", "terminal", "value", "element"].into_iter().find_map(|key| found.get(key)?.as_str()).unwrap_or("-");
        let (start, length) = (found["match"][0].as_u64().unwrap_or(9999) as usize, found["match"][1].as_u64().unwrap_or_default() as usize);
        let letters: Vec<char> = found["text"].as_str().unwrap_or_default().chars().collect();
        let part = |from: usize, to: usize| letters.get(from..to).map(|part| part.iter().collect::<String>()).unwrap_or_default();
        let marked = format!("{}<{}>{}", part(0, start), part(start, start + length), part(start + length, letters.len()));
        format!("{}:{} {holder} {} {marked}", text("file"), found["line"], text("kind"))
    };
    found["results"].as_array().into_iter().flatten().map(one).collect()
}

const READ: &str = "labcraft 1

use core
use lab

/// Reads the volts of a meter.
fn read(
    resource: string = \"VOLT::1\",
    /// In volts, at most.
    max_volt: f64[V] = 240 V,
) -> (y: f64[V], ok: bool) {
    // The volts now.
    volt = lab.measure(\"MEAS:VOLT:DC?\", max_volt)
    k = [240 V, 1 V]
    #volt_seen: lab.log(volt)
    y = volt
    ok = core.lt(volt, 240 V)
}

panel {
    control volt_max: numeric(label: \"Max volt\")
}
";
const MEASURE: &str = "labcraft 1\n\nfn measure(query: string, most: f64[V]) -> (y: f64[V]) {\n    y = most\n}\n";
const LOG: &str = "labcraft 1\n\nfn log(x: f64[V]) -> () {}\n";

fn bench() -> Session {
    project(&[("read.lcf", READ), ("lab/measure.lcf", MEASURE), ("lab/log.lcf", LOG), ("State.lct", STATE)]).0
}

#[test]
fn a_text_is_found_in_names_constants_and_documentation() {
    let mut session = bench();
    let found = search(&mut session, json!({ "text": "volt" }));
    let mut lines = said(&found);
    lines.sort_by_key(|line| (!line.starts_with("read"), line.split([':', ' ']).nth(1).and_then(|line| line.parse::<u32>().ok())));
    assert_eq!(
        lines,
        [
            "read.lcf:6 - documentation Reads the <volt>s of a meter.",
            "read.lcf:8 input resource constant \"<VOLT>::1\"",
            "read.lcf:9 input max_volt documentation In <volt>s, at most.",
            "read.lcf:10 input max_volt name max_<volt>: f64[V] = 240 V,",
            "read.lcf:12 volt documentation The <volt>s now.",
            // The value is given on 13; where 15, 16 and 17 read it is no result.
            "read.lcf:13 volt name <volt> = lab.measure(\"MEAS:VOLT:DC?\", max_volt)",
            "read.lcf:13 volt constant \"MEAS:<VOLT>:DC?\"",
            "read.lcf:15 #volt_seen name #<volt>_seen: lab.log(volt)",
            "read.lcf:21 volt_max name control <volt>_max: numeric(label: \"Max volt\")",
            "read.lcf:21 volt_max constant \"Max <volt>\"",
            "State.lct:5 - documentation Under <volt>s.",
        ]
    );
    assert_eq!((&found["unread"], &found["truncated"], &found["timed_out"]), (&json!([]), &json!(false), &json!(false)));
    assert_eq!(
        found["results"].as_array().into_iter().flatten().find(|found| found["line"] == 15),
        Some(&json!({
            "function": "read", "file": "read.lcf", "node": "#volt_seen", "line": 15, "kind": "name", "text": "#volt_seen: lab.log(volt)", "match": [1, 4]
        }))
    );
    // It is no step.
    assert_eq!(ok(&mut session, "history.list", json!({}))["steps"], json!([]));
}

#[test]
fn a_constant_is_found_with_its_unit_as_the_diagram_shows_it() {
    let mut session = bench();
    let found = search(&mut session, json!({ "text": "240 V" }));
    let expected = ["read.lcf:10 input max_volt constant <240 V>", "read.lcf:14 k constant [<240 V>, 1 V]", "read.lcf:17 ok constant <240 V>"];
    assert_eq!(said(&found), expected);
    assert_eq!(said(&search(&mut session, json!({ "text": "240 V", "kinds": ["name", "documentation"] }))), [] as [&str; 0]);
}

#[test]
fn a_node_is_found_by_the_function_that_it_calls() {
    let mut session = bench();
    let found = search(&mut session, json!({ "text": "lab.LOG" }));
    assert_eq!(said(&found), ["read.lcf:15 #volt_seen name #volt_seen: <lab.log>(volt)"]);
    // The function itself, then the node that calls it.
    let mut found = said(&search(&mut session, json!({ "text": "measure" })));
    found.sort();
    let expected = [
        "lab/measure.lcf:3 - name fn <measure>(query: string, most: f64[V]) -> (y: f64[V]) {",
        "read.lcf:13 volt name volt = lab.<measure>(\"MEAS:VOLT:DC?\", max_volt)",
    ];
    assert_eq!(found, expected);
}

#[test]
fn case_and_whole_words_are_asked_apart() {
    let mut session = bench();
    let lines = |found: Value| -> Vec<u64> {
        let mut lines: Vec<u64> = found["results"].as_array().into_iter().flatten().filter_map(|found| found["line"].as_u64()).collect();
        lines.sort_unstable();
        lines
    };
    assert_eq!(lines(search(&mut session, json!({ "text": "VOLT", "match_case": true }))), [8, 13]);
    // `volt` alone: the name of 13, and `Max volt`; `VOLT` between quotes and colons is a word too.
    assert_eq!(lines(search(&mut session, json!({ "text": "volt", "whole_word": true }))), [8, 13, 13, 21]);
    assert_eq!(lines(search(&mut session, json!({ "text": "volt", "whole_word": true, "match_case": true }))), [13, 21]);
}

#[test]
fn arms_loops_and_texts_with_escapes_name_the_structure_or_the_node() {
    let main = "labcraft 1

use core

fn main(n: i32, state: State) -> (y: i32, t: string) {
    y = match n {
        // Three limits.
        3..=5 => yield 0x10
        _ => yield n
    }
    t = match state {
        State.Live => {
            say = \"a \\\"live\\\" wire\\n\"
            yield say
        }
        State.Off => yield \"\"
    }
    total = loop carry limit = 7 {
        // The next limit.
        next limit = core.add(limit, 1)
        until true
    }
}
";
    let (mut session, _) = project(&[("main.lcf", main), ("State.lct", STATE)]);
    assert_eq!(said(&search(&mut session, json!({ "text": "3..=5" }))), ["main.lcf:8 y constant <3..=5>"]);
    assert_eq!(said(&search(&mut session, json!({ "text": "0X10" }))), ["main.lcf:8 y constant <0x10>"]);
    // The text as the file writes it, or as it reads.
    let found = search(&mut session, json!({ "text": "\"live\" wire" }));
    assert_eq!(found["results"].as_array().map(Vec::len), Some(1), "{found}");
    assert_eq!((&found["results"][0]["line"], &found["results"][0]["node"]), (&json!(13), &json!("say")));
    // Each names the arm that says it: `3..=5` is of the first, `State.Off` of the second.
    let arm = |found: Value| (found["results"][0]["node"].clone(), found["results"][0]["arm"].clone());
    assert_eq!(arm(search(&mut session, json!({ "text": "0x10" }))), (json!("y"), json!(0)));
    assert_eq!(arm(search(&mut session, json!({ "text": "State.Off" }))), (json!("t"), json!(1)));
    assert_eq!(arm(found), (json!("say"), Value::Null), "a node inside has its own line");
    // The variant where the type gives it, then the arm.
    assert_eq!(said(&search(&mut session, json!({ "text": "state.live" }))), ["main.lcf:12 t constant <State.Live>"]);
}

/// The word before a name can hold it, and `extern` puts its name on another line.
#[test]
fn the_name_is_marked_and_not_the_word_before_it() {
    let names = "labcraft 1

fn n(x: f64) -> (y: f64) {
    y = loop carry c = x {
        next c = x
        until true
    }
}

panel {
    control on: switch()
    control control: switch()
    indicator t: numeric()
}

icon 32 {
    // A glyph.
    rect (2, 2) (30, 30)
}
";
    let other = "labcraft 1\n\nextern rust(crate: \"acme-ext\", function: \"acme.ext\")\nfn ext(x: f64) -> (y: f64)\n";
    let (mut session, _) = project(&[("n.lcf", names), ("ext.lcf", other)]);
    for (text, expected) in [
        ("n", "n.lcf:3 - name fn <n>(x: f64) -> (y: f64) {"),
        ("c", "n.lcf:4 y name y = loop carry <c> = x {"),
        ("on", "n.lcf:11 on name control <on>: switch()"),
        ("control", "n.lcf:12 control name control <control>: switch()"),
        ("t", "n.lcf:13 t name indicator <t>: numeric()"),
        ("ext", "ext.lcf:4 - name fn <ext>(x: f64) -> (y: f64)"),
    ] {
        let found = said(&search(&mut session, json!({ "text": text, "whole_word": true, "kinds": ["name"] })));
        assert!(found.iter().any(|found| found == expected), "{text}: {found:?}");
    }
    assert_eq!(said(&search(&mut session, json!({ "text": "glyph" }))), ["n.lcf:17 - documentation A <glyph>."]);
}

/// A text with its escapes read in an array too, and the constants beside a value read.
#[test]
fn the_constants_of_an_array_are_found() {
    let main = "labcraft 1

fn main(x: f64) -> (y: [string], z: [[f64]]) {
    y = [\"a \\\"live\\\" wire\", \"b\"]
    z = [[x, 7.5], [7.5, 8.5]]
}
";
    let (mut session, _) = project(&[("main.lcf", main)]);
    assert_eq!(said(&search(&mut session, json!({ "text": "\"live\" wire" }))), ["main.lcf:4 y constant [\"a <\"live\" wire>\", \"b\"]"]);
    let sevens = ["main.lcf:5 z constant <7.5>", "main.lcf:5 z constant [<7.5>, 8.5]"];
    assert_eq!(said(&search(&mut session, json!({ "text": "7.5" }))), sevens);
}

#[test]
fn a_file_that_does_not_read_is_listed_and_not_searched() {
    let (mut session, _) = project(&[("lab/log.lcf", LOG), ("broken.lcf", BROKEN)]);
    let found = search(&mut session, json!({ "text": "volt" }));
    assert_eq!((said(&found), &found["unread"]), (Vec::new(), &json!(["broken.lcf"])));
}

#[test]
fn a_search_stops_at_its_limit_and_at_its_time() {
    let mut session = bench();
    let cut = search(&mut session, json!({ "text": "volt", "limit": 3 }));
    assert_eq!((said(&cut).len(), &cut["truncated"], &cut["timed_out"]), (3, &json!(true), &json!(false)));
    // As many as the limit, and no more.
    let whole = search(&mut session, json!({ "text": "240 V", "limit": 3 }));
    assert_eq!((said(&whole).len(), &whole["truncated"]), (3, &json!(false)));
    let memory = Arc::new(Memory::new());
    let many: String = (0..1000).map(|nth| format!("    // volt {nth}\n")).collect();
    memory.put("/p/many.lcf", format!("labcraft 1\n\nfn many() -> () {{\n{many}}}\n"));
    let ws: Arc<dyn Workspace> = memory;
    let config = Config { clock: Arc::new(Hurried::default()), ..config(Vec::new()) };
    let mut session = Session::new(ws, config, false).unwrap_or_else(|error| panic!("{error:?}"));
    let late = search(&mut session, json!({ "text": "volt", "limit": 1000 }));
    assert_eq!((&late["truncated"], &late["timed_out"]), (&json!(false), &json!(true)));
    let found = said(&late).len();
    assert!(found > 0 && found < 1000, "{found}");
}

/// Each look at it is 0.6 s after the one before.
#[derive(Default)]
struct Hurried(std::sync::atomic::AtomicU64);

impl crate::Clock for Hurried {
    fn real_ns(&self) -> u64 {
        self.0.fetch_add(600_000_000, std::sync::atomic::Ordering::Relaxed)
    }
    fn utc_ns(&self) -> i64 {
        0
    }
}

#[test]
fn the_shipped_libraries_are_searched_when_asked() {
    let file = crate::ShippedFile { name: "scale.lcf", bytes: b"labcraft 1\n\n/// In volts.\nfn scale(x: f64) -> (y: f64) {\n    y = x\n}\n" };
    let library =
        crate::ShippedLibrary { name: "meter", manifest: "name = \"meter\"\nversion = \"0.1.0\"\n", files: vec![file], simulations: Vec::new() };
    let memory = Arc::new(Memory::new());
    memory.put("/p/f.lcf", START);
    let ws: Arc<dyn Workspace> = memory;
    let config = Config { shipped: Shipped::new(vec![library]), ..config(Vec::new()) };
    let mut session = Session::new(ws, config, false).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(said(&search(&mut session, json!({ "text": "volts" }))), [] as [&str; 0]);
    let found = search(&mut session, json!({ "text": "volts", "libraries": true }));
    assert_eq!(said(&found), ["<labcraft>/meter/scale.lcf:3 - documentation In <volts>."]);
    assert_eq!(found["results"][0]["function"], json!("meter.scale"));
    // The file of a library named is searched with no option.
    let found = search(&mut session, json!({ "text": "volts", "file": "<labcraft>/meter/scale.lcf" }));
    assert_eq!(said(&found), ["<labcraft>/meter/scale.lcf:3 - documentation In <volts>."]);
    let gone = json!({ "text": "volts", "file": "<labcraft>/meter/gone.lcf" });
    let error = refused(&mut session, &Author::User, "project.search", gone);
    assert_eq!((error.code, error.parameter.as_deref()), ("params.invalid", Some("file")));
}

/// `volt` is in four files of the project: the one named alone answers, and says whether it reads.
#[test]
fn one_file_is_searched_when_it_is_named() {
    let (mut session, _) =
        project(&[("read.lcf", READ), ("lab/measure.lcf", MEASURE), ("lab/log.lcf", LOG), ("State.lct", STATE), ("broken.lcf", BROKEN)]);
    let found = search(&mut session, json!({ "text": "volt", "file": "State.lct" }));
    assert_eq!(said(&found), ["State.lct:5 - documentation Under <volt>s."]);
    assert_eq!(found["unread"], json!([]), "the other file that does not read is not asked for");
    let found = search(&mut session, json!({ "text": "volt", "file": "broken.lcf", "libraries": true }));
    assert_eq!((said(&found).len(), &found["unread"]), (0, &json!(["broken.lcf"])));
}

#[test]
fn what_cannot_be_looked_for_is_refused() {
    let mut session = bench();
    for (params, code, parameter) in [
        (json!({}), "params.missing", "text"),
        (json!({ "text": "" }), "params.invalid", "text"),
        (json!({ "text": "a".repeat(1001) }), "params.invalid", "text"),
        (json!({ "text": "a", "kinds": ["names"] }), "params.invalid", "kinds[0]"),
        (json!({ "text": "a", "limit": 1001 }), "params.invalid", "limit"),
        (json!({ "text": "a", "file": "nowhere.lcf" }), "params.invalid", "file"),
        (json!({ "text": "a", "file": "<labcraft>/nowhere/f.lcf" }), "params.invalid", "file"),
    ] {
        let error = refused(&mut session, &Author::User, "project.search", params);
        assert_eq!((error.code, error.parameter.as_deref()), (code, Some(parameter)));
    }
}
