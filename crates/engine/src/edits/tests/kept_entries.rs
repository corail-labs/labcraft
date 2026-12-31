//! What a `wire` entry of `layout` names once a command has drawn or removed another wire of its value to its node (commands.md 9.1, "Each wire
//! keeps its route"), and what becomes of a route of many points. The entries expected are worked out by hand from that rule and from spec 11:
//! `x = y` gives the wire of `y` a second name, and of several wires, an entry without an input designates the one that reaches an input without
//! a name.

use labcraft_types::{Interner, Limits};
use serde_json::{Value, json};

use super::{ok, session, text};

/// `h` is a second name of the wire of `x`, which enters `t`: the entry names that wire, the only one from `x` to `t`.
const ENTERS: &str = "labcraft 1

use core

fn h(x: f64, ok: bool) -> (y: f64) {
    t = match ok {
        true => {
            h = x
            d = core.neg(h)
            n = core.abs(h)
            yield n
        }
        false => yield 2.0
    }
    y = core.abs(t)
}

layout {
    wire x -> t via (8, 8)
}
";

/// As [`ENTERS`], without the second name.
const ENTERS_BY_ITS_NAME: &str = "labcraft 1

use core

fn h(x: f64, ok: bool) -> (y: f64) {
    t = match ok {
        true => {
            d = core.neg(x)
            n = core.abs(x)
            yield n
        }
        false => yield 2.0
    }
    y = core.abs(t)
}

layout {
    wire x -> t via (8, 8)
}
";

/// As [`ENTERS`], with a node outside that can read `h`.
const READ_OUTSIDE: &str = "labcraft 1

use core

fn h(x: f64, ok: bool) -> (y: f64) {
    t = match ok {
        true => {
            h = x
            n = core.abs(h)
            yield n
        }
        false => yield 2.0
    }
    p = core.add(t, 1.0)
    y = p
}

layout {
    wire x -> t via (8, 8)
}
";

/// The arm yields `h` too: of the two wires from `x` to `t`, the entry names the one of the `yield`.
const YIELDS: &str = "labcraft 1

use core

fn h(x: f64, ok: bool) -> (y: f64) {
    t, u = match ok {
        true => {
            h = x
            n = core.abs(h)
            yield (n, h)
        }
        false => yield (2.0, 1.0)
    }
    p = core.add(t, u)
    y = p
}

layout {
    wire x -> t via (8, 8)
}
";

/// `h` is a second name of `x` outside, and the arm reads it: the wire of `x` enters `t` by both names.
const NAMED_OUTSIDE: &str = "labcraft 1

use core

fn h(x: f64, ok: bool) -> (y: f64) {
    h = x
    t = match ok {
        true => {
            n = core.abs(h)
            yield n
        }
        false => yield 2.0
    }
    p = core.add(t, 1.0)
    y = p
}

layout {
    wire x -> t via (8, 8)
}
";

/// `k` is the value of a field, not a second name of `s`, and `k2` is a second name of `k`.
const FIELD: &str = "labcraft 1

use core

fn h(s: Step, ok: bool) -> (y: f64) {
    k = s.low
    t = match ok {
        true => {
            k2 = k
            n = core.abs(k2)
            yield n
        }
        false => yield 2.0
    }
    p = core.add(t, 1.0)
    y = p
}

layout {
    wire k -> t via (8, 8)
}
";

/// `g` is a second name of the `h` outside `u`. Another `h`, that of the arm of `u`, enters `t` as well (R-3).
const HIDDEN: &str = "labcraft 1

use core

fn h(x: f64, ok: bool) -> (y: f64) {
    h = x
    g = h
    u = match ok {
        true => {
            h = core.abs(1.0)
            t = match ok {
                true => {
                    g2 = g
                    n = core.add(g2, h)
                    yield n
                }
                false => yield 3.0
            }
            yield t
        }
        false => yield 2.0
    }
    y = u
}

layout {
    wire g -> t via (8, 8)
}
";

/// The two arms of `t` bind `h`, a second name of `x` in one and of `z` in the other. The structures before `t` hold bodies too, one with an
/// `h` of its own.
const TWO_BODIES: &str = "labcraft 1

use core

fn h(x: f64, z: f64, ok: bool) -> (y: f64) {
    a = match ok {
        true => {
            b = match ok {
                true => {
                    h = core.abs(1.0)
                    yield h
                }
                false => yield 3.0
            }
            yield b
        }
        false => yield 4.0
    }
    t, u = match ok {
        true => {
            h = x
            n = core.abs(h)
            yield (n, 1.0)
        }
        false => {
            h = z
            n = core.neg(h)
            yield (n, 2.0)
        }
    }
    p = core.add(t, u)
    q = core.add(a, p)
    y = q
}

layout {
    wire x -> t via (8, 8)
    wire z -> t via (16, 16)
}
";

/// Two nodes have the name `t`, and `x` enters the first.
const TWO_NODES: &str = "labcraft 1

use core

fn h(x: f64, ok: bool) -> (y: f64, z: f64) {
    y = match ok {
        true => {
            t = match ok {
                true => {
                    h = x
                    d = core.neg(h)
                    n = core.abs(h)
                    yield n
                }
                false => yield 2.0
            }
            yield t
        }
        false => yield 0.0
    }
    z = match ok {
        true => {
            t = core.abs(1.0)
            yield t
        }
        false => yield 1.0
    }
}

layout {
    wire x -> t via (8, 8)
}
";

/// `x` and its second name `h`, before an array whose second element is a constant.
const ARRAY: &str = "labcraft 1

fn h(x: f64) -> (y: [f64]) {
    h2 = x
    p = [x, 1.0]
    y = p
}

layout {
    wire x -> p via (8, 8)
}
";

/// `p` reads `x` by its second name alone.
const SECOND_NAME_ALONE: &str = "labcraft 1

use core

fn h(x: f64) -> (y: f64) {
    h = x
    p = core.add(h, 1.0)
    y = p
}

layout {
    wire x -> p via (8, 8)
}
";

/// The first bound of a range is `s`, whose second name is `h`.
const RANGE: &str = "labcraft 1

fn h(s: i64, b: i64) -> (y: i64) {
    h = s
    n = for i in s..b {
        last i
    }
    y = n
}

layout {
    wire s -> n via (8, 8)
}
";

/// `g` stands before `s` in the text, by its name (spec 5.2). Once an arm of `t` yields `s`, it stands after it.
const BEFORE_ITS_SOURCE: &str = "labcraft 1

use core

fn h(x: f64, c: bool) -> (y: f64, w: f64) {
    g = loop {
        t = match c {
            true => {
                n = core.abs(x)
                yield n
            }
            false => yield 2.0
        }
        last t
        until c
    }
    s = match c {
        true => {
            q = core.abs(1.0)
            yield q
        }
        false => yield 3.0
    }
    w = core.abs(g)
    y = core.abs(s)
}

layout {
    wire c -> t via (8, 8) (8, 40)
}
";

/// The loop stands before `m` by the name of its carry, and after it without the carry, whose readers then read `x`.
const CARRIED: &str = "labcraft 1

use core

fn h(x: f64, c: bool) -> (y: f64, w: f64) {
    a, z = loop carry a = x {
        t = match c {
            true => {
                n = core.abs(x)
                yield n
            }
            false => yield a
        }
        next a = t
        last t
        until c
    }
    m = match c {
        true => {
            q = core.abs(1.0)
            yield q
        }
        false => yield 3.0
    }
    w = core.abs(m)
    y = core.abs(z)
}

layout {
    wire x -> t via (8, 8) (8, 40)
}
";

/// `err` is an input, an output and the node that gives the output. `e` is a second name of the input (R-2).
const OUTPUT_OF_AN_INPUT: &str = "labcraft 1

use time

fn h(err: error, other: error) -> (err: error) {
    e = err
    err = time.wait(1 s, err: e)
}

layout {
    wire e -> err via (8, 8) (8, 40)
}
";

/// `c` is an input, which selects the arm of `#m`, and an output, which a node gives.
const SELECTOR_OF_ITS_OUTPUT: &str = "labcraft 1

use core

fn h(c: bool) -> (c: bool) {
    c = core.not(true)
    #m: _ = match c {
        true => {
        }
        false => {
        }
    }
}

layout {
    wire c -> #m.0 via (8, 8) (8, 40)
}
";

/// The input `n` has a second name, `b`, and so has `w`: the output `n`.
const OUTPUT_AT_THE_EDGE: &str = "labcraft 1

use core

fn h(n: f64, c: bool) -> (n: f64, y: f64) {
    b = n
    t = match c {
        true => {
            j = core.abs(1.0)
            k = core.abs(n)
            q = core.add(j, k)
            yield q
        }
        false => yield 2.0
    }
    w = core.neg(b)
    y = core.abs(t)
    n = w
}

layout {
    wire n -> t.n via (16, 8) (16, 40)
}
";

/// The points of the long routes: 64 copies are over the 4 MiB of `--max-file-size`.
const MANY: usize = 20_000;
/// A text longer than this is given by its size.
const LONG: usize = 10_000;

/// A command on `h.lcf`: its answer, and the file before and after it.
struct Done {
    command: String,
    /// What the command said when it was refused.
    refused: Option<String>,
    before: String,
    after: String,
}

fn run(before: &str, id: &str, mut params: Value) -> Done {
    let (mut session, memory) = session();
    memory.put("/p/Step.lct", "labcraft 1\n\ntype Step = struct { low: f64 }\n");
    memory.put("/p/h.lcf", before);
    params["file"] = json!("h.lcf");
    let refused = session.execute(id, &params).err().map(|error| format!("{}: {}", error.code, error.message));
    Done { command: format!("{id} {params}"), refused, before: before.to_owned(), after: text(&memory, "/p/h.lcf") }
}

impl Done {
    /// The command, its answer and the file after it.
    fn shown(&self) -> String {
        let size = |text: &str| format!("{} bytes, {} entries", text.len(), entries(text).len());
        let file = if self.after.len() > LONG { format!("{}, then {}", size(&self.before), size(&self.after)) } else { self.after.clone() };
        format!("{}\nrefused: {:?}\n{file}\n", self.command, self.refused)
    }

    /// Whether the command was written and leaves these entries, which `check` finds right once the holes are filled.
    fn leaves(&self, expected: &[&str]) -> bool {
        self.refused.is_none() && entries(&self.after) == expected && check(&self.after.replace('?', "0.0")).is_empty()
    }
}

/// The `wire` entries of a text, in its order.
fn entries(text: &str) -> Vec<&str> {
    text.lines().filter_map(|line| line.strip_prefix("    ")).filter(|line| line.starts_with("wire ")).collect()
}

/// What `check` says of `h.lcf` with this text, each code with its message.
pub(super) fn check(program: &str) -> Vec<String> {
    let (mut session, memory) = session();
    memory.put("/p/Step.lct", "labcraft 1\n\ntype Step = struct { low: f64 }\n");
    memory.put("/p/h.lcf", program);
    let report = ok(&mut session, "library.check", json!({}));
    let found = report["diagnostics"].as_array().into_iter().flatten().filter(|found| found["file"] == "h.lcf");
    found.map(|found| format!("{}: {}", found["code"].as_str().unwrap_or_default(), found["message"])).collect()
}

/// A route of `count` points of 11 bytes each, with the space before them.
fn route(count: usize) -> String {
    (0..count).map(|at| format!(" ({}, {})", 105 + at % 100, 113 + at / 100)).collect()
}

/// `x` in `places` places of one `string.concat`, with these entries. The terminal and the node are fixed, so that a wire more moves neither.
fn concat(places: usize, wires: &str) -> String {
    format!(
        "labcraft 1\n\nuse string\n\nfn h(x: string) -> (y: string) {{\n    p = string.concat({})\n    y = p\n}}\n\nlayout {{\n    input x at 104\n    \
         node p at (400, 40)\n{wires}}}\n",
        vec!["x"; places].join(", ")
    )
}

/// `x` in 64 places of `p`, one entry for all of them.
fn one_route(count: usize) -> String {
    concat(64, &format!("    wire x -> p via{}\n", route(count)))
}

/// `x` in one more place of `p`: the entry of [`one_route`] would name 65 wires, and named 64.
fn one_place_more(count: usize) -> Done {
    run(&one_route(count), "wire.connect", json!({ "from": "x", "to": "p.parts.64" }))
}

/// Each value in 64 places of the `t` of `z`, with an entry of so many points for all of them. The node `b`, which reads the values, stands
/// beside a structure named `t`, on line 9, or is in it.
fn beside_a_structure(routes: &[(&str, usize)], inside: bool, wires: &str) -> String {
    let values: Vec<&str> = routes.iter().map(|(value, _)| *value).collect();
    let params: String = values.iter().map(|value| format!("{value}: string, ")).collect();
    let places = values.iter().flat_map(|value| [*value; 64]).collect::<Vec<_>>().join(", ");
    let node = format!("b = string.concat({})\n", values.join(", "));
    let (out, within) = if inside { (String::new(), format!("                    {node}")) } else { (format!("            {node}"), String::new()) };
    format!(
        "labcraft 1

use string

fn h({params}ok: bool) -> (y: string, z: string) {{
    y = match ok {{
        true => {{
{out}            t = match ok {{
                true => {{
{within}                    g = string.concat(\"a\", \"b\")
                    yield g
                }}
                false => yield \"c\"
            }}
            yield t
        }}
        false => yield \"d\"
    }}
    z = match ok {{
        true => {{
            t = string.concat({places})
            yield t
        }}
        false => yield \"e\"
    }}
}}

layout {{
{wires}}}
"
    )
}

/// One entry for the 64 places of each value.
fn routes_to_t(routes: &[(&str, usize)]) -> String {
    routes.iter().map(|(value, count)| format!("    wire {value} -> t via{}\n", route(*count))).collect()
}

/// `b` goes into the structure `t`, and so do the values: the entries of [`beside_a_structure`] no longer tell their wires from the new ones.
fn into_the_structure(routes: &[(&str, usize)]) -> Done {
    let before = beside_a_structure(routes, false, &routes_to_t(routes));
    run(&before, "node.reframe", json!({ "nodes": ["b"], "inside": "@9", "arm": "true" }))
}

/// An entry for each of the 64 places of `value`, by the place in `node.parts` of the first.
fn one_for_each_place(value: &str, node: &str, first: usize, count: usize) -> Vec<String> {
    (first..first + 64).map(|at| format!("wire {value} -> {node}.parts.{at} via{}", route(count))).collect()
}

/// The programs are in canonical form, and `check` finds nothing in them.
#[test]
fn the_programs_are_right() {
    let long = |count: usize| beside_a_structure(&[("x", count)], false, &routes_to_t(&[("x", count)]));
    let mut wrong = Vec::new();
    for (name, program) in [
        ("ENTERS", ENTERS.to_owned()),
        ("ENTERS_BY_ITS_NAME", ENTERS_BY_ITS_NAME.to_owned()),
        ("READ_OUTSIDE", READ_OUTSIDE.to_owned()),
        ("YIELDS", YIELDS.to_owned()),
        ("NAMED_OUTSIDE", NAMED_OUTSIDE.to_owned()),
        ("FIELD", FIELD.to_owned()),
        ("HIDDEN", HIDDEN.to_owned()),
        ("TWO_BODIES", TWO_BODIES.to_owned()),
        ("TWO_NODES", TWO_NODES.to_owned()),
        ("ARRAY", ARRAY.to_owned()),
        ("SECOND_NAME_ALONE", SECOND_NAME_ALONE.to_owned()),
        ("RANGE", RANGE.to_owned()),
        ("BEFORE_ITS_SOURCE", BEFORE_ITS_SOURCE.to_owned()),
        ("CARRIED", CARRIED.to_owned()),
        ("OUTPUT_OF_AN_INPUT", OUTPUT_OF_AN_INPUT.to_owned()),
        ("SELECTOR_OF_ITS_OUTPUT", SELECTOR_OF_ITS_OUTPUT.to_owned()),
        ("OUTPUT_AT_THE_EDGE", OUTPUT_AT_THE_EDGE.to_owned()),
        ("one_route(3)", one_route(3)),
        ("one_route(MANY)", one_route(MANY)),
        ("beside_a_structure(3)", long(3)),
        ("beside_a_structure(MANY)", long(MANY)),
    ] {
        let canonical = labcraft_format::format(program.as_bytes(), &mut Interner::default(), &Limits::default()).text.as_ref() == Some(&program);
        let found = check(&program);
        if !canonical || !found.is_empty() {
            wrong.push(format!("{name}: canonical {canonical}, check {found:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// `d` leaves the arm, which then yields `h` too: a second wire from `x` to `t`, to an input without a name. The entry named the wire that enters
/// `t`, so it takes the input of that wire, as `e -> m` becomes `e -> m.e` in commands.md 9.1.
#[test]
fn an_entry_names_its_input_once_a_node_moved_makes_the_arm_yield_a_second_name() {
    let done = run(ENTERS, "node.reframe", json!({ "nodes": ["d"] }));
    assert!(done.leaves(&["wire x -> t.x via (8, 8)"]), "the entry names another wire\n{}", done.shown());
}

/// The entry takes its input also beside another node named `t`, where the wire alone tells which of the two the entry means.
#[test]
fn an_entry_to_one_of_two_nodes_of_a_name_names_its_input_once_the_arm_yields_a_second_name() {
    let done = run(TWO_NODES, "node.reframe", json!({ "nodes": ["d"], "inside": "y", "arm": "true" }));
    assert!(done.leaves(&["wire x -> t.x via (8, 8)"]), "the entry names another wire\n{}", done.shown());
}

/// The entry takes its input also when a wire to a node outside, or a new output of the structure, makes the arm yield `h`.
#[test]
fn an_entry_names_its_input_once_another_command_makes_the_arm_yield_a_second_name() {
    let mut wrong = Vec::new();
    for (id, params) in [
        ("wire.connect", json!({ "from": "h", "to": "p.b", "replace": true })),
        ("structure.add_yield", json!({ "structure": "t", "arm": "true", "value": "h" })),
    ] {
        let done = run(READ_OUTSIDE, id, params);
        if !done.leaves(&["wire x -> t.x via (8, 8)"]) {
            wrong.push(done.shown());
        }
    }
    assert!(wrong.is_empty(), "the entry names another wire: {} of 2 commands\n{}", wrong.len(), wrong.join("\n"));
}

/// The reverse: the command removes the `yield` that the entry names, and the wire that enters `t` still joins the two, so the entry goes
/// (commands.md 9.1).
#[test]
fn an_entry_goes_with_the_yield_of_a_second_name() {
    let mut wrong = Vec::new();
    for (id, params) in [
        ("wire.disconnect", json!({ "wire": "h -> u", "arm": "true" })),
        ("wire.connect", json!({ "from": "n", "to": "u", "arm": "true", "replace": true })),
    ] {
        let done = run(YIELDS, id, params);
        if !done.leaves(&[]) {
            wrong.push(done.shown());
        }
    }
    assert!(wrong.is_empty(), "the entry names another wire: {} of 2 commands\n{}", wrong.len(), wrong.join("\n"));
}

/// The input that an entry takes at the edge of a structure has each name of its value (spec 11), and the entry writes its own. The value is the
/// one that crosses there: that of a field, or one whose name another value hides from the structure (R-3).
#[test]
fn an_entry_names_the_edge_by_its_own_name_of_the_value() {
    let by_h = NAMED_OUTSIDE.replace("wire x -> t via", "wire h -> t via");
    let mut wrong = Vec::new();
    for (case, program, arm, value, expected) in [
        ("the first name", NAMED_OUTSIDE, "false", "h", "wire x -> t.x via (8, 8)"),
        ("the second name", by_h.as_str(), "false", "h", "wire h -> t.h via (8, 8)"),
        ("a field", FIELD, "true", "k2", "wire k -> t.k via (8, 8)"),
        ("a name hidden", HIDDEN, "true", "g2", "wire g -> t.g via (8, 8)"),
    ] {
        let done = run(program, "structure.add_yield", json!({ "structure": "t", "arm": arm, "value": value }));
        if !done.leaves(&[expected]) {
            wrong.push(format!("{case}: {}", done.shown()));
        }
    }
    assert!(wrong.is_empty(), "the entry names another wire: {} of 4 cases\n{}", wrong.len(), wrong.join("\n"));
}

/// A name that two bodies bind is two values (R-3): an arm that comes to yield its `h` draws a wire of `x`, or of `z`, and the entry of the other
/// value stays as it was.
#[test]
fn an_entry_follows_the_value_that_a_name_reads_in_its_body() {
    let mut wrong = Vec::new();
    for (arm, expected) in
        [("true", ["wire x -> t.x via (8, 8)", "wire z -> t via (16, 16)"]), ("false", ["wire x -> t via (8, 8)", "wire z -> t.z via (16, 16)"])]
    {
        let done = run(TWO_BODIES, "wire.connect", json!({ "from": "h", "to": "u", "arm": arm, "replace": true }));
        if !done.leaves(&expected) {
            wrong.push(done.shown());
        }
    }
    assert!(wrong.is_empty(), "an entry names another wire: {} of 2 arms\n{}", wrong.len(), wrong.join("\n"));
}

/// The command moves a structure in the text, so that the bodies come in another order there: the entry keeps its wire all the same.
#[test]
fn an_entry_keeps_its_wire_when_a_structure_moves_in_the_text() {
    let mut wrong = Vec::new();
    for (program, id, params, expected) in [
        (BEFORE_ITS_SOURCE, "wire.connect", json!({ "from": "s", "to": "t", "arm": "false", "replace": true }), "wire c -> t via (8, 8) (8, 40)"),
        (BEFORE_ITS_SOURCE, "structure.add_yield", json!({ "structure": "t", "arm": "false", "value": "s" }), "wire c -> t via (8, 8) (8, 40)"),
        (CARRIED, "structure.inline_carry", json!({ "structure": "a", "carry": "a" }), "wire x -> t.x via (8, 8) (8, 40)"),
    ] {
        let done = run(program, id, params);
        let moved = done.after.find(" = match c {\n        true").is_some_and(|at| done.after.find(" = loop").is_some_and(|after| at < after));
        if !moved || done.refused.is_some() || entries(&done.after) != [expected] {
            wrong.push(done.shown());
        }
    }
    assert!(wrong.is_empty(), "no structure moved, or the entry changed its wire: {} of 3 commands\n{}", wrong.len(), wrong.join("\n"));
}

/// The wire that leaves the node `err` for the output is not one of the input `err`: once `other` takes the place of `e`, the entry goes.
#[test]
fn an_entry_goes_though_the_node_gives_an_output_with_the_name_of_its_value() {
    let done = run(OUTPUT_OF_AN_INPUT, "wire.connect", json!({ "from": "other", "to": "err.err", "replace": true }));
    assert!(done.leaves(&[]), "{}", done.shown());
}

/// Once the node is in an arm, `#m` gives the output `c`: the wire that leaves it for the output is not a second selector.
#[test]
fn an_entry_keeps_the_selector_of_a_structure_that_gives_an_output_with_its_name() {
    let done = run(SELECTOR_OF_ITS_OUTPUT, "node.reframe", json!({ "nodes": ["c"], "inside": "#m", "arm": "true" }));
    assert!(done.refused.is_none() && done.after.contains("#m: c = match c {"), "{}", done.shown());
    assert_eq!(entries(&done.after), ["wire c -> #m.0 via (8, 8) (8, 40)"], "{}", done.shown());
    assert_eq!(check(&done.after.replace('?', "false")), Vec::<String>::new(), "{}", done.shown());
}

/// `w`, which is the output `n` too, enters `t` beside the input `n`: `n -> t` names both there, and `n -> t.n` the input, whose name enters.
#[test]
fn an_entry_takes_the_name_of_its_value_at_the_edge() {
    let done = run(OUTPUT_AT_THE_EDGE, "wire.connect", json!({ "from": "w", "to": "j.x", "replace": true }));
    assert!(done.leaves(&["wire n -> t.n via (16, 8) (16, 40)"]), "{}", done.shown());
}

/// An entry to a node that is no structure takes its input too: the place of an element of an array, or the name of a parameter, also when the
/// value reached the node by its second name alone.
#[test]
fn an_entry_to_a_node_names_its_input_once_a_second_name_reaches_another() {
    let mut wrong = Vec::new();
    for (program, from, to, expected) in
        [(ARRAY, "h2", "p.1", "wire x -> p.0 via (8, 8)"), (SECOND_NAME_ALONE, "x", "p.b", "wire x -> p.a via (8, 8)")]
    {
        let done = run(program, "wire.connect", json!({ "from": from, "to": to, "replace": true }));
        if !done.leaves(&[expected]) {
            wrong.push(done.shown());
        }
    }
    assert!(wrong.is_empty(), "the entry names another wire: {} of 2 nodes\n{}", wrong.len(), wrong.join("\n"));
}

/// No entry can name one of two `yield`s of one value (spec 11), whatever the names by which the arms read it: the entry of the first goes.
#[test]
fn an_entry_goes_once_a_second_arm_yields_its_value_by_another_name() {
    let program = NAMED_OUTSIDE.replace("t = match", "t, u = match").replace("yield n", "yield (n, x)").replace("yield 2.0", "yield (2.0, 1.0)");
    let done = run(&program, "wire.connect", json!({ "from": "h", "to": "u", "arm": "false", "replace": true }));
    assert!(done.leaves(&[]), "the entry can name two wires\n{}", done.shown());
}

/// The entry stays when a second name of its value comes to go to the same `yield`, or to give the other bound of a range: the two are one wire
/// (spec 11). One that comes to cross the same edge has a wire of its own, beside which the entry names its input.
#[test]
fn an_entry_stays_when_a_second_name_of_its_value_reaches_the_same_input() {
    let crosses = NAMED_OUTSIDE.replace("    t = match", "    b = core.neg(h)\n    t = match").replace("n = core.abs(h)", "n = core.abs(x)");
    let yielded = NAMED_OUTSIDE.replace("t = match", "t, u = match").replace("yield n", "yield (n, x)").replace("yield 2.0", "yield (2.0, 1.0)");
    let mut wrong = Vec::new();
    for (case, program, id, params, expected) in [
        ("an edge", crosses.as_str(), "node.reframe", json!({ "nodes": ["b"], "inside": "t", "arm": "true" }), "wire x -> t.x via (8, 8)"),
        ("a `yield`", yielded.as_str(), "wire.connect", json!({ "from": "h", "to": "t", "arm": "true", "replace": true }), "wire x -> t via (8, 8)"),
        ("a range", RANGE, "wire.connect", json!({ "from": "h", "to": "n.i.1", "replace": true }), "wire s -> n via (8, 8)"),
    ] {
        let done = run(program, id, params);
        if !done.leaves(&[expected]) {
            wrong.push(format!("{case}: {}", done.shown()));
        }
    }
    assert!(wrong.is_empty(), "the entry is lost: {} of 3 cases\n{}", wrong.len(), wrong.join("\n"));
}

/// Before the move, `x -> t` and `x -> t.x` are one wire, which has one entry (spec 11).
#[test]
fn before_the_move_the_entry_names_the_wire_that_enters() {
    let found = check(&ENTERS.replace("(8, 8)\n", "(8, 8)\n    wire x -> t.x via (16, 16)\n"));
    assert!(matches!(found.as_slice(), [one] if one.starts_with("LC5007: ")), "{found:?}");
}

/// Without the second name, the arm yields nothing more, and the entry still names the only wire from `x` to `t`.
#[test]
fn the_entry_stays_when_the_node_moved_reads_the_value_by_its_own_name() {
    let done = run(ENTERS_BY_ITS_NAME, "node.reframe", json!({ "nodes": ["d"] }));
    let expected = ENTERS_BY_ITS_NAME.replace("            d = core.neg(x)\n", "").replace("    t = match", "    d = core.neg(x)\n    t = match");
    assert_eq!((done.refused, done.after), (None, expected), "{}", done.command);
}

/// One wire more to `p` is a small change of a file of 0.21 MiB, far from the limit. An entry whose copies would pass the bound on the points stays
/// whole, with all of them (commands.md 9.1).
#[test]
fn a_wire_to_one_place_more_is_written_beside_a_long_route() {
    let done = one_place_more(MANY);
    let expected = concat(65, &format!("    wire x -> p via{}\n", route(MANY)));
    assert!(done.after == expected, "the command is refused, or the entry is not whole\n{}", done.shown());
}

/// A node that enters a structure is written too, and the entry that no longer tells its wires from the new one stays whole.
#[test]
fn a_node_enters_a_structure_beside_a_long_route() {
    let routes = [("x", MANY)];
    let done = into_the_structure(&routes);
    let expected = beside_a_structure(&routes, true, &routes_to_t(&routes));
    assert!(done.after == expected, "the command is refused, or the entry is not whole\n{}", done.shown());
}

/// Up to 100,000 points copied, each of the 64 wires has an entry of its own, with all the points, and the 65th has none. 64 entries of 1,000
/// points hold 63,000 copied; 64 of 5,000 would hold 315,000.
#[test]
fn a_shorter_route_has_an_entry_for_each_place() {
    let whole = vec![format!("wire x -> p via{}", route(5_000))];
    let mut wrong = Vec::new();
    for (count, mut expected) in [(3, one_for_each_place("x", "p", 0, 3)), (1_000, one_for_each_place("x", "p", 0, 1_000)), (5_000, whole)] {
        let done = one_place_more(count);
        expected.sort();
        let mut found = entries(&done.after);
        found.sort_unstable();
        let rest: String = done.after.lines().filter(|line| !line.starts_with("    wire ")).map(|line| format!("{line}\n")).collect();
        if done.refused.is_some() || found != expected || rest != concat(65, "") {
            wrong.push(done.shown());
        }
    }
    assert!(wrong.is_empty(), "{} of 3 routes\n{}", wrong.len(), wrong.join("\n"));
}

/// The bound is on all the points that one command copies. Each of the first three entries alone is just under it, with 94,500 points copied: the
/// first has an entry for each of its places, and the next two stay whole. The last one copies 189 points, which still fit.
#[test]
fn the_entries_of_one_command_share_the_bound_on_the_points() {
    let done = into_the_structure(&[("w1", 1_500), ("w2", 1_500), ("w3", 1_500), ("w4", 3)]);
    let mut expected = one_for_each_place("w1", "t", 0, 1_500);
    expected.extend(["w2", "w3"].map(|value| format!("wire {value} -> t via{}", route(1_500))));
    expected.extend(one_for_each_place("w4", "t", 192, 3));
    expected.sort();
    let mut found = entries(&done.after);
    found.sort_unstable();
    let shown: Vec<&str> = found.iter().map(|entry| entry.split(" via").next().unwrap_or_default()).collect();
    assert!(done.refused.is_none() && found == expected, "{}{shown:?}", done.shown());
}

/// The entries of one node, whatever names they give its value, are compared with its wires once. This test guards against a timeout: with this
/// many, a walk of the wires for each entry takes minutes. It asserts no bound on the cost. The wire added to one place more changes no entry,
/// since each names its place.
#[test]
fn a_command_beside_many_entries_to_a_node_that_reads_one_value_is_linear() {
    let many = 2_000;
    let names: Vec<String> = (0..many).map(|at| format!("h{at:04}")).collect();
    let lines: String = names.iter().map(|name| format!("    {name} = x\n")).collect();
    for (case, lines, reads) in [("many second names", lines.as_str(), names), ("one name", "", vec!["x".to_owned(); many])] {
        let program = |more: &str| {
            let mut wires: Vec<String> = reads.iter().enumerate().map(|(at, read)| format!("    wire {read} -> p.parts.{at} via (8, 8)\n")).collect();
            wires.sort_unstable();
            format!(
                "labcraft 1\n\nuse string\n\nfn h(x: string) -> (y: string) {{\n{lines}    p = string.concat({}{more})\n    y = p\n}}\n\nlayout {{\n{}}}\n",
                reads.join(", "),
                wires.concat()
            )
        };
        let done = run(&program(""), "wire.connect", json!({ "from": "x", "to": format!("p.parts.{many}") }));
        assert!(done.after == program(", x"), "{case}: the command is refused, or an entry changed\n{}", done.shown());
    }
}
