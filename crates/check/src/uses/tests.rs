//! What uses a type and its members (commands.md 6.7, `type.uses`), on a small project. The uses expected are worked out
//! by hand from the text: each line that names the type or reads the member, once per node, in the order of the file.

use std::borrow::Cow;

use labcraft_types::{Interner, Limits};

use crate::{Checked, Content, Found, Libraries, LibrarySource, Origin, SourceFile, User, check};

struct Nothing;

impl Libraries for Nothing {
    fn find(&self, _: &str, _: Origin) -> Found {
        Found::NotFound
    }
}

fn file(shown: &str, text: &str) -> SourceFile {
    SourceFile { shown: shown.to_owned(), content: Content::Bytes(Cow::Owned(text.as_bytes().to_vec())) }
}

const STEP: &str = "labcraft 1\n\ntype Step = struct { name: string, low: f64 }\n";
/// 1 to 2: the header; 3 to 4: `use`; the function starts at 5.
const PLAN: &str = "labcraft 1

use lab

fn plan(steps: [lab.Step], first: lab.Step, go: bool) -> (low: f64, all: [lab.Step]) {
    made = lab.Step { name: first.name, low: 1.0 }
    twice = core.add(first.low, first.low)
    #say: core.neg(made.low)
    kept = match go {
        true => {
            x = core.neg(first.low)
            yield x
        }
        false => {
            x = core.neg(1.0)
            yield first.low
        }
    }
    low = first.low
    all = steps
}
";

fn checked(files: Vec<SourceFile>, lab: Vec<SourceFile>) -> (Checked, Interner) {
    let mut root = LibrarySource { files, ..LibrarySource::new(String::new(), String::new(), Origin::Project) };
    root.sub_libraries.push(LibrarySource { files: lab, ..LibrarySource::new("lab".to_owned(), "lab".to_owned(), Origin::Project) });
    let mut names = Interner::new();
    let checked = check(root, &Nothing, &mut names, &Limits::default());
    (checked, names)
}

fn at(checked: &Checked, shown: &str) -> usize {
    checked.files.iter().position(|file| file.shown == shown).unwrap()
}

/// Each use as `file:line user`.
fn uses(checked: &Checked, names: &Interner, shown: &str, member: Option<&str>, limit: usize) -> (Vec<String>, bool) {
    let of = checked.type_of_file(at(checked, shown)).unwrap();
    let found = checked.uses_of_type(names, of, member.map(|member| names.find(member).unwrap()), limit);
    let shown = found.uses.into_iter().map(|found| {
        let user = match found.user {
            User::Node(node) => node,
            User::Value(name) => format!("value {}", names.resolve(name)),
            User::Input(name) => format!("input {}", names.resolve(name)),
            User::Output(name) => format!("output {}", names.resolve(name)),
            User::Element(name) => format!("element {}", names.resolve(name)),
            User::Type => "type".to_owned(),
        };
        format!("{}:{} {user}", checked.files[found.file as usize].shown, found.line)
    });
    (shown.collect(), found.truncated)
}

#[test]
fn each_node_that_reads_a_member_is_one_use() {
    let (checked, names) = checked(vec![file("plan.lcf", PLAN)], vec![file("lab/Step.lct", STEP)]);
    // `twice` reads it twice. `x` is a line of each arm, so its line names it (commands.md 9.2); the `yield` of an arm is
    // read by the `match`; `low = first.low` draws no node: the output reads it.
    let expected = ["plan.lcf:6 made", "plan.lcf:7 twice", "plan.lcf:8 #say", "plan.lcf:11 @11", "plan.lcf:9 kept", "plan.lcf:5 output low"];
    assert_eq!(uses(&checked, &names, "lab/Step.lct", Some("low"), 200), (expected.map(str::to_owned).to_vec(), false));
    assert_eq!(uses(&checked, &names, "lab/Step.lct", Some("name"), 200), (vec!["plan.lcf:6 made".to_owned()], false));
    // At most `limit`, and whether there are more.
    assert_eq!(uses(&checked, &names, "lab/Step.lct", Some("low"), 2), (expected[..2].iter().map(|&one| one.to_owned()).collect(), true));
    assert!(!uses(&checked, &names, "lab/Step.lct", Some("low"), 6).1);
}

#[test]
fn a_type_is_used_by_its_name_by_its_members_and_by_other_types() {
    let bench = "labcraft 1\n\nuse lab\n\ntype Bench = struct { step: lab.Step }\n";
    let files = vec![file("plan.lcf", PLAN), file("Bench.lct", bench), file("Step.lct", "labcraft 1\n\ntype Step = enum { A }\n")];
    let (checked, names) = checked(files, vec![file("lab/Step.lct", STEP)]);
    let (mut found, more) = uses(&checked, &names, "lab/Step.lct", None, 200);
    found.sort();
    let mut expected = vec![
        "Bench.lct:5 type",
        "plan.lcf:5 input steps",
        "plan.lcf:5 input first",
        "plan.lcf:5 output all",
        "plan.lcf:5 output low",
        "plan.lcf:6 made",
        "plan.lcf:7 twice",
        "plan.lcf:8 #say",
        "plan.lcf:9 kept",
        "plan.lcf:11 @11",
    ];
    expected.sort_unstable();
    assert_eq!((found, more), (expected.into_iter().map(str::to_owned).collect(), false));
    // `Step` of the root is another type, that nothing names.
    assert_eq!(uses(&checked, &names, "Step.lct", None, 200), (Vec::new(), false));
}

#[test]
fn an_alias_is_used_where_its_name_is_written() {
    // Spec 3.2: `Volts` and `f64` are one type, so only the name tells them apart. A generic variable hides it.
    let gain = "labcraft 1\n\nfn gain(x: Volts, y: f64) -> (z: [Volts]) {\n    z = [x, y]\n}\n";
    let same = "labcraft 1\n\nfn same<Volts>(x: Volts) -> (y: Volts) {\n    y = x\n}\n";
    let files = vec![file("Volts.lct", "labcraft 1\n\ntype Volts = f64\n"), file("gain.lcf", gain), file("same.lcf", same)];
    let (checked, names) = checked(files, Vec::new());
    assert_eq!(uses(&checked, &names, "Volts.lct", None, 200).0, ["gain.lcf:3 input x", "gain.lcf:3 output z"]);
    let of = checked.type_of_file(at(&checked, "Volts.lct")).unwrap();
    assert!(!checked.knows_members_of(of), "an alias has no member");
}

#[test]
fn a_second_declaration_of_a_name_and_a_type_with_an_error_say_so() {
    let files = vec![file("Step.lct", STEP), file("other.lct", STEP), file("Bad.lct", "labcraft 1\n\ntype Bad = struct { x: Nothing, y: f64 }\n")];
    let (checked, _) = checked(files, Vec::new());
    assert!(checked.knows_members_of(checked.type_of_file(at(&checked, "Step.lct")).unwrap()));
    assert_eq!(checked.type_of_file(at(&checked, "other.lct")), None);
    assert!(checked.type_of_file(at(&checked, "Bad.lct")).is_none_or(|of| !checked.knows_members_of(of)));
}

#[test]
fn many_reads_of_a_struct_of_many_fields_take_one_table() {
    // 40,000 fields read 40,000 times: 1.6 * 10^9 steps if each read went through the fields.
    let count = 40_000;
    let fields: String = (0..count).map(|index| format!("    f{index}: f64,\n")).collect();
    let lines: String = (0..count).map(|index| format!("    v{index} = core.neg(wide.f{index})\n")).collect();
    let files = vec![
        file("Wide.lct", &format!("labcraft 1\n\ntype Wide = struct {{\n{fields}}}\n")),
        file("read.lcf", &format!("labcraft 1\n\nuse core\n\nfn read(wide: Wide) -> () {{\n{lines}}}\n")),
    ];
    let (checked, names) = checked(files, Vec::new());
    let of = checked.type_of_file(at(&checked, "Wide.lct")).unwrap();
    let places = checked.places_of_member(&names, of, names.find("f39999").unwrap());
    assert_eq!(places.iter().map(|(_, places)| places.len()).collect::<Vec<_>>(), [1]);
}

/// The lines of each file that name the member, as `type.rename_member` rewrites them, and those that nothing tells, as
/// `file:line`.
fn told(checked: &Checked, names: &Interner, shown: &str, member: &str) -> (Vec<String>, Vec<String>) {
    let of = checked.type_of_file(at(checked, shown)).unwrap();
    let member = names.find(member).unwrap();
    let mut lines = std::collections::BTreeSet::new();
    for (index, places) in checked.places_of_member(names, of, member) {
        let file = &checked.files[index as usize];
        for id in places.segments.keys().chain(&places.fields).chain(&places.inputs) {
            lines.insert((file.shown.clone(), file.source_map.span(*id).unwrap().start.line));
        }
    }
    let unresolved = checked.uses_of_type(names, of, Some(member), 200).unresolved;
    assert!(!unresolved.truncated);
    let unresolved = unresolved.places.iter().map(|(file, line)| format!("{}:{line}", checked.files[*file as usize].shown)).collect();
    (lines.into_iter().map(|(file, line)| format!("{file}:{line}")).collect(), unresolved)
}

const READING: &str = "labcraft 1\n\ntype Reading = enum { None, Value(Step) }\n";
const ONE_STEP: &str = "labcraft 1\n\ntype Step = struct { name: string, low: f64 }\n";
/// Generic, so that pass 4 types nothing of it, and never called. Each line that holds `low` reads or gives that of a
/// `Step`: an input, an output, a construction, a second name, an element, a value of a variant, what the arms of a
/// `match` and a loop give, a carry, the output of a function, and what a primitive passes on.
const GENERIC: &str = "labcraft 1

use array
use core
use queue

fn generic<T>(s: Step, all: [Step], r: Reading, x: T) -> (y: T, out: Step) {
    a = core.neg(s.low)
    made = Step { name: \"a\", low: a }
    b = core.neg(made.low)
    again = made
    c = core.neg(again.low)
    lows = for one in all {
        collect one.low
    }
    d = match r {
        Reading.None => yield s
        Reading.Value(v) => {
            e = core.neg(v.low)
            yield v
        }
    }
    f = core.neg(d.low)
    last = loop carry p: Step = s, carry q = made {
        g = core.add(p.low, q.low)
        until true
        last p
        last q.low
    }
    h = make()
    i = core.neg(h.low)
    j, e1 = array.get(all, 0)
    k = core.neg(j.low)
    jobs, e2 = queue.new<Step>(8)
    l, e3 = queue.dequeue(jobs)
    m = core.neg(l.low)
    out = made
    y = x
}
";

#[test]
fn every_use_in_a_generic_function_is_told() {
    let make = "labcraft 1\n\nfn make() -> (step: Step) {\n    step = Step { name: \"a\", low: 1.0 }\n}\n";
    // `last` has four values and one target: nothing after it is read here.
    let files = vec![file("Step.lct", ONE_STEP), file("Reading.lct", READING), file("make.lcf", make), file("generic.lcf", GENERIC)];
    let (checked, names) = checked(files, Vec::new());
    let expected: Vec<String> = GENERIC
        .lines()
        .enumerate()
        .filter(|(_, line)| line.contains(".low") || line.contains("low:"))
        .map(|(index, _)| format!("generic.lcf:{}", index + 1))
        .collect();
    // `s`, `made` twice, `again`, `one`, `v`, `d`, `p` with `q`, `q`, `h`, `j` and `l`: twelve lines.
    assert_eq!(expected.len(), 12, "{expected:?}");
    let (mut lines, unresolved) = told(&checked, &names, "Step.lct", "low");
    lines.retain(|line| line.starts_with("generic"));
    let mut sorted = expected.clone();
    sorted.sort_by_key(|line| line.rsplit_once(':').unwrap().1.parse::<u32>().unwrap());
    assert_eq!((lines, unresolved), (sorted, Vec::new()));
    let (lines, unresolved) = told(&checked, &names, "Reading.lct", "Value");
    assert_eq!((lines, unresolved), (vec!["generic.lcf:18".to_owned()], Vec::new()));
}

#[test]
fn a_value_that_waits_for_itself_still_has_the_type_of_its_line() {
    // `a`, `b` and `made` wait for each other (`LC4001`), so pass 4 types none of them.
    let cycle = "labcraft 1\n\nuse core\n\nfn cycle(s: Step) -> (y: f64) {\n    a = core.add(b, s.low)\n    made = Step { name: \"k\", low: a }\n    b = core.add(a, made.low)\n    y = made.low\n}\n";
    let (checked, names) = checked(vec![file("Step.lct", ONE_STEP), file("cycle.lcf", cycle)], Vec::new());
    let expected = ["cycle.lcf:6", "cycle.lcf:7", "cycle.lcf:8", "cycle.lcf:9"].map(str::to_owned).to_vec();
    assert_eq!(told(&checked, &names, "Step.lct", "low"), (expected, Vec::new()));
}

#[test]
fn what_nothing_tells_is_given_apart_and_another_type_is_not() {
    let odd = "labcraft 1

use array
use core

fn odd(s: Step, all: [Step], w: Nothing, o: Other) -> (y: f64, z: f64) {
    a = unknown(s)
    b = core.neg(a.low)
    c = array.get(all, 0)
    d = core.neg(c.low)
    e = core.neg(w.low)
    f = core.neg(lost.low)
    g = Missing { low: 1.0 }
    h = core.neg(o.low)
    i = core.neg(s.low)
    j = core.neg(h.low)
    y = a.name
    z = core.add(a.low, c.low)
}
";
    let other = "labcraft 1\n\ntype Other = struct { low: f64 }\n";
    let (checked, names) = checked(vec![file("Step.lct", ONE_STEP), file("Other.lct", other), file("odd.lcf", odd)], Vec::new());
    // By hand: an unknown function (8), one target for two outputs (10), an unknown type (11), an unknown value (12), a
    // construction of an unknown type (13), and the first two again on one line (18), given once. `o` is an `Other` and `h`
    // a number: neither is a `Step`.
    let unresolved = [8, 10, 11, 12, 13, 18].map(|line| format!("odd.lcf:{line}")).to_vec();
    assert_eq!(told(&checked, &names, "Step.lct", "low"), (vec!["odd.lcf:15".to_owned()], unresolved));
    let of = checked.type_of_file(at(&checked, "Step.lct")).unwrap();
    let cut = checked.uses_of_type(&names, of, names.find("low"), 2).unresolved;
    assert_eq!((cut.places.len(), cut.truncated), (2, true));
}

#[test]
fn a_library_that_the_file_does_not_import_is_known_by_its_name() {
    // `LC2005` gives its fix, `use lab`: the type is that one, and its uses are told.
    let verdict = "labcraft 1\n\ntype Verdict = enum { Pass, Fail(f64) }\n";
    let text = "labcraft 1\n\nfn f(v: Verdict) -> (r: bool) {\n    a = lab.Verdict.Pass\n    b = lab.Verdict.Fail(1.0)\n    c = Verdict.Pass\n    d = nowhere.Verdict.Pass\n    r = true\n}\n";
    let own = "labcraft 1\n\ntype Verdict = enum { Pass }\n";
    let (checked, names) = checked(vec![file("f.lcf", text), file("Verdict.lct", own)], vec![file("lab/Verdict.lct", verdict)]);
    assert_eq!(told(&checked, &names, "lab/Verdict.lct", "Pass"), (vec!["f.lcf:4".to_owned()], vec!["f.lcf:7".to_owned()]));
    assert_eq!(told(&checked, &names, "lab/Verdict.lct", "Fail"), (vec!["f.lcf:5".to_owned()], Vec::new()));
}

#[test]
fn a_line_that_reads_a_field_is_its_value_and_no_node() {
    // `k = s.low` draws no node (spec 11), so it does not count among the nodes of its name either.
    let text = "labcraft 1\n\nuse core\n\nfn f(s: Step, go: bool) -> (y: f64) {\n    y = match go {\n        true => {\n            k = s.low\n            yield k\n        }\n        false => {\n            k = core.neg(s.low)\n            yield k\n        }\n    }\n}\n";
    let (checked, names) = checked(vec![file("Step.lct", ONE_STEP), file("f.lcf", text)], Vec::new());
    assert_eq!(uses(&checked, &names, "Step.lct", Some("low"), 200).0, ["f.lcf:8 value k", "f.lcf:12 k"]);
}

#[test]
fn the_fault_of_a_type_is_that_of_the_file_that_has_it() {
    let files = vec![
        file("Good.lct", "labcraft 1\n\ntype Good = struct { step: [Middle], low: f64 }\n"),
        file("Middle.lct", "labcraft 1\n\ntype Middle = struct { bad: Bad }\n"),
        file("Bad.lct", "labcraft 1\n\ntype Bad = struct { x: Nothing }\n"),
    ];
    let (checked, names) = checked(files, Vec::new());
    let good = at(&checked, "Good.lct");
    assert!(!checked.knows_members_of(checked.type_of_file(good).unwrap()));
    assert_eq!(checked.fault_of_type(&names, good), Some(at(&checked, "Bad.lct")));
}

#[test]
fn a_long_chain_of_lines_is_followed_without_going_deep() {
    let count = 50_000;
    let lines: String = (1..count).map(|index| format!("    v{index} = v{}\n", index - 1)).collect();
    let text = format!("labcraft 1\n\nuse core\n\nfn f<T>(v0: Step, x: T) -> () {{\n{lines}    #n: core.neg(v{}.low)\n}}\n", count - 1);
    let (checked, names) = checked(vec![file("Step.lct", ONE_STEP), file("f.lcf", &text)], Vec::new());
    assert_eq!(told(&checked, &names, "Step.lct", "low"), (vec![format!("f.lcf:{}", count + 5)], Vec::new()));
}
