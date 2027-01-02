//! Pass 6, on small programs: what each code says, and what must stay silent.

use std::borrow::Cow;

use labcraft_types::{Interner, Limits};

use crate::{Content, Found, Libraries, LibrarySource, Origin, SourceFile, check};

struct Nothing;

impl Libraries for Nothing {
    fn find(&self, _: &str, _: Origin) -> Found {
        Found::NotFound
    }
}

/// The codes and the messages of a library of one file, `labcraft 1` and `use core` added.
fn judged(text: &str) -> Vec<(&'static str, String)> {
    let mut names = Interner::new();
    let text = format!("labcraft 1\n\nuse core\n\n{text}\n");
    let file = SourceFile { shown: "f.lcf".to_owned(), content: Content::Bytes(Cow::Owned(text.into_bytes())) };
    let source = LibrarySource { files: vec![file], ..LibrarySource::new(String::new(), String::new(), Origin::Project) };
    let mut report = check(source, &Nothing, &mut names, &Limits::default()).report;
    report.finish();
    report.diagnostics().iter().map(|diagnostic| (diagnostic.code().as_str(), diagnostic.message.clone())).collect()
}

fn codes(text: &str) -> Vec<&'static str> {
    judged(text).into_iter().map(|(code, _)| code).collect()
}

/// A function, then its sections.
fn with(function: &str, sections: &str) -> Vec<&'static str> {
    codes(&format!("{function}\n\n{sections}"))
}

const NOTHING: [&str; 0] = [];

// The panel.

const PANEL_FUNCTION: &str = "fn f(a: f64 = 1.0, b: f64 = 0.0) -> (y: f64, b: f64) {\n    y = core.add(a, 1.0)\n    b = core.add(b, 1.0)\n}";

#[test]
fn an_element_has_one_name() {
    assert_eq!(with(PANEL_FUNCTION, "panel {\n    control a: numeric\n    control a: numeric\n}"), ["LC5001"]);
    // Whatever the direction: `b` is both an input and an output, and still one element.
    assert_eq!(with(PANEL_FUNCTION, "panel {\n    control b: numeric\n    indicator b: numeric\n}"), ["LC5001"]);
}

#[test]
fn an_element_of_an_input_is_a_control_and_of_an_output_an_indicator() {
    assert_eq!(with(PANEL_FUNCTION, "panel {\n    indicator a: numeric\n}"), ["LC5002"]);
    assert_eq!(with(PANEL_FUNCTION, "panel {\n    control y: numeric\n}"), ["LC5002"]);
    // A name that is both takes either.
    assert_eq!(with(PANEL_FUNCTION, "panel {\n    control a: numeric\n    indicator b: numeric\n    indicator y: numeric\n}"), NOTHING);
    assert_eq!(with(PANEL_FUNCTION, "panel {\n    control b: numeric\n}"), NOTHING);
}

#[test]
fn a_kind_that_m0_does_not_know_works_without_a_widget() {
    assert_eq!(with(PANEL_FUNCTION, "panel {\n    indicator y: gauge(max: 10)\n}"), ["LC5003"]);
    for kind in ["numeric", "chart"] {
        assert_eq!(with(PANEL_FUNCTION, &format!("panel {{\n    indicator y: {kind}\n}}")), NOTHING, "{kind}");
    }
}

#[test]
fn the_panel_of_an_extern_is_judged_too() {
    let function = "extern rust(crate: \"c\", function: \"f\")\nfn f(a: f64) -> (err: error)";
    assert_eq!(with(function, "panel {\n    indicator a: numeric\n    indicator err: dial\n}"), ["LC5002", "LC5003"]);
}

// The layout: nodes.

const NODES: &str = "type Limits = struct { low: f64, high: f64 }\n\n\
fn f(a: f64, limits: Limits) -> (y: f64, c: bool) {\n    #add: s = core.add(a, 1.0)\n    k = 0.5\n    low = limits.low\n    \
same = s\n    y = core.mul(s, k)\n    c = match core_flag {\n        true => {\n            t = core.lt(low, same)\n            yield t\n        }\n        \
false => {\n            t = core.gt(low, same)\n            yield t\n        }\n    }\n    core_flag = core.lt(a, y)\n}";

/// The type of `NODES` goes in a file of its own.
fn layout_of_nodes(entries: &str) -> Vec<&'static str> {
    let (types, function) = NODES.split_once("\n\n").unwrap_or_default();
    let mut names = Interner::new();
    let files = [
        ("Limits.lct", format!("labcraft 1\n\n{types}\n")),
        ("f.lcf", format!("labcraft 1\n\nuse core\n\n{function}\n\nlayout {{\n{entries}\n}}\n")),
    ];
    let files = files
        .into_iter()
        .map(|(shown, text)| SourceFile { shown: shown.to_owned(), content: Content::Bytes(Cow::Owned(text.into_bytes())) })
        .collect();
    let source = LibrarySource { files, ..LibrarySource::new(String::new(), String::new(), Origin::Project) };
    let mut report = check(source, &Nothing, &mut names, &Limits::default()).report;
    report.finish();
    report.diagnostics().iter().map(|diagnostic| diagnostic.code().as_str()).collect()
}

#[test]
fn a_node_is_named_by_its_label_or_by_the_name_of_its_line() {
    for entry in ["node #add at (1, 2)", "node k at (1, 2)", "node y view standard", "node c at (-5, 1_000_000)", "node core_flag at (0, 0)"] {
        assert_eq!(layout_of_nodes(entry), NOTHING, "{entry}");
    }
    // A label takes the place of the name; an input or an output is a terminal of the frame; a second name and a field draw no node.
    for entry in
        ["node s at (1, 2)", "node a at (1, 2)", "node limits at (1, 2)", "node low at (1, 2)", "node same at (1, 2)", "node nowhere at (1, 2)"]
    {
        assert_eq!(layout_of_nodes(entry), ["LC5004"], "{entry}");
    }
}

#[test]
fn a_name_in_two_arms_needs_a_label() {
    assert_eq!(layout_of_nodes("node t at (1, 2)"), ["LC5006"]);
}

#[test]
fn a_node_has_one_entry() {
    assert_eq!(layout_of_nodes("node k at (1, 2)\nnode k view compact"), ["LC5007"]);
    assert_eq!(layout_of_nodes("node #add at (1, 2)\nnode #add at (3, 4)"), ["LC5007"]);
}

#[test]
fn a_coordinate_is_an_integer_in_the_range() {
    // A based integer is not one (spec 3.4: the numbers of the sections stay decimal, #228).
    for point in ["(1.5, 2)", "(1e3, 2)", "(1, 1000001)", "(-1000001, 1)", "(0x10, 2)", "(1, -0b1)"] {
        assert_eq!(layout_of_nodes(&format!("node k at {point}")), ["LC5005"], "{point}");
        assert_eq!(layout_of_nodes(&format!("wire k -> y via (1, 1) {point}")), ["LC5005"], "{point}");
    }
    // Whatever the entry names.
    assert_eq!(layout_of_nodes("node nowhere at (1.5, 2)"), ["LC5004", "LC5005"]);
}

// The layout: wires.

/// `average`, `scaled_sum` and an order wire, as on the sheet of step 9b.
const WIRES: &str = "fn f(values: [f64], k: f64, gain: f64) -> (mean: f64, total: f64, stamp: timestamp, err: error) {\n    \
sum, count = for v in values, carry s = 0.0, carry n = 0 {\n        next n = core.add(n, 1)\n        next s = core.add(s, v)\n    }\n    \
mean = core.div(sum, count)\n    \
total = for v in values, carry acc = k {\n        part = core.mul(v, k)\n        grown = core.add(acc, part)\n        next acc = grown\n    }\n    \
sq = core.mul(gain, gain)\n    #settle: e1 = time.wait(1 s, after: sq)\n    stamp, _ = time.now(after: #settle)\n    err = e1\n}";

fn wires(entries: &str) -> Vec<&'static str> {
    codes(&format!("use time\n\n{WIRES}\n\nlayout {{\n{entries}\n}}"))
}

#[test]
fn a_wire_starts_at_the_value_it_carries() {
    for entry in ["wire sum -> mean", "wire count -> mean", "wire count -> mean.b", "wire values -> sum", "wire e1 -> err", "wire sq -> #settle"] {
        assert_eq!(wires(entry), NOTHING, "{entry}");
    }
    // Not at a node with an output: `sum` and `count` are two wires.
    assert_eq!(wires("wire sum.count -> mean"), ["LC5004"]);
}

#[test]
fn a_wire_that_enters_a_structure_has_one_entry_per_frame() {
    // `k` gives the carry `acc` its first value, and is read inside by `part`: two wires to the loop, and one inside.
    assert_eq!(wires("wire k -> total.acc\nwire k -> total.k\nwire k -> part"), NOTHING);
    assert_eq!(wires("wire k -> total"), ["LC5006"]);
    // From inside, a wire to `next` ends at the structure, at the input of its carry.
    assert_eq!(wires("wire grown -> total"), NOTHING);
    assert_eq!(wires("wire grown -> total.acc"), NOTHING);
    assert_eq!(wires("wire part -> grown.b"), NOTHING);
    // The carry is a value inside: its wire starts at its name.
    assert_eq!(wires("wire acc -> grown"), NOTHING);
}

#[test]
fn an_order_wire_is_a_wire() {
    for entry in ["wire #settle -> stamp", "wire #settle -> stamp.after", "wire sq -> #settle.after"] {
        assert_eq!(wires(entry), NOTHING, "{entry}");
    }
    // `sq` goes to `sq` twice: `a` and `b`.
    assert_eq!(wires("wire gain -> sq"), ["LC5006"]);
    assert_eq!(wires("wire gain -> sq.a\nwire gain -> sq.b"), NOTHING);
}

#[test]
fn a_wire_entry_that_names_nothing_or_joins_nothing() {
    for entry in ["wire nowhere -> mean", "wire sum -> nowhere", "wire sum -> mean.z", "wire sum -> values", "wire #nowhere -> mean"] {
        assert_eq!(wires(entry), ["LC5004"], "{entry}");
    }
    // Both exist, with no wire between them.
    for entry in ["wire sum -> sq", "wire count -> mean.a", "wire sum -> stamp.after"] {
        assert_eq!(wires(entry), ["LC5006"], "{entry}");
    }
}

#[test]
fn a_wire_has_one_entry() {
    assert_eq!(wires("wire sum -> mean\nwire sum -> mean.a via (1, 1)"), ["LC5007"]);
    assert_eq!(wires("wire e1 -> err\nwire e1 -> err"), ["LC5007"]);
}

/// An element of an array by its place among them, a value of a variadic parameter by its place in it, the selector of a
/// `match` at place 0 (spec 11, commands.md 9.2). Worked out by hand from spec 11.
const PLACES: &str = "use string\n\nfn f(x: string, z: string, n: i64) -> (y: [string], w: [string], s: string, r: f64) {\n    \
k = [x, z]\n    d = [x, x]\n    t = string.concat(z, x, x)\n    m = match n {\n        _ => yield 1.0\n    }\n    b = core.add(n, 1)\n    \
y = k\n    w = d\n    s = t\n    r = m\n}";

#[test]
fn a_wire_entry_can_end_at_a_place() {
    for entry in ["wire x -> k.0", "wire z -> k.1", "wire x -> d.1", "wire x -> t.parts.2", "wire z -> t.parts.0", "wire n -> m.0", "wire x -> k.00"]
    {
        assert_eq!(with(PLACES, &format!("layout {{\n    {entry}\n}}")), NOTHING, "{entry}");
    }
    // A place past the inputs of the node, one too large for any (held as the largest `u32`), a place of a parameter that is
    // not variadic, a place on a call with no input without a name: nothing (decision of the owner, #205).
    for entry in ["wire z -> k.2", "wire z -> k.99999999999", "wire x -> t.parts.3", "wire n -> b.a.0", "wire x -> t.1", "wire n -> m.1"] {
        assert_eq!(with(PLACES, &format!("layout {{\n    {entry}\n}}")), ["LC5004"], "{entry}");
    }
    // An array of wires bound to an output is drawn as a node with an input per element, as `y = k`.
    let output = "fn f(x: f64, z: f64) -> (y: [f64]) {\n    y = [x, z]\n}";
    assert_eq!(with(output, "layout {\n    wire z -> y.1\n}"), NOTHING);
    assert_eq!(with(output, "layout {\n    wire z -> y.2\n}"), ["LC5004"]);
    // At a place that the value does not reach.
    assert_eq!(with(PLACES, "layout {\n    wire x -> k.1\n}"), ["LC5006"]);
}

#[test]
fn one_value_twice_through_inputs_without_a_name_is_one_wire_without_the_number() {
    // `[x, x]` and two values of `parts`: one wire for an entry that does not number its place (spec 11), not two.
    for entry in ["wire x -> d", "wire x -> t.parts", "wire x -> t"] {
        assert_eq!(with(PLACES, &format!("layout {{\n    {entry}\n}}")), NOTHING, "{entry}");
    }
    // And an entry with the number designates it too: two entries for one wire.
    for entries in [
        "wire x -> d\n    wire x -> d.1",
        "wire x -> t.parts.1\n    wire x -> t.parts",
        "wire x -> k\n    wire x -> k.0",
        "wire n -> m\n    wire n -> m.0",
    ] {
        assert_eq!(with(PLACES, &format!("layout {{\n    {entries}\n}}")), ["LC5007"], "{entries}");
    }
    // Each place has its own route.
    assert_eq!(with(PLACES, "layout {\n    wire x -> d.0\n    wire x -> d.1\n    wire x -> t.parts.1\n    wire x -> t.parts.2\n}"), NOTHING);
}

/// The open wire and the size of a constant (spec 11, 0.8.0). `t` is bound by two arms, `n` by the body of the function and
/// by the loop.
const OPEN: &str = "fn f(x: f64, c: bool) -> (y: f64, n: f64) {\n    \
gap = core.abs(x)\n    names = [\"a\", \"b\"]\n    title = \"CONF\"\n    limit = 240.0\n    wired = [gap, x]\n    \
y = match c {\n        true => {\n            t = core.abs(x)\n            yield t\n        }\n        false => {\n            t = core.neg(gap)\n            yield t\n        }\n    }\n    \
n = loop carry n = limit {\n        only = core.abs(n)\n        next n = only\n        until true\n    }\n}";

fn open(entries: &str) -> Vec<&'static str> {
    let found = codes(&format!("{OPEN}\n\nlayout {{\n{entries}\n}}"));
    // What the function itself says, without its section: `title` and `wired` are read by nothing.
    let alone = codes(OPEN);
    let mut found = found;
    for code in alone {
        if let Some(at) = found.iter().position(|one| *one == code) {
            found.remove(at);
        }
    }
    found
}

#[test]
fn a_wire_left_open_is_an_error() {
    for entry in ["wire gap -> ? at (1, 2)", "wire x -> ? via (1, 1) at (1, 2)", "wire only -> ? at (-1, 2)", "wire names -> ? at (1, 2)"] {
        assert_eq!(open(entry), ["LC5025"], "{entry}");
    }
    assert_eq!(open("wire gap -> ? at (1, 2)\nwire gap -> ? at (1, 3)"), ["LC5025", "LC5025"]);
    // The whole value alone: an output without its name, or nothing.
    assert_eq!(open("wire nowhere -> ? at (1, 2)"), ["LC5004"]);
    // Bound in two arms, or in the function and in the loop: it has no frame.
    assert_eq!(open("wire t -> ? at (1, 2)"), ["LC5006", "LC5025"]);
    assert_eq!(open("wire n -> ? at (1, 2)"), ["LC5006", "LC5025"]);
    assert_eq!(open("wire gap -> ? at (1, 2)\nwire gap -> ? via (3, 3) at (1, 2)"), ["LC5025", "LC5007", "LC5025"]);
    assert_eq!(open("wire gap -> ? at (1.5, 2)"), ["LC5025", "LC5005"]);
}

/// Its wire has a value and a start, in the forms of cli.md 4.3, and no end (decision of the owner, 2026-12-16).
#[test]
fn a_wire_left_open_names_its_value_and_its_start() {
    let wires = |entry: &str| {
        let mut names = Interner::new();
        let text = format!("labcraft 1\n\nuse core\n\n{OPEN}\n\nlayout {{\n    wire {entry} -> ? at (1, 2)\n}}\n");
        let file = SourceFile { shown: "f.lcf".to_owned(), content: Content::Bytes(Cow::Owned(text.into_bytes())) };
        let source = LibrarySource { files: vec![file], ..LibrarySource::new(String::new(), String::new(), Origin::Project) };
        let report = check(source, &Nothing, &mut names, &Limits::default()).report;
        let found = report.diagnostics().iter().find(|found| found.code().as_str() == "LC5025").unwrap().clone();
        assert!(found.node.is_none());
        found.wires.into_iter().map(|wire| (wire.value.unwrap(), wire.from, wire.to)).collect::<Vec<_>>()
    };
    let one = |value: &str, from: Option<&str>| vec![(value.to_owned(), from.map(str::to_owned), None)];
    assert_eq!(wires("gap"), one("gap", Some("gap.result")));
    assert_eq!(wires("x"), one("x", Some("fn.x")));
    assert_eq!(wires("names"), one("names", Some("names.value")));
    // Two arms bind it: which one is not known.
    assert_eq!(wires("t"), one("t", None));
}

/// The notches that `layout` places (spec 11). `k` is read in the loop `total`, `spare` nowhere; `m` is a second name of `spare`; `late` depends
/// on `total`; `inner` is bound in the loop alone, `both` in the loop and in the function; two arms have a node `twice`.
const NOTCHES: &str = "fn f(xs: [f64], k: f64, spare: f64, c: bool) -> (y: f64) {\n    \
m = spare\n    both = core.abs(k)\n    \
total = for x in xs, carry sum = both {\n        both = core.add(sum, x)\n        inner = core.mul(both, k)\n        next sum = inner\n    }\n    \
late = core.abs(total)\n    \
w = match c {\n        true => {\n            twice = for x in xs {\n                last x\n            }\n            yield twice\n        }\n        \
false => {\n            twice = for x in xs {\n                last x\n            }\n            yield twice\n        }\n    }\n    \
#deep: _ = for i in 0..3 {\n        #calib: _ = for j in 0..i {\n            _ = core.add(i, j)\n        }\n    }\n    \
v = core.add(late, w)\n    y = core.add(v, m)\n}";

#[test]
fn a_notch_that_nothing_reads_is_a_warning_and_one_that_is_read_says_nothing() {
    assert_eq!(codes(NOTCHES), NOTHING);
    let said = |entries: &str| with(NOTCHES, &format!("layout {{\n{entries}\n}}"));
    assert_eq!(said("input total.k at 48"), NOTHING);
    assert_eq!(said("input total.spare at 48"), ["LC5026"]);
    // The value of the selector, which the arms do not read; the array of the clause, whole.
    assert_eq!(said("input w.c at 48"), ["LC5026"]);
    assert_eq!(said("input total.xs at 48"), ["LC5026"]);
    // Each name of a value has its notch, as the diagram draws one for each name read.
    assert_eq!(said("input total.spare at 48\ninput total.m at 80"), ["LC5026", "LC5026"]);
    let by_the_other = NOTCHES.replace("core.mul(both, k)", "core.mul(both, m)");
    let with_both = "layout {\n    input total.m at 48\n    input total.spare at 80\n}";
    assert_eq!(with(&by_the_other, with_both), ["LC5026"], "the node that reads `m` does not read `spare`");
    // A notch inside reads the one of the structure around, which has no warning.
    assert_eq!(said("input #calib.k at 48"), ["LC5026"]);
    assert_eq!(said("input #calib.k at 48\ninput #deep.k at 80"), ["LC5026"]);
}

#[test]
fn a_notch_whose_structure_or_value_is_missing_names_nothing() {
    let said = |entries: &str| with(NOTCHES, &format!("layout {{\n{entries}\n}}"));
    for entry in ["input nowhere.k at 48", "input late.k at 48", "input total.nowhere at 48", "input #total.k at 48"] {
        assert_eq!(said(entry), ["LC5004"], "{entry}");
    }
    // Both exist: a carry, a clause, a value of the loop, one that it hides, what depends on the loop, its own output, a node of two arms.
    for value in ["sum", "x", "inner", "both", "late", "v", "total"] {
        assert_eq!(said(&format!("input total.{value} at 48")), ["LC5006"], "{value}");
    }
    assert_eq!(said("input twice.k at 48"), ["LC5006"]);
    assert_eq!(said("input total.k at 48\ninput total.k at 80"), ["LC5007"]);
    // The warning is said once for a notch, on the entry that counts.
    assert_eq!(said("input total.spare at 48\ninput total.spare at 80"), ["LC5026", "LC5007"]);
    assert_eq!(said("input total.k at 4.5"), ["LC5005"]);
}

/// The outputs that `layout` places (spec 11): `total` gives the last value of a carry, `latest` that of `last`, and the `collect` has no name.
const OUTPUTS: &str = "fn f(xs: [f64], c: bool, e: error) -> (y: f64, err: error, more: error) {\n    \
total, _, latest, late = for x in xs, carry sum = 0.0 {\n        next sum = core.add(sum, x)\n        collect x\n        last x\n        last e\n    }\n    \
b = latest\n    \
#pick: y, err, more = match c {\n        true => {\n            t = for x in xs {\n                last x\n            }\n            yield (t, e, late)\n        }\n        \
false => {\n            t = for x in xs {\n                last b\n            }\n            v = core.add(t, total)\n            yield (v, e, late)\n        }\n    }\n}";

#[test]
fn an_output_entry_names_an_output_that_the_line_of_its_structure_gives() {
    assert_eq!(codes(OUTPUTS), NOTHING);
    let said = |entries: &str| with(OUTPUTS, &format!("layout {{\n{entries}\n}}"));
    // An error of a loop that is no carry has a height, and so has the second error of the arms.
    for entry in ["output total.latest at 152", "output total.late at -8", "output #pick.y at 48", "output #pick.more at 48"] {
        assert_eq!(said(entry), NOTHING, "{entry}");
    }
    assert_eq!(said("output y at 9\noutput #pick.y at 48\noutput total.latest at 48"), NOTHING);
    // No structure of that name, a node that is none, a label written as a name, a second name, a value inside, a clause.
    for entry in ["nowhere.y", "b.b", "#total.latest", "pick.y", "y.y", "total.b", "total.x", "#pick.t", "total.nowhere"] {
        assert_eq!(said(&format!("output {entry} at 48")), ["LC5004"], "{entry}");
    }
    // A carry by its name and by its output, the error on the bottom line, nodes of two arms.
    for entry in ["total.sum", "total.total", "#pick.err", "t.t"] {
        assert_eq!(said(&format!("output {entry} at 48")), ["LC5006"], "{entry}");
    }
    assert_eq!(said("output total.latest at 48\noutput total.latest at 80"), ["LC5007"]);
    for y in ["4.5", "1000001", "1e3"] {
        assert_eq!(said(&format!("output total.latest at {y}")), ["LC5005"], "{y}");
    }
}

/// An output that has the name of a carry (R-3) is an output: the carry has another name on the line.
#[test]
fn an_output_that_has_the_name_of_a_carry_has_a_height() {
    let named = "fn f(xs: [f64]) -> (y: f64) {\n    a, sum = for x in xs, carry sum = 0.0 {\n        next sum = core.add(sum, x)\n        last x\n    }\n    y = core.add(a, sum)\n}";
    assert_eq!(with(named, "layout {\n    output a.sum at 48\n}"), NOTHING);
    assert_eq!(with(named, "layout {\n    output a.a at 48\n}"), ["LC5006"]);
}

/// The first error stays on the bottom line whether or not it has a name (visual notation 2.1).
#[test]
fn an_error_without_a_name_takes_the_bottom_line() {
    let skipped = OUTPUTS.replace("y, err, more = match", "y, _, more = match").replace("err: error, ", "");
    assert_eq!(with(&skipped, "layout {\n    output #pick.more at 48\n}"), NOTHING);
}

/// Two entries that are right alone and close a cycle together: the second is refused, as one whose value depends on the structure.
#[test]
fn two_notches_that_close_a_cycle_together() {
    let two = "fn f(xs: [f64]) -> (y: f64) {\n    a = for x in xs {\n        last x\n    }\n    b = for x in xs {\n        last x\n    }\n    \
c = core.abs(b)\n    y = core.add(a, c)\n}";
    let said = |entries: &str| with(two, &format!("layout {{\n{entries}\n}}"));
    assert_eq!(said("input a.b at 48"), ["LC5026"]);
    assert_eq!(said("input b.a at 48"), ["LC5026"]);
    assert_eq!(said("input a.b at 48\ninput b.a at 48"), ["LC5026", "LC5006"]);
    assert_eq!(said("input b.a at 48\ninput a.c at 48"), ["LC5026", "LC5006"]);
    assert_eq!(said("input a.b at 48\ninput a.c at 80\ninput b.xs at 48"), ["LC5026", "LC5026", "LC5026"]);
}

/// The wire outside reaches a notch that nothing reads: an entry gives its route, which names nothing without the notch.
#[test]
fn the_route_of_the_wire_to_a_notch_that_nothing_reads() {
    let said = |entries: &str| with(NOTCHES, &format!("layout {{\n{entries}\n}}"));
    for route in ["wire spare -> total via (8, 8)", "wire spare -> total.spare via (8, 8)"] {
        assert_eq!(said(&format!("input total.spare at 48\n{route}")), ["LC5026"], "{route}");
    }
    assert_eq!(said("wire spare -> total via (8, 8)"), ["LC5006"]);
    assert_eq!(said("input #calib.spare at 48\nwire spare -> #deep via (8, 8)\nwire spare -> #calib via (8, 8)"), ["LC5026"]);
}

#[test]
fn a_size_is_that_of_a_text_or_an_array_of_constants() {
    for entry in ["node names at (1, 2) size (96, 48)", "node title at (1, 2) size (1, 1) view standard"] {
        assert_eq!(open(entry), NOTHING, "{entry}");
    }
    // A number, an array that wires reach, a call.
    for node in ["limit", "wired", "gap"] {
        assert_eq!(open(&format!("node {node} at (1, 2) size (96, 48)")), ["LC5004"], "{node}");
    }
    for size in ["(0, 48)", "(96, -1)", "(96, 1.5)", "(1000001, 48)"] {
        assert_eq!(open(&format!("node names at (1, 2) size {size}")), ["LC5005"], "{size}");
    }
    assert_eq!(open("node names at (1, 2)\nnode names at (1, 2) size (96, 48)"), ["LC5007"]);
}

#[test]
fn the_messages_say_what_to_write() {
    let found = judged(&format!("use time\n\n{WIRES}\n\nlayout {{\n    wire k -> total\n    wire raw.x -> mean\n}}"));
    let messages: Vec<&str> = found.iter().map(|(_, message)| message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "`wire k -> total` is ambiguous: 2 wires join them: name the input, `total.acc` or `total.k` (11)",
            "`wire raw.x -> …` names no wire: a wire starts at the name of the value it carries, without a terminal (11)",
        ]
    );
    // Another name of a value that enters by two: the names proposed are inputs of `y`, not of the one written.
    let text = "fn f(v: [f64], k: f64) -> (y: [f64]) {\n    j = k\n    m = j\n    y = for x in v {\n        a = core.add(x, k)\n        b = core.mul(a, j)\n        collect b\n    }\n}";
    let found = judged(&format!("{text}\n\nlayout {{\n    wire m -> y.m\n}}"));
    let messages: Vec<&str> = found.iter().map(|(_, message)| message.as_str()).collect();
    assert_eq!(messages, ["`wire m -> y.m` is ambiguous: 2 wires join them: name the input, `y.j` or `y.k` (11)"]);
}

#[test]
fn a_second_name_is_the_same_wire_wherever_it_is_written() {
    // `x = a` comes after the line that reads `x`: the order of lines has no meaning (5.2).
    let text = "fn f(a: f64) -> (y: f64) {\n    y = core.add(x, 1.0)\n    x = a\n}";
    for entry in ["wire a -> y", "wire x -> y", "wire a -> y.a"] {
        assert_eq!(with(text, &format!("layout {{\n    {entry}\n}}")), NOTHING, "{entry}");
    }
    assert_eq!(with(text, "layout {\n    wire a -> y\n    wire x -> y.a\n}"), ["LC5007"]);
    // A chain of them, each link once.
    let chain = "fn f(a: f64) -> (y: f64) {\n    y = core.add(x3, 1.0)\n    x3 = x2\n    x2 = x1\n    x1 = a\n}";
    assert_eq!(with(chain, "layout {\n    wire a -> y\n    wire x2 -> y\n}"), ["LC5007"]);
}

#[test]
fn each_name_of_a_value_crosses_an_edge_by_its_own_wire() {
    let text = |first: &str, second: &str| {
        format!(
            "fn f(v: [f64], k: f64) -> (y: [f64]) {{\n    j = k\n    y = for x in v {{\n        a = core.add(x, {first})\n        b = core.mul(a, {second})\n        collect b\n    }}\n}}"
        )
    };
    let found = |text: &str, entries: &str| with(text, &format!("layout {{\n{entries}\n}}"));
    let (both, second) = (text("k", "j"), text("j", "j"));
    for entry in ["wire k -> y.k", "wire k -> y.j", "wire j -> y.j", "wire j -> y.k"] {
        assert_eq!(found(&both, entry), NOTHING, "{entry}");
    }
    for entries in ["wire k -> y.k\nwire j -> y.j", "wire k -> y.k\nwire k -> y.j", "wire j -> y.k\nwire j -> y.j"] {
        assert_eq!(found(&both, entries), NOTHING, "{entries}");
    }
    for entries in ["wire k -> y.k\nwire j -> y.k", "wire k -> y.j\nwire j -> y.j"] {
        assert_eq!(found(&both, entries), ["LC5007"], "{entries}");
    }
    for entry in ["wire k -> y", "wire j -> y"] {
        assert_eq!(found(&both, entry), ["LC5006"], "{entry}");
    }
    // One name alone enters, and each name of the value names its wire.
    for entry in ["wire k -> y", "wire j -> y", "wire k -> y.k", "wire k -> y.j", "wire j -> y.j", "wire j -> y.k"] {
        assert_eq!(found(&second, entry), NOTHING, "{entry}");
    }
    assert_eq!(found(&second, "wire k -> y.j\nwire j -> y.j"), ["LC5007"]);
    // Once nothing reads `k` inside, its entry names no wire, in either order, and the file still runs.
    for entries in ["wire k -> y.k\nwire j -> y.j", "wire j -> y.j\nwire k -> y.k"] {
        assert_eq!(found(&second, entries), ["LC5006"], "{entries}");
    }
}

#[test]
fn a_field_read_is_a_value_of_its_own() {
    let entries = "wire low -> y\nwire high -> y";
    let text = "type Limits = struct { low: f64, high: f64 }";
    let function = "fn f(limits: Limits) -> (y: bool) {\n    low = limits.low\n    high = limits.high\n    y = core.lt(low, high)\n}";
    let mut names = Interner::new();
    let files =
        [("Limits.lct", format!("labcraft 1\n\n{text}\n")), ("f.lcf", format!("labcraft 1\n\nuse core\n\n{function}\n\nlayout {{\n{entries}\n}}\n"))];
    let files = files
        .into_iter()
        .map(|(shown, text)| SourceFile { shown: shown.to_owned(), content: Content::Bytes(Cow::Owned(text.into_bytes())) })
        .collect();
    let source = LibrarySource { files, ..LibrarySource::new(String::new(), String::new(), Origin::Project) };
    let mut report = check(source, &Nothing, &mut names, &Limits::default()).report;
    report.finish();
    assert_eq!(report.diagnostics().iter().map(|diagnostic| diagnostic.code().as_str()).collect::<Vec<_>>(), NOTHING);
}

#[test]
fn an_output_bound_to_a_value_and_read_back_is_a_second_name_of_it() {
    let text = "fn f(a: f64) -> (y: f64, z: f64) {\n    y = a\n    z = core.add(y, 1.0)\n}";
    for entry in ["wire a -> z.a", "wire y -> z", "wire a -> y", "wire y -> y"] {
        assert_eq!(with(text, &format!("layout {{\n    {entry}\n}}")), NOTHING, "{entry}");
    }
    assert_eq!(with(text, "layout {\n    wire a -> z\n    wire y -> z.a\n}"), ["LC5007"]);
}

#[test]
fn a_node_goes_to_the_output_that_its_line_binds() {
    let text = "fn f(a: f64) -> (y: f64) {\n    y = core.add(a, 1.0)\n}";
    assert_eq!(with(text, "layout {\n    wire y -> y\n    wire a -> y\n}"), NOTHING);
}

#[test]
fn an_input_named_after_is_not_always_the_order() {
    let text = "fn f(v: [f64], a: f64) -> (y: f64) {\n    after = core.add(a, 1.0)\n    y = for x in v, carry s = a {\n        next s = core.add(s, after)\n    }\n}";
    assert_eq!(with(text, "layout {\n    wire after -> y.after\n}"), NOTHING);
}

#[test]
fn a_mistake_in_the_signature_holds_the_entries_back() {
    let text = "fn f(a: f64, a: f64) -> (y: f64) {\n    y = core.add(a, 1.0)\n}";
    assert_eq!(with(text, "layout {\n    wire b -> y\n}"), ["LC2019"]);
}

#[test]
fn a_panel_says_the_same_whatever_the_order_of_its_items() {
    let first = with(PANEL_FUNCTION, "panel {\n    indicator a: numeric\n    control a: gauge\n}");
    let second = with(PANEL_FUNCTION, "panel {\n    control a: gauge\n    indicator a: numeric\n}");
    let (mut first, mut second) = (first, second);
    first.sort_unstable();
    second.sort_unstable();
    assert_eq!(first, ["LC5001", "LC5002", "LC5003"]);
    assert_eq!(first, second);
}

#[test]
fn without_a_terminal_an_entry_takes_the_input_without_a_name() {
    // `stop` crosses the edge, named `stop`, and inside goes to `until`, which has no name.
    let repeat =
        "fn f(stop: bool, step: i32) -> (n: i32) {\n    n = loop carry i = 0 {\n        next i = core.add(i, step)\n        until stop\n    }\n}";
    assert_eq!(with(repeat, "layout {\n    wire stop -> n\n    wire stop -> n.stop\n}"), NOTHING);
    // The selector, which has no name, and the value that crosses the edge, named `c`.
    let choose = "fn f(c: bool, a: f64) -> (y: f64) {\n    y = match c {\n        true => {\n            off = core.not(c)\n            z = core.select(off, a, 0.0)\n            \
                  yield z\n        }\n        false => yield a\n    }\n}";
    assert_eq!(with(choose, "layout {\n    wire c -> y\n    wire c -> y.c\n    wire c -> off\n}"), NOTHING);
}

#[test]
fn what_no_name_tells_apart_keeps_an_automatic_route() {
    // The selector, yielded as it is by an arm: two inputs without a name, besides the one where `c` crosses the edge.
    let selector = "fn f(c: bool) -> (y: bool) {\n    y = match c {\n        true => yield c\n        false => yield false\n    }\n}";
    let found = judged(&format!("{selector}\n\nlayout {{\n    wire c -> y\n}}"));
    assert_eq!(found, [("LC5006", "`wire c -> y` is ambiguous: 3 wires join them (11)".to_owned())]);
    // One value yielded by two arms.
    let twice = "fn f(c: bool, a: f64) -> (y: f64) {\n    y = match c {\n        true => yield a\n        false => yield a\n    }\n}";
    assert_eq!(with(twice, "layout {\n    wire a -> y.a\n}"), NOTHING);
    assert_eq!(with(twice, "layout {\n    wire a -> y\n}"), ["LC5006"]);
}

#[test]
fn a_node_whose_output_has_no_name_starts_at_its_label() {
    let text = "fn f(v: [f64]) -> (n: i32) {\n    n = for x in v, carry k = 0 {\n        #inc: next k = core.add(k, 1)\n    }\n}";
    assert_eq!(with(text, "layout {\n    wire #inc -> n.k\n    wire #inc -> n\n}"), ["LC5007"]);
    assert_eq!(with(text, "layout {\n    wire #inc -> n.k\n    wire k -> #inc\n}"), NOTHING);
}

#[test]
fn a_value_read_in_two_arms_crosses_the_edge_once() {
    let text = "fn f(a: f64, c: bool) -> (y: f64) {\n    y = match c {\n        true => {\n            p = core.add(a, 1.0)\n            yield p\n        }\n        \
                false => {\n            q = core.mul(a, 2.0)\n            yield q\n        }\n    }\n}";
    assert_eq!(with(text, "layout {\n    wire a -> y\n    wire a -> p\n    wire a -> q\n    wire p -> y\n}"), NOTHING);
    // The selector has no name.
    assert_eq!(with(text, "layout {\n    wire c -> y\n}"), NOTHING);
}

#[test]
fn entries_wait_for_the_errors_of_the_function() {
    // `nowhere` has its `LC2001`, and the entry, which no wire could match, says nothing.
    let text = "fn f(a: f64) -> (y: f64) {\n    y = core.add(a, nowhere)\n}";
    assert_eq!(with(text, "layout {\n    wire a -> y\n    wire b -> y\n}"), ["LC2001"]);
    // Coordinates do not wait.
    assert_eq!(with(text, "layout {\n    node y at (1.5, 0)\n}"), ["LC2001", "LC5005"]);
}

#[test]
fn an_extern_has_no_diagram() {
    let function = "extern rust(crate: \"c\", function: \"f\")\nfn f(a: f64) -> (err: error)";
    assert_eq!(with(function, "layout {\n    node a at (1, 2)\n    wire a -> err\n}"), ["LC5004", "LC5004"]);
}

// The icon.

const ICON_FUNCTION: &str = "fn f() -> (y: f64) {\n    y = 1.0\n}";

fn icon(items: &str) -> Vec<&'static str> {
    with(ICON_FUNCTION, &format!("icon 32 {{\n{items}\n}}"))
}

#[test]
fn the_icon_of_check_voltage_is_valid() {
    let items = "rect (2, 4) (30, 28) radius 4\npath \"M7 21 A9 9 0 0 1 25 21\"\nline (16, 21) (21, 13)\ntext \"V\" at (16, 27) size 6";
    assert_eq!(icon(items), NOTHING);
    assert_eq!(icon("circle (16, 16) 16 fill accent wire.error\nrect (0, 0) (32, 32) radius 40\nline (0.5, 0) (31.5, 32)"), NOTHING);
}

#[test]
fn the_grid_is_written_in_decimal_digits() {
    for grid in ["0", "7", "257", "032", "3_2"] {
        assert_eq!(with(ICON_FUNCTION, &format!("icon {grid} {{}}")), ["LC5008"], "{grid}");
    }
}

#[test]
fn an_invalid_shape_is_an_error() {
    for item in [
        "circle (16, 16) 0",
        "circle (16, 16) -2",
        "rect (1, 1) (2, 2) radius 0",
        "text \"V\" at (16, 16) size 0",
        "line (1e999, 0) (1, 1)",
        "path \"L 1 1\"",
        "path \"M1 1 A 1 1 0 2 0 3 3\"",
        "line (1, 1) (2, 2) accent wire.nothing",
        "line (1, 1) (2, 2) accent canvas",
        // The colour of a selection in the viewer (decision of the owner, 2026-11-13).
        "line (1, 1) (2, 2) accent select.stroke",
        "line (1, 1) (2, 2) accent node.active",
        // The numbers of a section stay decimal (spec 3.4, #228).
        "line (0x1, 1) (2, 2)",
        "circle (16, 16) 0b10",
    ] {
        assert_eq!(icon(item), ["LC5008"], "{item}");
    }
}

#[test]
fn a_shape_that_leaves_the_grid_is_a_warning() {
    for item in ["rect (-1, 0) (10, 10)", "circle (16, 16) 17", "line (0, 0) (33, 1)", "path \"M7 5 A9 9 0 0 1 25 5\"", "text \"V\" at (40, 4)"] {
        assert_eq!(icon(item), ["LC5009"], "{item}");
    }
    // A path that comes back where it started draws nothing, nor does an empty text.
    assert_eq!(icon("path \"M40 40 Z\""), NOTHING);
    assert_eq!(icon("path \"M40 40 L40 40\""), NOTHING);
    assert_eq!(icon("line (40, 40) (40, 40)"), NOTHING);
    assert_eq!(icon("text \"\" at (40, 40)"), NOTHING);
}

/// Spec 11.1: a text by its box, as wide as its cells times 1233/2048 of its size, centered on `at`, from 1493/2048 of its size
/// above the baseline to 483/2048 below it. Worked out by hand: at size 10 a cell is 6.0205 wide, the capitals 7.2900 high and
/// the descent 2.3584; at 14 a cell is 8.4287 wide.
#[test]
fn a_text_leaves_the_grid_by_its_box() {
    for item in [
        "text \"a long label\" at (16, 16) size 30",     // 12 cells: 216.7 wide
        "text \"V\" at (1, 16)",                         // from x -2.01
        "text \"V\" at (31, 16)",                        // to x 34.01
        "text \"V\" at (16, 7.28)",                      // from y -0.0100
        "text \"V\" at (16, 29.65)",                     // to y 32.0084
        "text \"\u{4E2D}\u{4E2D}\" at (16, 20) size 14", // 4 cells: 33.71 wide
    ] {
        assert_eq!(icon(item), ["LC5009"], "{item}");
    }
    for item in [
        "text \"V\" at (16, 27) size 6",
        "text \"V\" at (3.02, 16)",                              // from x 0.0098
        "text \"V\" at (16, 7.3)",                               // from y 0.0100
        "text \"V\" at (16, 29.64)",                             // to y 31.9984
        "text \"abc\" at (16, 20) size 14",                      // 3 cells: 25.29 wide
        "text \"e\u{301}e\u{301}e\u{301}\" at (16, 20) size 14", // 3 graphemes of 2 code points: 3 cells
    ] {
        assert_eq!(icon(item), NOTHING, "{item}");
    }
}

/// A bidirectional control is drawn as its code, `⟨U+202E⟩`, 8 cells: 33.7 wide at 7, where the character alone would be 4.2.
#[test]
fn a_text_counts_the_cells_it_is_drawn_with() {
    assert_eq!(icon("text \"\u{202E}\" at (16, 20) size 7"), ["LC5009", "LC0005"]);
    assert_eq!(icon("text \"\u{202E}\" at (16, 20) size 6"), ["LC0005"]);
    // The text as it runs, its escapes read: `a"b` and `\"` are 3 cells, 25.29 wide at 14; written, they would be 4 or more.
    assert_eq!(icon("text \"a\\\"b\" at (16, 20) size 14"), NOTHING);
    assert_eq!(icon("text \"\\\\\\\\\\\\\" at (16, 20) size 14"), NOTHING);
    assert_eq!(icon("text \"a\\\\\\\\\\\\b\" at (16, 20) size 14"), ["LC5009"]);
    // A finite size can give a box past every number: it leaves the grid all the same.
    assert_eq!(icon("text \"VVVV\" at (16, 16) size 1e308"), ["LC5009"]);
}

/// 11.1: at most 256 shapes, and 4 096 segments for all the paths of an icon; one more, and its calls show the label.
/// A path `M0 0` followed by `k` times `L1 1` has 1 + k segments: two of 2 048 make 4 096.
#[test]
fn an_icon_has_at_most_256_shapes_and_4096_segments_of_path() {
    let circles = |count: usize| vec!["circle (16, 16) 8"; count].join("\n");
    assert_eq!(icon(&circles(256)), NOTHING);
    assert_eq!(icon(&circles(257)), ["LC5008"]);
    let path = |lines: usize| format!("path \"M0 0{}\"", " L1 1".repeat(lines));
    assert_eq!(icon(&format!("{}\n{}", path(2047), path(2047))), NOTHING);
    assert_eq!(icon(&format!("{}\n{}", path(2047), path(2048))), ["LC5008"]);
}

/// A grid that is not square (spec 11.1, #580): each side an integer from 8 to 256 written in decimal digits, `LC5008`
/// otherwise; a shape stays within its width across and its height down, `LC5009` past them.
#[test]
fn a_grid_that_is_not_square_holds_its_shapes_across_and_down() {
    let on = |grid: &str, items: &str| with(ICON_FUNCTION, &format!("icon {grid} {{\n{items}\n}}"));
    // `01` of size 10: 2 cells of 1233/2048 × 10, from 5.98 to 18.02 across, 16.71 to 26.36 down.
    assert_eq!(on("48 32", "rect (0, 0) (48, 32)\nline (2, 30) (46, 2)\ntext \"01\" at (12, 24)"), NOTHING);
    assert_eq!(on("48 32", "line (50, 1) (50, 2)"), ["LC5009"]);
    assert_eq!(on("48 32", "line (1, 1) (1, 33)"), ["LC5009"]);
    assert_eq!(on("32 48", "line (1, 1) (1, 48)"), NOTHING);
    assert_eq!(on("32 48", "line (1, 1) (33, 1)"), ["LC5009"]);
    assert_eq!(on("32 32", "line (0, 0) (32, 32)"), NOTHING);
    for grid in ["8", "256", "8 256", "256 8", "24"] {
        assert_eq!(on(grid, ""), NOTHING, "{grid}");
    }
    // Past a bound, or not in decimal digits; the shapes of a refused grid leave no grid.
    for grid in ["7", "257", "0", "48 7", "48 257", "032", "3_2", "48 032", "4294967328", "7 300"] {
        assert_eq!(on(grid, "line (50, 1) (50, 2)"), ["LC5008"], "{grid}");
    }
    // Both sides wrong: one diagnostic names both.
    let said = judged(&format!("{ICON_FUNCTION}\n\nicon 7 300 {{}}"));
    assert_eq!(said.len(), 1);
    assert!(said[0].1.starts_with("`7` and `300` are not sides of the grid of an icon"), "{said:?}");
}

/// 11.1: at most 64 KiB for the `path` strings of an icon together, whatever their segments: `M0 0` and spaces, a path of
/// one segment, at 65 536 bytes and at one more. An arc that ends where it starts counts as a segment too: `M0 0`, then
/// 4 095 such arcs, make 4 096, one more is past the bound.
#[test]
fn the_paths_of_an_icon_have_at_most_64_kib_and_every_arc_counts() {
    let spaces = |bytes: usize| format!("path \"M0 0{}\"", " ".repeat(bytes - 4));
    assert_eq!(icon(&spaces(65_536)), NOTHING);
    assert_eq!(icon(&spaces(65_537)), ["LC5008"]);
    let arcs = |count: usize| format!("path \"M0 0{}\"", " A1 1 0 0 0 0 0".repeat(count));
    assert_eq!(icon(&arcs(4095)), NOTHING);
    assert_eq!(icon(&arcs(4096)), ["LC5008"]);
}

#[test]
fn the_icon_of_an_extern_is_judged_too() {
    let function = "extern rust(crate: \"c\", function: \"f\")\nfn f(a: f64) -> (err: error)";
    assert_eq!(with(function, "icon 4 {}"), ["LC5008"]);
}

// The limits: past them, nothing more is said of the wires.

/// Deep in nested loops, on the stack of a host: a test thread is too small for 200 levels when nothing is optimized.
fn on_a_large_stack<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new().stack_size(labcraft_format::STACK_SIZE).spawn(work).unwrap().join().unwrap()
}

/// Each of `count` values is read under `depth` loops and has an entry, and a last entry names a value that does not go to
/// its node.
fn values_under_loops(count: usize, depth: usize) -> String {
    let values: String = (0..count).map(|index| format!("    v{index} = 1\n")).collect();
    let open: String = (0..depth).map(|level| format!("    _ = for i{level} in [1] {{\n")).collect();
    let reads: String = (0..count).map(|index| format!("    b{index} = core.add(v{index}, 1)\n")).collect();
    let close = "    }\n".repeat(depth);
    let entries: String = (0..count).map(|index| format!("    wire v{index} -> b{index}\n")).collect();
    format!("fn f() -> () {{\n{values}{open}{reads}{close}}}\n\nlayout {{\n{entries}    wire v0 -> b1\n}}")
}

#[test]
fn past_the_limit_of_wires_nothing_is_said_of_them() {
    let pass_6 = |text: String| codes(&text).into_iter().filter(|code| code.starts_with("LC5")).collect::<Vec<_>>();
    // Each value crosses each loop on its way: about 201 wires for one read, far more than the file has places, so the limit is
    // 2^18 wires, between 1,298 and 1,306 values.
    assert_eq!(on_a_large_stack(move || pass_6(values_under_loops(1_290, 200))), ["LC5006"]);
    assert_eq!(on_a_large_stack(move || pass_6(values_under_loops(1_310, 200))), NOTHING);
}

/// `x` and `y` in each of `arms` arms, an entry from `x` to `y`, then one that names a value that does not go to its node.
fn names_in_many_arms(arms: usize) -> String {
    let arms: String = (0..arms)
        .map(|arm| format!("        {arm} => {{\n            x = 1\n            y = core.add(x, 1)\n            yield y\n        }}\n"))
        .collect();
    format!(
        "fn f(n: i32) -> (r: i32, z: i32) {{\n    w = 2\n    z = core.add(n, 1)\n    r = match n {{\n{arms}        _ => yield 0\n    }}\n}}\n\nlayout {{\n    wire x -> y\n    wire w -> z\n}}"
    )
}

#[test]
fn past_the_budget_of_comparisons_nothing_more_is_said() {
    let pass_6 = |text: String| codes(&text).into_iter().filter(|code| code.starts_with("LC5")).collect::<Vec<_>>();
    // `wire x -> y` is ambiguous, and `w` does not go to `z`.
    assert_eq!(pass_6(names_in_many_arms(3)), ["LC5006", "LC5006"]);
    // Each `x` is compared with each `y`: 4,096 squared is the budget, 2^24, which the first entry spends, so the second says
    // nothing either.
    assert_eq!(pass_6(names_in_many_arms(4_090)), ["LC5006", "LC5006"]);
    assert_eq!(pass_6(names_in_many_arms(4_100)), NOTHING);
}

/// Whether `check` says that a budget or a limit made it say less, which the fuzzing of `check` reads.
fn cut_short(text: &str) -> bool {
    let text = format!("labcraft 1\n\nuse core\n\n{text}\n");
    let file = SourceFile { shown: "f.lcf".to_owned(), content: Content::Bytes(Cow::Owned(text.into_bytes())) };
    let source = LibrarySource { files: vec![file], ..LibrarySource::new(String::new(), String::new(), Origin::Project) };
    check(source, &Nothing, &mut Interner::new(), &Limits::default()).cut_short
}

#[test]
fn a_limit_reached_is_known() {
    assert!(!cut_short(&names_in_many_arms(4_090)));
    assert!(cut_short(&names_in_many_arms(4_100)));
    assert!(!on_a_large_stack(|| cut_short(&values_under_loops(1_290, 200))));
    assert!(on_a_large_stack(|| cut_short(&values_under_loops(1_310, 200))));
}

// The layout: the size of a frame (`frame size`, `frame NAME size`).

#[test]
fn a_frame_size_names_a_structure_or_the_function() {
    // `total` and `sum` are loops of `WIRES`; no diagnostic.
    for entry in ["frame size (600, 300)", "frame total size (320, 200)", "frame sum size (1, 2)", "frame total size (1, 2)\nframe size (3, 4)"] {
        assert_eq!(wires(entry), NOTHING, "{entry}");
    }
}

#[test]
fn a_frame_size_on_a_node_that_is_no_structure_names_nothing() {
    // `mean` is a call.
    assert_eq!(wires("frame mean size (320, 200)"), ["LC5004"]);
}

#[test]
fn a_frame_has_one_size() {
    assert_eq!(wires("frame total size (1, 2)\nframe total size (3, 4)"), ["LC5007"]);
    assert_eq!(wires("frame size (1, 2)\nframe size (3, 4)"), ["LC5007"]);
}

#[test]
fn the_coordinates_of_a_frame_size_are_integers_in_the_range() {
    assert_eq!(wires("frame size (5.0, 1)"), ["LC5005"]);
    assert_eq!(wires("frame total size (1, 1000001)"), ["LC5005"]);
}

// The layout: the height of a terminal of the frame (`input x at y`, `output x at y`).

#[test]
fn a_terminal_entry_names_an_input_or_an_output_of_its_kind() {
    // Spec 11: `values`, `k`, `gain` are inputs of `WIRES`; `mean`, `err` outputs. No diagnostic.
    for entry in ["input values at 40", "input gain at -16", "output mean at 120", "output err at 0", "input k at 8\noutput mean at 8"] {
        assert_eq!(wires(entry), NOTHING, "{entry}");
    }
    // An input that is no output, an output that is no input, and a name of neither.
    for entry in ["output values at 40", "input mean at 40", "input sq at 40", "output nothing at 40"] {
        assert_eq!(wires(entry), ["LC5004"], "{entry}");
    }
}

#[test]
fn a_terminal_has_one_entry() {
    assert_eq!(wires("input k at 8\ninput k at 64"), ["LC5007"]);
    assert_eq!(wires("output err at 8\noutput err at 64"), ["LC5007"]);
}

#[test]
fn the_height_of_a_terminal_is_an_integer_in_the_range() {
    assert_eq!(wires("input k at 5.0"), ["LC5005"]);
    assert_eq!(wires("output mean at 1000001"), ["LC5005"]);
    assert_eq!(wires("output mean at -1000000"), NOTHING);
}

// The terminals of the block (spec 11.2): `LC5014` for a line that cannot apply (a warning), `LC5015` for a section that
// contradicts itself (an error).

const BLOCK_FUNCTION: &str = "use time\n\nfn f(a: f64, err: error, b: f64) -> (y: f64, err: error) {\n    y = core.add(a, b)\n    e1 = time.wait(1 s, after: y)\n    err = e1\n}";

fn block(lines: &str) -> Vec<&'static str> {
    with(BLOCK_FUNCTION, &format!("terminals {{\n{lines}\n}}"))
}

#[test]
fn a_clean_terminals_section_says_nothing() {
    assert_eq!(block("top 5\nleft 4\ntop 3 a\nleft middle b\nright 4 y"), NOTHING);
    // `left 4` with a `middle` has 5 places, `top 4` likewise: place 5 is there.
    assert_eq!(block("left 4\nleft middle a\nleft 5 b"), NOTHING);
    assert_eq!(block("top 4\ntop middle a\ntop 5 b"), NOTHING);
    // Both terminals of the pair named: each keeps its own place, nothing is taken twice.
    assert_eq!(block("left 2 err\nright 2 err"), NOTHING);
    assert_eq!(block("left 2 err\nright 3 output err"), NOTHING);
    // The default top side has 4 places: 2 to 4 are free; the left side without `left N` grows to hold what it is given.
    assert_eq!(block("top 4 a\nleft 40 b\nband above"), NOTHING);
}

#[test]
fn two_sizes_for_one_side_two_bands_two_lines_for_one_terminal_or_a_size_outside_its_range_are_an_error() {
    for lines in [
        "top 4\ntop 5",
        "left 3\nleft 4",
        "band above\nband hidden",
        "left 3 a\nleft 4 a",
        "left 2 err\ntop 3 err",
        "top 0",
        "top 65",
        "left 65",
        "left 0_65",
        "left 99999999999",
    ] {
        assert_eq!(block(lines), ["LC5015"], "{lines}");
    }
    // 1 and 64 are in the range, and 2 too; the left side may have no place.
    assert_eq!(block("top 1\nleft 64"), NOTHING);
    assert_eq!(block("top 5\nleft 0\ntop 3 a"), NOTHING);
    assert_eq!(block("top 64\nleft 1"), NOTHING);
    assert_eq!(block("top 2\nleft 2"), NOTHING);
}

#[test]
fn a_colour_is_a_string_hash_rrggbb_in_either_case_once_for_each_line() {
    assert_eq!(
        block(
            "color \"#2F6F9F\"
fill \"#64748b\"
stroke \"#000000\""
        ),
        NOTHING
    );
    for lines in ["color \"#2F6F9\"", "fill \"64748B\"", "stroke \"#GGGGGG\"", "color \"red\"", "fill \"#64748B \"", "stroke \"\""] {
        assert_eq!(block(lines), ["LC5018"], "{lines}");
    }
    for lines in [
        "color \"#2F6F9F\"
color \"#2F6F9F\"",
        "fill \"#000000\"
fill \"#FFFFFF\"",
        "stroke \"#000000\"
stroke \"x\"",
    ] {
        assert_eq!(block(lines), ["LC5015"], "{lines}");
    }
}

#[test]
fn a_width_outside_its_bounds_is_drawn_at_the_nearest_and_one_that_is_no_number_refuses_the_icon() {
    for item in ["line (4, 4) (28, 28) width 0.25", "line (4, 4) (28, 28) width 8", "circle (16, 16) 4 width 1.5 fill"] {
        assert_eq!(icon(item), NOTHING, "{item}");
    }
    for item in ["line (4, 4) (28, 28) width 0.2", "line (4, 4) (28, 28) width 9", "line (4, 4) (28, 28) width 0", "line (4, 4) (28, 28) width -1"] {
        assert_eq!(icon(item), ["LC5019"], "{item}");
    }
    assert_eq!(icon("line (4, 4) (28, 28) width inf"), ["LC5008"]);
}

#[test]
fn a_size_outside_the_range_counts_at_the_nearest_bound() {
    // `top 0` counts as `top 1`, whose only place is that of `after:`: a terminal put on place 2 is past the side.
    assert_eq!(block("top 0\ntop 2 a"), ["LC5015", "LC5014"]);
    // `top 99` counts as `top 64`, which holds place 64; `left 70` as `left 64`, which does not hold place 65.
    assert_eq!(block("top 99\ntop 64 a"), ["LC5015"]);
    assert_eq!(block("left 70\nleft 65 a"), ["LC5015", "LC5014"]);
    // Digits are read whole, as `fmt` reads them: 300 zeros then 2 is `left 2`, which holds place 2.
    let zeros = "0".repeat(300);
    assert_eq!(block(&format!("left {zeros}2\nleft {zeros}2 a")), NOTHING);
}

#[test]
fn a_line_that_cannot_apply_is_a_warning() {
    for lines in [
        // Names no terminal, or no terminal of that kind.
        "left 2 zz",
        "left 2 input y",
        "left 2 output a",
        "left 2 output b",
        // Place 0, past the last place of the side, the first place of the top side.
        "left 0 a",
        "top 5 a",
        "top 3\ntop 4 a",
        "left 3\nleft 4 a",
        "left 3\nright 4 y",
        "top 1 a",
        // `middle` makes the count odd, 4 becomes 5, so 6 is still past.
        "top 4\ntop middle a\ntop 6 b",
        // Another line took the place, on the same side.
        "left 2 a\nleft 2 b",
        "top 3 a\ntop 3 b",
        // A pair named alone takes the same place on the facing side: `err` on the right 2 takes the left 2 too.
        "right 2 err\nleft 2 a",
        "left 2 err\nright 2 y",
    ] {
        assert_eq!(block(lines), ["LC5014"], "{lines}");
    }
}

#[test]
fn of_two_lines_on_one_place_the_first_in_signature_order_applies() {
    // `b` comes after `a` in the signature, so its line is the one that does not apply, whatever the written order (11.2).
    for lines in [
        "left 2 b
left 2 a",
        "left 2 a
left 2 b",
    ] {
        let found = judged(&format!(
            "{BLOCK_FUNCTION}

terminals {{
{lines}
}}"
        ));
        assert_eq!(found.len(), 1, "{lines}: {found:?}");
        assert!(found.iter().all(|(code, message)| *code == "LC5014" && message.contains("`b`")), "{lines}: {found:?}");
    }
}

/// Worked out by hand from spec 11.2 and notation 3.1: `f` has three lines of terminals, `a` beside `y`, `b`, then the
/// `err` pair, so a side that grows holds 4 places, 5 with a `middle`, whose middle is place 3 (#250).
#[test]
fn a_middle_or_a_last_on_a_side_that_grows_takes_its_place_before_a_number() {
    for (lines, refused) in [
        // 5 places: `middle` is 3, which `a` takes first, in signature order.
        ("left middle a\nleft 3 b", "`b`"),
        // `left 4 b` makes the side 4 places, whose last is 4.
        ("left last a\nleft 4 b", "`b`"),
        // A pair named alone on the middle takes the same place of the facing side, before an output.
        ("left middle err\nright 3 y", "`y`"),
    ] {
        let found = judged(&format!("{BLOCK_FUNCTION}\n\nterminals {{\n{lines}\n}}"));
        assert_eq!(found.len(), 1, "{lines}: {found:?}");
        assert!(found.iter().all(|(code, message)| *code == "LC5014" && message.contains(refused)), "{lines}: {found:?}");
    }
    // On a place that the middle leaves free, both apply.
    assert_eq!(block("left middle a\nleft 4 b"), NOTHING);
    assert_eq!(block("left middle a\nright 3 y"), NOTHING);
}

#[test]
fn a_middle_counts_only_on_a_line_that_names_a_terminal() {
    // `top middle zz` names no terminal (LC5014): it does not make the top side odd, so the default 4 places stay 4 and
    // `top 5 a` is past the last, as the drawing counts them (11.2).
    assert_eq!(
        block(
            "top middle zz
top 5 a"
        ),
        ["LC5014", "LC5014"]
    );
}

/// Spec 11.2 (#254), worked out by hand on `f(a, err, b) -> (y, err)`: the bottom side has the places of the top one, 4
/// without `top`, its first place included (`after:` keeps the first of the top side only); a pair named alone there
/// moves its output alone, as on the top it moves its input alone.
#[test]
fn the_bottom_side_has_the_places_of_the_top_one() {
    assert_eq!(block("bottom 1 a"), NOTHING);
    assert_eq!(block("bottom 4 a\nbottom 2 b"), NOTHING);
    assert_eq!(block("top 5\nbottom 5 a"), NOTHING);
    // `middle` on the bottom makes both sides odd: 4 becomes 5, whose place 5 the top side has too.
    assert_eq!(block("bottom middle a\ntop 5 b"), NOTHING);
    // The name alone on the bottom is the output `y`; `y` is no input.
    assert_eq!(block("bottom 2 y"), NOTHING);
    // `err` alone on the bottom: the output only, so the left 2 stays free for `a`. On the right it took both.
    assert_eq!(block("bottom 2 err\nleft 2 a"), NOTHING);
    assert_eq!(block("top 3 err\nbottom 3 err"), NOTHING);
    for lines in [
        // Past the last place of the 4 of the top side, place 0, or a place that another line took.
        "bottom 5 a",
        "top 3\nbottom 4 a",
        "bottom 0 a",
        "bottom 2 a\nbottom 2 b",
        // `input y` names no input, `output a` no output.
        "bottom 2 input y",
        "bottom 2 output a",
    ] {
        assert_eq!(block(lines), ["LC5014"], "{lines}");
    }
    // A second line for the input `err`, whatever its side.
    assert_eq!(block("bottom 2 input err\nleft 2 err"), ["LC5015"]);
}

// The `outline` section (11.4). `f` has 3 lines of terminals: its block is 40 × 40, `a` on the left at 8, `b` at 16, the
// `err` pair on the last place, 32, and `y` on the right at 8.

fn outline(items: &str) -> Vec<&'static str> {
    with(BLOCK_FUNCTION, &format!("outline {{\n{items}\n}}"))
}

#[test]
fn a_clean_outline_says_nothing() {
    assert_eq!(outline("template d"), NOTHING);
    assert_eq!(outline("template block"), NOTHING);
    assert_eq!(outline("path (0, 0) (w, 0) round 4 (w, h) (0, h)\nright terminal { path (0, -2) (4, 0) (0, 2) }"), NOTHING);
    // A coordinate anchored on a terminal of the left side, as a height.
    assert_eq!(outline("path (4, 0) (w, 0) (w, h) (4, h) (0, b + 2) (0, b - 2)"), NOTHING);
}

#[test]
fn an_outline_that_cannot_be_read_as_one_is_an_error() {
    for items in ["template d\ntemplate block", "template d\npath (0, 0) (w, 0) (w, h)", "template e", "path (0, 0) (w, 0) round 17 (w, h)"] {
        assert_eq!(outline(items), ["LC5016"], "{items}");
    }
}

#[test]
fn an_outline_that_breaks_a_guard_at_the_size_of_its_section_is_a_warning() {
    for items in [
        "path (0, 0) (w, 0) (w, 41) (0, h)",
        "path (0, 0) (w, zz) (w, h) (0, h)",
        "path (0, 0) (w, h) (w, 0) (0, h)",
        "path (8, 0) (w, 0) (w, h) (8, h)",
    ] {
        assert_eq!(outline(items), ["LC5017"], "{items}");
    }
    // The size of the section counts: `left 5` makes the block 48 high.
    assert_eq!(with(BLOCK_FUNCTION, "terminals {\n    left 5\n}\n\noutline {\n    path (0, 0) (w, 0) (w, 48) (0, h)\n}"), NOTHING);
    assert_eq!(with(BLOCK_FUNCTION, "terminals {\n    left 5\n}\n\noutline {\n    path (0, 0) (w, 0) (w, 49) (0, h)\n}"), ["LC5017"]);
}

#[test]
fn an_anchor_names_the_input_of_a_pair_split_between_the_left_and_the_bottom_side() {
    // `bottom 3 err` moves the output alone, to 24 on the bottom side: the input stays on the left, at 32 (11.2).
    let split = |path: &str| with(BLOCK_FUNCTION, &format!("terminals {{\n    bottom 3 err\n}}\n\noutline {{\n    path {path}\n}}"));
    // `err` means the input (11.4), which gives no first coordinate.
    assert_eq!(split("(0, 0) (err, 0) (w, 0) (w, h) (0, h)"), ["LC5017"]);
    // As a height, it is the 32 of the input: 8 below is the corner of the box, 40 high, and 9 below is outside it.
    assert_eq!(split("(0, 0) (w, 0) (w, h) (0, err + 8)"), NOTHING);
    assert_eq!(split("(0, 0) (w, 0) (w, h) (0, err + 9)"), ["LC5017"]);
}

/// The diagnostics of a library of several files, each with its own name.
fn judged_files(files: &[(&str, &str)]) -> Vec<(String, &'static str)> {
    let mut names = Interner::new();
    let files = files
        .iter()
        .map(|(shown, text)| SourceFile {
            shown: (*shown).to_owned(),
            content: Content::Bytes(Cow::Owned(format!("labcraft 1\n\nuse core\n\n{text}\n").into_bytes())),
        })
        .collect();
    let source = LibrarySource { files, ..LibrarySource::new(String::new(), String::new(), Origin::Project) };
    let mut report = check(source, &Nothing, &mut names, &Limits::default()).report;
    report.finish();
    report.diagnostics().iter().map(|diagnostic| (diagnostic.file.clone(), diagnostic.code().as_str())).collect()
}

#[test]
fn an_outline_is_judged_at_the_size_of_each_call_once_for_its_item() {
    // `g` has 2 lines of terminals with one value of `rest`: 40 high, a rectangle with its corner (0, 40) on (0, h). A call
    // with 5 values has 6 lines: 56 high (4 places grow by two to 6), and the last value of `rest`, on the left at 48,
    // meets the outline at 20 from the left edge: past 4 (11.4). Two such calls give one warning, in the file of `g`.
    let g = "fn g(first: f64, rest: f64...) -> (y: f64) {\n    y = first\n}\n\noutline {\n    path (0, 0) (w, 0) (w, h) (0, 40)\n}";
    let small = "fn small(x: f64) -> (y: f64) {\n    y = g(x, 1.0)\n}";
    assert_eq!(judged_files(&[("g.lcf", g), ("small.lcf", small)]), []);
    let large = "fn large(x: f64) -> (y: f64, z: f64) {\n    y = g(x, 1.0, 2.0, 3.0, 4.0, 5.0)\n    z = g(x, 5.0, 4.0, 3.0, 2.0, 1.0)\n}";
    assert_eq!(judged_files(&[("g.lcf", g), ("large.lcf", large)]), [("g.lcf".to_owned(), "LC5017")]);
}

#[test]
fn an_outline_anchored_on_a_variadic_parameter_is_a_warning_also_when_no_call_gives_it_a_value() {
    // `x` is an input and an output, so it means the input (11.4), a variadic parameter, which anchors nothing: one
    // warning, on the item, for the size of the section and for the call.
    let f = "fn f(x: f64...) -> (x: f64) {\n    x = 1.0\n}\n\noutline {\n    path (0, 0) (w - 4, 0) (w, x) (w, h) (0, h)\n}";
    let main = "fn main() -> (y: f64) {\n    y = f()\n}";
    assert_eq!(judged_files(&[("f.lcf", f), ("main.lcf", main)]), [("f.lcf".to_owned(), "LC5017")]);
    // With a piece on the right side, still the `path` alone, at both sizes. Were the output `x`, on the right at 8, an anchor
    // at the call, the right edge would start there, not 4 above it as the piece needs: a second warning, on the piece.
    let pinned = f.replace("(0, h)\n", "(0, h)\n    right terminal { path (0, -2) (8, 0) (0, 2) }\n");
    assert_eq!(judged_files(&[("f.lcf", &pinned), ("main.lcf", main)]), [("f.lcf".to_owned(), "LC5017")]);
}

#[test]
fn a_line_on_a_side_that_grows_is_judged_at_the_size_of_each_call() {
    // `g(a, b, rest...)` with `left middle a` and `left 5 b` (#250). Worked out by hand from spec 11.2:
    // - one value of `rest`: 3 lines, at least 5 places for `left 5`, so 6, odd with the middle: 7; the middle is 4, and
    //   `b` keeps 5: nothing to say;
    // - five values: 7 lines, so 8, odd: 9; the middle is 5, which `a` takes first, in signature order: `b` keeps its
    //   default place, one LC5014 in the file of `g`, once for two such calls.
    let g = "fn g(a: f64, b: f64, rest: f64...) -> (y: f64) {\n    y = a\n}\n\nterminals {\n    left middle a\n    left 5 b\n}";
    let one = "fn one(x: f64) -> (y: f64) {\n    y = g(x, x, x)\n}";
    assert_eq!(judged_files(&[("g.lcf", g), ("one.lcf", one)]), []);
    let five = "fn five(x: f64) -> (y: f64, z: f64) {\n    y = g(x, x, x, x, x, x, x)\n    z = g(x, x, 1.0, 2.0, 3.0, 4.0, 5.0)\n}";
    assert_eq!(judged_files(&[("g.lcf", g), ("five.lcf", five)]), [("g.lcf".to_owned(), "LC5014")]);
}

#[test]
fn a_variadic_parameter_on_the_top_or_bottom_side_is_a_warning() {
    let f = "fn f(values: f64...) -> (s: f64) {\n    s = 0.0\n}";
    assert_eq!(with(f, "terminals {\n    top 5\n    top 2 values\n}"), ["LC5014"]);
    assert_eq!(with(f, "terminals {\n    top 5\n    bottom 2 values\n}"), ["LC5014"]);
    assert_eq!(with(f, "terminals {\n    left 2 values\n}"), NOTHING);
}

/// The diagnostics (file, line of the span, code) of a library of several files and a manifest.
fn judged_with_manifest(manifest: &str, files: &[(&str, &str)]) -> Vec<(String, u32, &'static str)> {
    let mut names = Interner::new();
    let files = files
        .iter()
        .map(|(shown, text)| SourceFile {
            shown: (*shown).to_owned(),
            content: Content::Bytes(Cow::Owned(format!("labcraft 1\n\nuse core\n\n{text}\n").into_bytes())),
        })
        .collect();
    let source =
        LibrarySource { files, manifest: Some(Ok(manifest.to_owned())), ..LibrarySource::new(String::new(), String::new(), Origin::Project) };
    let mut report = check(source, &Nothing, &mut names, &Limits::default()).report;
    report.finish();
    report
        .diagnostics()
        .iter()
        .map(|diagnostic| (diagnostic.file.clone(), diagnostic.span.map_or(0, |span| span.start.line), diagnostic.code().as_str()))
        .collect()
}

#[test]
fn a_mask_outline_that_breaks_a_guard_is_said_once_in_the_manifest_on_its_item() {
    // Line 1 `[mask]`, line 2 `outline = '''`, line 3 the item: `zz` names no terminal of any function (11.4, guards).
    // Both functions break it; the item is said once whatever the number of functions (11.4).
    let manifest = "[mask]\noutline = '''\npath (0, 0) (w, zz) (w, h) (0, h)\n'''\n";
    let f = "fn f(a: f64) -> (y: f64) {\n    y = a\n}";
    let g = "fn g(a: f64) -> (y: f64) {\n    y = a\n}";
    assert_eq!(judged_with_manifest(manifest, &[("f.lcf", f), ("g.lcf", g)]), [("labcraft.toml".to_owned(), 3, "LC5017")]);
}

#[test]
fn a_function_with_its_own_outline_is_not_judged_against_the_mask_outline() {
    let manifest = "[mask]\noutline = '''\npath (0, 0) (w, zz) (w, h) (0, h)\n'''\n";
    let own = "fn f(a: f64) -> (y: f64) {\n    y = a\n}\n\noutline {\n    template block\n}";
    assert_eq!(judged_with_manifest(manifest, &[("f.lcf", own)]), []);
}

#[test]
fn a_native_function_with_an_outline_that_names_no_terminal_is_a_warning_on_its_item() {
    // `zz` names no terminal of `nat` (11.4, guards); an `extern` is judged as a function is (spec 7.2).
    let nat = "extern rust(\"k\") fn nat(x: f64) -> (y: f64, err: error)\n\noutline {\n    path (0, 0) (w, zz) (w, h) (0, h)\n}";
    assert_eq!(judged_files(&[("nat.lcf", nat)]), [("nat.lcf".to_owned(), "LC5017")]);
}

#[test]
fn a_native_function_under_a_mask_outline_that_breaks_a_guard_is_said_once_in_the_manifest() {
    // The mask outline of the library applies to the natives too (11.3): `zz` names no terminal of `nat` or `nat2`, so
    // the item is said once in `labcraft.toml` (line 3), whatever the number of native functions.
    let manifest = "[mask]\noutline = '''\npath (0, 0) (w, zz) (w, h) (0, h)\n'''\n";
    let nat = "extern rust(\"k\") fn nat(x: f64) -> (y: f64, err: error)";
    let nat2 = "extern rust(\"k\") fn nat2(x: f64) -> (y: f64, err: error)";
    assert_eq!(judged_with_manifest(manifest, &[("nat.lcf", nat), ("nat2.lcf", nat2)]), [("labcraft.toml".to_owned(), 3, "LC5017")]);
}

// The arguments and the direction of an element, against the table of the kinds (10).

/// Inputs `on`, `level`, `m` and `e`, outputs `ok`, `shown`, `grid` and `err`: one of each type that a kind shows.
const KINDS_FUNCTION: &str = "fn f(m: [f64; 2], on: bool, level: f64 = 1.0, e: error = none) -> (ok: bool, shown: f64, grid: [f64; 2], err: error) {\n    ok = on\n    shown = level\n    grid = m\n    err = e\n}";

fn element(panel: &str) -> Vec<&'static str> {
    with(KINDS_FUNCTION, &format!("panel {{\n{panel}\n}}"))
}

/// The full text of the file as `judged` reads it, and what it said, with its fixes.
fn said_with_fixes(text: &str) -> (String, Vec<labcraft_types::Diagnostic>) {
    let mut names = Interner::new();
    let text = format!("labcraft 1\n\nuse core\n\n{text}\n");
    let file = SourceFile { shown: "f.lcf".to_owned(), content: Content::Bytes(Cow::Owned(text.clone().into_bytes())) };
    let source = LibrarySource { files: vec![file], ..LibrarySource::new(String::new(), String::new(), Origin::Project) };
    let mut report = check(source, &Nothing, &mut names, &Limits::default()).report;
    report.finish();
    (text, report.diagnostics().to_vec())
}

/// The text after an edit, whose columns count the code points of the file from 1 (`Position`).
fn edited(text: &str, edit: &labcraft_types::Edit) -> String {
    let offset = |position: labcraft_types::Position| {
        let line_start: usize = text.split_inclusive('\n').take(position.line as usize - 1).map(str::len).sum();
        let rest = text.get(line_start..).unwrap_or_default();
        line_start + rest.char_indices().nth(position.column as usize - 1).map_or(rest.len(), |(index, _)| index)
    };
    let (start, end) = (offset(edit.span.start), offset(edit.span.end));
    format!("{}{}{}", text.get(..start).unwrap_or_default(), edit.text, text.get(end..).unwrap_or_default())
}

#[test]
fn a_kind_that_is_no_control_has_no_control() {
    assert_eq!(element("    control on: led"), ["LC5020"]);
    assert_eq!(element("    control level: chart"), ["LC5020"]);
    assert_eq!(element("    control m: graph"), ["LC5020"]);
    assert_eq!(element("    control e: error"), ["LC5020"]);
    assert_eq!(element("    control level: led"), ["LC5011", "LC5020"], "the type is its own mistake");
}

#[test]
fn a_button_is_no_indicator() {
    assert_eq!(element("    indicator ok: button"), ["LC5020"]);
    let said = judged(&format!("{KINDS_FUNCTION}\n\npanel {{\n    indicator ok: button\n}}"));
    assert!(said[0].1.contains("button") && said[0].1.contains("ok") && said[0].1.contains("indicator"), "{}", said[0].1);
}

#[test]
fn a_kind_goes_in_the_direction_it_takes() {
    assert_eq!(element("    control on: button\n    control on: switch"), ["LC5001"], "twice is the name, nothing of the direction");
    for panel in [
        "    control on: button",
        "    control on: switch",
        "    control level: numeric",
        "    control on: dropdown(default: nope)",
        "    indicator ok: switch",
        "    indicator ok: led",
        "    indicator shown: numeric",
        "    indicator shown: chart",
        "    indicator grid: graph",
        "    indicator err: error",
        "    control level: numeric\n    indicator ok: led",
    ] {
        let said = element(panel);
        assert!(!said.contains(&"LC5020"), "{panel}: {said:?}");
    }
    assert_eq!(element("    control on: switch\n    indicator ok: switch\n    indicator grid: graph\n    indicator err: error"), NOTHING);
    // The kind dropdown takes both: an input that is no enumeration is `LC5011`, and no direction.
    assert_eq!(element("    indicator ok: dropdown"), ["LC5011"]);
}

#[test]
fn an_unknown_kind_has_no_direction_and_no_argument_judged() {
    assert_eq!(element("    indicator shown: gauge"), ["LC5003"]);
    assert_eq!(element("    control level: gauge(mode: x, history: 0, format: 5, 7, label: 1)"), ["LC5003"], "it takes any argument");
    assert_eq!(element("    indicator shown: dial(mode: x, mode: y, history: 0)"), ["LC5003"]);
    assert_eq!(element("    control on: led_bar"), ["LC5003"], "no kind of this name, so no direction");
    let said = judged(&format!("{KINDS_FUNCTION}\n\npanel {{\n    indicator shown: gauge\n}}"));
    assert_eq!(said.len(), 1);
    for kind in ["numeric", "text_box", "button", "switch", "dropdown", "led", "chart", "graph", "error"] {
        assert!(said[0].1.contains(&format!("`{kind}`")), "the message lists `{kind}`: {}", said[0].1);
    }
    assert!(said[0].1.contains("gauge") && !said[0].1.contains("M0"), "{}", said[0].1);
}

#[test]
fn an_argument_that_the_kind_does_not_take_is_a_warning() {
    assert_eq!(element("    control level: numeric(history: 10)"), ["LC5021"]);
    assert_eq!(element("    indicator ok: led(format: \"d\")"), ["LC5021"]);
    assert_eq!(element("    control on: button(history: 3)"), ["LC5021"]);
    assert_eq!(element("    control on: switch(format: \"d\")"), ["LC5021"]);
    assert_eq!(element("    indicator shown: chart(format: \".3\")"), ["LC5021"], "a chart takes `history:`, not `format:`");
    assert_eq!(element("    indicator shown: numeric(max: 10)"), ["LC5021"], "an argument of another version");
    assert_eq!(element("    control level: numeric(label: \"Level\", format: \".3\")"), NOTHING);
    assert_eq!(element("    indicator shown: chart(label: \"Level\", history: 100)"), NOTHING);
    assert_eq!(element("    control on: button(label: \"Stop\", mode: held)"), NOTHING);
    let said = judged(&format!("{KINDS_FUNCTION}\n\npanel {{\n    control level: numeric(history: 10)\n}}"));
    assert!(said[0].1.contains("history") && said[0].1.contains("numeric"), "{}", said[0].1);
}

#[test]
fn a_positional_argument_and_an_after_are_warned() {
    assert_eq!(element("    control level: numeric(5)"), ["LC5021"]);
    assert_eq!(element("    control level: numeric(\"Level\")"), ["LC5021"]);
    assert_eq!(element("    control level: numeric(after: level)"), ["LC5021"], "what it shows has no order");
    assert_eq!(element("    control level: numeric(5, label: \"a\")"), ["LC5021"]);
}

#[test]
fn an_argument_given_twice_is_warned_but_default_and_mode() {
    assert_eq!(element("    control level: numeric(label: \"a\", label: \"b\")"), ["LC5021"], "the second");
    assert_eq!(element("    indicator shown: chart(history: 10, history: 20)"), ["LC5021"]);
    assert_eq!(element("    control level: numeric(label: \"a\", format: \".3\", label: \"b\", format: \"d\")"), ["LC5021", "LC5021"]);
    // `default:` twice is `LC5012` of the types; `mode:` twice is `LC5022`: neither is this warning.
    let twice = element("    control on: button(default: false, default: true)");
    assert!(!twice.contains(&"LC5021"), "{twice:?}");
    assert_eq!(element("    control on: button(mode: held, mode: held)"), ["LC5022"]);
}

#[test]
fn a_label_is_a_text() {
    assert_eq!(element("    control level: numeric(label: \"Level\")"), NOTHING);
    assert_eq!(element("    control level: numeric(label: 5)"), ["LC5021"]);
    assert_eq!(element("    control level: numeric(label: level)"), ["LC5021"]);
    assert_eq!(element("    control level: numeric(label: true)"), ["LC5021"]);
    assert_eq!(element("    indicator ok: led(label: 1.5 V)"), ["LC5021"]);
}

#[test]
fn a_history_is_an_integer_from_1_to_100000_without_a_unit() {
    let history = |value: &str| element(&format!("    indicator shown: chart(history: {value})"));
    for good in ["1", "500", "100000"] {
        assert_eq!(history(good), NOTHING, "{good}");
    }
    for bad in ["0", "100001", "-1", "1.5", "5 ms", "5.0", "\"5\"", "true", "level"] {
        assert_eq!(history(bad), ["LC5021"], "{bad}");
    }
}

#[test]
fn a_format_is_a_format_of_a_field_of_string_format() {
    let format = |value: &str| element(&format!("    control level: numeric(format: {value})"));
    assert_eq!(format("\".3\""), NOTHING);
    assert_eq!(format("\"+.2e\""), NOTHING);
    assert_eq!(format("\"08.3f\""), NOTHING);
    for bad in ["5", "level", "true", "\".3.4\"", "\"w\"", "\".3 nonsense\"", "\"%\""] {
        assert_eq!(format(bad), ["LC5021"], "{bad}");
    }
}

#[test]
fn a_mode_is_one_of_three_words() {
    let mode = |value: &str| element(&format!("    control on: button(mode: {value})"));
    for good in ["latched", "held", "released"] {
        assert_eq!(mode(good), NOTHING, "{good}");
    }
    for bad in ["pressed", "toggle", "5", "true", "\"held\"", "\"latched\"", "Held", "held.x"] {
        assert_eq!(mode(bad), ["LC5022"], "{bad}");
    }
    assert_eq!(element("    control on: button(mode: held, mode: released)"), ["LC5022"], "twice");
    assert_eq!(element("    control on: button(mode: wrong, mode: held)"), ["LC5022", "LC5022"], "the first is wrong, the second is twice");
}

#[test]
fn a_mode_is_the_argument_of_a_button_only() {
    for kind in ["switch", "text_box"] {
        let panel = format!("    control on: {kind}(mode: held)");
        let said = element(&panel);
        assert!(said.contains(&"LC5022") && !said.contains(&"LC5021"), "{kind}: {said:?}");
    }
    assert_eq!(element("    control level: numeric(mode: held)"), ["LC5022"]);
    assert_eq!(element("    indicator ok: led(mode: latched)"), ["LC5022"]);
    assert_eq!(element("    indicator shown: chart(mode: held)"), ["LC5022"]);
    // A mode that is no word on a kind that takes none says that the kind takes none, not the fix of a word.
    let (_, said) = said_with_fixes(&format!("{KINDS_FUNCTION}\n\npanel {{\n    control level: numeric(mode: nope)\n}}"));
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].message.contains("button") && said[0].fixes.is_empty(), "{:?}", said[0]);
}

#[test]
fn the_fix_of_a_mode_writes_the_nearest_word() {
    for (written, nearest) in
        [("hold", "held"), ("helld", "held"), ("latch", "latched"), ("release", "released"), ("Latched", "latched"), ("\"held\"", "held")]
    {
        let program = format!("{KINDS_FUNCTION}\n\npanel {{\n    control on: button(mode: {written})\n}}");
        let (text, said) = said_with_fixes(&program);
        assert_eq!(said.len(), 1, "{written}: {said:?}");
        assert_eq!(said[0].code().as_str(), "LC5022");
        let fix = &said[0].fixes[0];
        assert!(fix.title.contains(&format!("mode: {nearest}")), "{written}: {}", fix.title);
        assert_eq!(fix.edits.len(), 1, "{written}");
        assert_eq!(fix.edits[0].text, nearest, "{written}");
        // Applied, it says the word, and the file has no `LC5022` left.
        let fixed = edited(&text, &fix.edits[0]);
        assert!(fixed.contains(&format!("button(mode: {nearest})")), "{written}: {fixed}");
        let (_, again) = said_with_fixes(fixed.trim_start_matches("labcraft 1\n\nuse core\n\n").trim_end());
        assert!(again.iter().all(|diagnostic| diagnostic.code().as_str() != "LC5022"), "{written}: {again:?}");
    }
}

#[test]
fn a_mode_of_no_word_has_a_fix_for_a_value_that_is_no_word_at_all() {
    // No text to compare: the nearest word to an empty text is the shortest (`held`), whatever the value is. The fix writes a word.
    let (text, said) = said_with_fixes(&format!("{KINDS_FUNCTION}\n\npanel {{\n    control on: button(mode: 5)\n}}"));
    let written = &said[0].fixes[0].edits[0].text;
    assert!(labcraft_types::panel::Press::WORDS.contains(&written.as_str()), "{written}");
    assert!(edited(&text, &said[0].fixes[0].edits[0]).contains(&format!("button(mode: {written})")));
}

#[test]
fn the_warning_and_the_error_of_an_argument_are_on_the_argument() {
    let (_, said) =
        said_with_fixes(&format!("{KINDS_FUNCTION}\n\npanel {{\n    control level: numeric(history: 10)\n    control on: button(mode: nope)\n}}"));
    assert_eq!(said.iter().map(|d| d.code().as_str()).collect::<Vec<_>>(), ["LC5021", "LC5022"]);
    // Line 1 `labcraft 1`, 2 empty, 3 `use core`, 4 empty, the function takes 6 lines, 11 empty, 12 `panel {`: the elements are 13 and 14.
    assert_eq!(said[0].span.map(|span| span.start.line), Some(13));
    assert_eq!(said[1].span.map(|span| span.start.line), Some(14));
    let column = |d: &labcraft_types::Diagnostic| d.span.map(|span| span.start.column);
    assert!(column(&said[0]) > Some(5), "after the name of the kind, on the argument: {:?}", said[0].span);
}

#[test]
fn an_item_of_the_panel_cannot_take_the_name_of_an_element_parameter() {
    // 10.1: the parameter names an element of the caller, and one name is one element.
    let function = "use ui\n\nfn f(stop: element bool) -> (x: bool) {\n    x = ui.get(stop)\n}";
    assert_eq!(with(function, "panel {\n    control stop: button\n}"), ["LC5001"]);
    assert_eq!(with(function, "panel {\n    control other: button\n}"), [] as [&str; 0]);
}

// The layout: elements of the panel (11.5).

/// A function with a panel of two elements, then the entries.
fn layout_of_elements(entries: &str) -> Vec<&'static str> {
    with(
        "fn f(a: f64, b: f64) -> (y: f64) {\n    y = a\n}",
        &format!("panel {{\n    control a: numeric\n    indicator y: chart\n}}\n\nlayout {{\n{entries}\n}}"),
    )
}

#[test]
fn an_element_entry_names_an_element_of_the_panel() {
    for entry in ["element a at (0, 0)", "element y at (-8, 1_000_000) size (480, 240)", "element y at (0, 0) size (1, 1)"] {
        assert_eq!(layout_of_elements(entry), NOTHING, "{entry}");
    }
    // An input with no element, a name the file gives nothing, and the function are no elements of the panel.
    for entry in ["element b at (0, 0)", "element nowhere at (0, 0)", "element f at (0, 0)"] {
        assert_eq!(layout_of_elements(entry), ["LC5004"], "{entry}");
    }
}

#[test]
fn an_element_has_one_entry() {
    assert_eq!(layout_of_elements("element y at (0, 0)\nelement y at (0, 8) size (8, 8)"), ["LC5007"]);
}

#[test]
fn the_place_of_an_element_is_a_coordinate_and_its_size_is_above_zero() {
    for entry in ["element y at (1.5, 0)", "element y at (0, 1000001)", "element y at (0, 0) size (0x10, 8)", "element y at (0, 0) size (8, 1000001)"]
    {
        assert_eq!(layout_of_elements(entry), ["LC5005"], "{entry}");
    }
    for size in ["(0, 8)", "(8, -0)", "(-8, 8)"] {
        assert_eq!(layout_of_elements(&format!("element y at (0, 0) size {size}")), ["LC5005"], "{size}");
    }
    assert_eq!(layout_of_elements("element y at (0, 0) size (0, -1)"), ["LC5005", "LC5005"]);
}

#[test]
fn a_container_is_kept_for_later() {
    for item in ["stack vertical { a y }", "grid 2 x 1", "tabs {\n}", "group"] {
        assert_eq!(layout_of_elements(item), ["LC4006"], "{item}");
    }
}

#[test]
fn an_extern_has_no_place_for_its_elements() {
    let function = "extern rust(crate: \"c\", function: \"f\")\nfn f(a: f64) -> (err: error)";
    assert_eq!(with(function, "panel {\n    control a: numeric\n}\n\nlayout {\n    element a at (0, 0)\n}"), ["LC5004"]);
    // A container is kept for later there too, and `fmt` leaves it.
    assert_eq!(with(function, "layout {\n    stack { a }\n}"), ["LC4006"]);
}
