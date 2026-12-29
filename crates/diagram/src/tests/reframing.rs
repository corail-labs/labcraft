//! Nodes dragged over another frame, judged from the drawing (notation 2.4, "Moving nodes into another frame"; #208). Each
//! verdict is worked out by hand from the rule of commands.md 6.7 (`node.reframe`, "What crosses the edges", "Refused"),
//! spec R-3, R-6 and R-17; the programs are those of the cases of `crates/edit` for `node.reframe` (the sheet of the
//! owner, 2026-11-25: A, B, C, D), and a few more for the refusals.

use super::{LIMITS, drawing_of, drawing_that_says, drawing_with};
use crate::{Drawing, Reframing, reframing};

/// The node named `name`, by its index in [`Drawing::placed`].
fn node(drawing: &Drawing, name: &str) -> usize {
    drawing.placed.iter().position(|placed| placed.name == name).unwrap_or_else(|| panic!("no node {name}"))
}

/// The body of the arm `arm` of the structure `structure`, or its one body with no arm.
fn body_of(drawing: &Drawing, structure: &str, arm: &str) -> usize {
    let owner = node(drawing, structure);
    drawing.bodies.iter().position(|body| body.owner == Some(owner) && body.arm == arm).unwrap_or_else(|| panic!("no body {structure} {arm}"))
}

fn judged(main: &str, nodes: &[&str], body: impl Fn(&Drawing) -> usize) -> (Drawing, Reframing) {
    let drawing = drawing_of(main);
    let nodes: Vec<usize> = nodes.iter().map(|name| node(&drawing, name)).collect();
    let body = body(&drawing);
    let verdict = reframing(&drawing, &nodes, body);
    (drawing, verdict)
}

fn code(verdict: &Reframing) -> &'static str {
    match verdict {
        Reframing::Takes { .. } => "takes",
        Reframing::Refused(refusal) => refusal.code,
    }
}

const ARM: &str = "labcraft 1

use core

fn main(x: f64, on: bool) -> (y: f64) {
    o = core.mul(x, 2.0)
    y = match on {
        true => {
            s = core.add(x, o)
            yield s
        }
        false => yield x
    }
}
";

const READ_OUTSIDE: &str = "labcraft 1

use core

fn main(x: f64, on: bool) -> (y: f64, z: f64) {
    o = core.mul(x, 2.0)
    y = match on {
        true => {
            s = core.add(x, o)
            yield s
        }
        false => yield x
    }
    z = core.add(y, o)
}
";

/// Case A: what `o` reads enters by the edge, and what reads it is in the arm. Case B: read outside too, it leaves by an
/// output of the `match`, no loop on the way. Case D: `z` in the arm would read `y`, the output of its own structure.
#[test]
fn a_frame_takes_nodes_by_what_crosses_its_edge() {
    let (_, a) = judged(ARM, &["o"], |drawing| body_of(drawing, "y", "true"));
    assert_eq!(a, Reframing::Takes { leaving: Vec::new() });
    let (_, b) = judged(READ_OUTSIDE, &["o"], |drawing| body_of(drawing, "y", "true"));
    assert_eq!(b, Reframing::Takes { leaving: Vec::new() });
    let (_, d) = judged(READ_OUTSIDE, &["z"], |drawing| body_of(drawing, "y", "true"));
    assert_eq!(code(&d), "wire.cycle", "{d:?}");
}

const NAMED_BY_AN_OUTPUT: &str = "labcraft 1

use core

fn main(x: f64, on: bool) -> (n: f64, y: f64, z: f64) {
    a = core.mul(x, 2.0)
    n = a
    y = match on {
        true => {
            s = core.neg(x)
            yield s
        }
        false => yield x
    }
    z = core.abs(n)
}
";

/// `z` reads `a` by the name of the output `n`: a value, which leaves the arm as in case B, and no order wire.
#[test]
fn a_node_whose_value_an_output_names_goes_into_an_arm() {
    let (_, verdict) = judged(NAMED_BY_AN_OUTPUT, &["a"], |drawing| body_of(drawing, "y", "true"));
    assert_eq!(verdict, Reframing::Takes { leaving: Vec::new() });
}

/// `z` waits for the output `n`, whose line stays in the function and then reads the value that the `match` gives: that order wire
/// leaves no arm.
#[test]
fn a_node_whose_value_an_output_names_goes_into_an_arm_beside_what_waits_for_that_output() {
    let ordered = NAMED_BY_AN_OUTPUT.replace("core.abs(n)", "core.abs(x, after: n)");
    let (_, verdict) = judged(&ordered, &["a"], |drawing| body_of(drawing, "y", "true"));
    assert_eq!(verdict, Reframing::Takes { leaving: Vec::new() });
}

/// `z` waits for `a` itself: an order wire, which does not leave an arm (R-17), also when `z` reads `a` by the name `n`, and
/// when `n` reads `a` by the name `m`, which the group of the wire then bears.
#[test]
fn a_node_that_another_waits_for_stays_out_of_an_arm_whatever_names_its_value() {
    let read_too = NAMED_BY_AN_OUTPUT.replace("core.abs(n)", "core.abs(n, after: a)");
    let named_first = NAMED_BY_AN_OUTPUT.replace("    n = a\n", "    m = a\n    n = core.abs(m)\n").replace("core.abs(n)", "core.abs(x, after: a)");
    for main in [read_too, named_first] {
        let (_, verdict) = judged(&main, &["a"], |drawing| body_of(drawing, "y", "true"));
        assert!(
            matches!(&verdict, Reframing::Refused(refusal) if refusal.code == "wire.out_of_scope" && refusal.message.contains("R-17")),
            "{main}\n{verdict:?}"
        );
    }
}

/// `z` reads `a` and waits for it by one name: the order wire is there all the same, and leaves no arm (R-17).
#[test]
fn a_node_that_another_reads_and_waits_for_by_one_name_stays_out_of_an_arm() {
    let main = NAMED_BY_AN_OUTPUT.replace("core.abs(n)", "core.abs(a, after: a)");
    let (_, verdict) = judged(&main, &["a"], |drawing| body_of(drawing, "y", "true"));
    assert_eq!(code(&verdict), "wire.out_of_scope", "{verdict:?}");
}

/// `z` waits for `a`, which goes with it out of the arm, and for `m`, whose line stays there: the second order wire would leave the
/// arm (R-17).
#[test]
fn a_node_leaves_no_arm_that_holds_the_line_of_a_second_name_it_waits_for() {
    let main = "labcraft 1

use core

fn main(x: f64, on: bool) -> (y: f64) {
    y = match on {
        true => {
            a = core.mul(x, 2.0)
            m = a
            z = core.abs(x, after: (a, m))
            yield z
        }
        false => yield x
    }
}
";
    let (_, verdict) = judged(main, &["a", "z"], |_| 0);
    assert_eq!(code(&verdict), "wire.out_of_scope", "{verdict:?}");
    let (_, verdict) = judged(&main.replace("after: (a, m)", "after: a"), &["a", "z"], |_| 0);
    assert_eq!(verdict, Reframing::Takes { leaving: Vec::new() });
}

/// A line that waits for `a`, or for its node by the label `#mul`, keeps it out of the arm (R-17) with no name of its own: `_ = …`, a
/// call alone, a call with a label. One that waits for the output `n` does not.
#[test]
fn what_waits_for_a_node_keeps_it_out_of_an_arm_with_no_name_of_its_own() {
    let labelled = NAMED_BY_AN_OUTPUT.replace("    a = core.mul", "    #mul: a = core.mul");
    for start in ["_ = ", "", "#last: "] {
        for (waited, refused) in [("a", true), ("#mul", true), ("n", false)] {
            let main = labelled.replace("    z = core.abs(n)\n", &format!("    z = core.abs(n)\n    {start}core.abs(x, after: {waited})\n"));
            let (_, verdict) = judged(&main, &["a"], |drawing| body_of(drawing, "y", "true"));
            let expected = if refused { "wire.out_of_scope" } else { "takes" };
            assert_eq!(code(&verdict), expected, "{main}\n{verdict:?}");
        }
    }
}

/// The node `n` waits for the `match`, by the value `on` that the `match` gives or by its label `#m`: in an arm of the `match`, or deeper, `n`
/// would make the `match` wait for itself (spec 5.2). That cycle is refused before the order wire from `n` to `s`, which would leave the arm
/// (R-17).
#[test]
fn a_node_that_waits_for_a_structure_does_not_go_into_that_structure() {
    let main = "labcraft 1

use core

fn main(x: f64, w: f64, ok: bool) -> (y: f64) {
    #m: y, on = match ok {
        true => {
            t = match ok {
                true => yield x
                false => yield w
            }
            yield (t, ok)
        }
        false => yield (w, ok)
    }
    n = core.abs(x, after: on)
    s = core.abs(w, after: n)
}
";
    for main in [main.to_owned(), main.replace("after: on", "after: #m")] {
        for structure in ["y", "t"] {
            let (_, verdict) = judged(&main, &["n"], |drawing| body_of(drawing, structure, "true"));
            assert_eq!(code(&verdict), "wire.cycle", "into {structure}\n{main}\n{verdict:?}");
        }
    }
}

/// Case C: `p`, bound to the output `p` of the function, leaves the `for` it goes into: one loop, with the type of its node.
#[test]
fn a_value_that_would_leave_a_loop_is_named_with_its_loops() {
    let main = "labcraft 1

use core

fn main(xs: [f64], g: f64) -> (t: [f64], p: f64) {
    p = core.mul(g, 2.0)
    t = for x in xs {
        s = core.mul(x, g)
        collect s
    }
}
";
    let (drawing, verdict) = judged(main, &["p"], |drawing| body_of(drawing, "t", ""));
    let Reframing::Takes { leaving } = verdict else { panic!("{verdict:?}") };
    let [one] = leaving.as_slice() else { panic!("{leaving:?}") };
    assert_eq!(one.value, "p");
    assert_eq!(one.exits, vec![body_of(&drawing, "t", "")]);
    assert_eq!(drawing.ports.get(one.typed).map(|port| port.placed), Some(Some(node(&drawing, "p"))));
}

/// Out of an arm: `b` takes out the value of the arm that it reads; when the arm yields `b` too, the `match` would read
/// what it gives.
#[test]
fn out_of_an_arm_a_node_takes_out_what_it_reads_unless_the_arm_yields_it() {
    let reads_the_arm = "labcraft 1

use core

fn main(x: f64, on: bool) -> (y: f64, z: f64) {
    y = match on {
        true => {
            a = core.mul(x, 2.0)
            b = core.add(a, 1.0)
            yield a
        }
        false => yield x
    }
    z = core.neg(x)
}
";
    let (_, verdict) = judged(reads_the_arm, &["b"], |_| 0);
    assert_eq!(verdict, Reframing::Takes { leaving: Vec::new() });
    let yields_it = reads_the_arm.replace("yield a\n", "yield b\n");
    let (_, verdict) = judged(&yields_it, &["b"], |_| 0);
    assert_eq!(code(&verdict), "wire.cycle", "{verdict:?}");
}

/// Commands.md 6.7: `b` reads `a` as the second element of an array, and the arm yields `b`. In the body of the function, `b` would read `a` as an
/// output of the `match`, which would read what it gives.
#[test]
fn a_node_that_reads_a_value_second_in_an_array_does_not_leave_the_arm_that_yields_it() {
    let main = "labcraft 1

use array
use core

fn main(x: f64, on: bool) -> (y: f64) {
    y = match on {
        true => {
            a = core.neg(x)
            b = array.sum([x, a])
            yield b
        }
        false => yield x
    }
}
";
    let (_, verdict) = judged(main, &["b"], |_| 0);
    assert_eq!(code(&verdict), "wire.cycle", "{verdict:?}");
}

/// Refused: a carry of the new frame hides the `e` that `w` reads (R-3); the new frame binds `o` already; a node moved
/// would hide the outer `o` from `s`, which reads it in the new frame (R-3); the value that `z` waits for would be in an
/// arm (R-17); a structure among the nodes; a `next` out of its loop (R-6).
#[test]
fn a_frame_refuses_what_node_reframe_refuses() {
    let hidden = "labcraft 1

use core

fn main(x: f64, e: f64) -> (y: f64, w: f64) {
    w = core.add(x, e)
    y = loop carry e = 0.0 {
        n = core.add(e, 1.0)
        next e = n
        until true
    }
}
";
    let (_, verdict) = judged(hidden, &["w"], |drawing| body_of(drawing, "y", ""));
    assert!(matches!(&verdict, Reframing::Refused(refusal) if refusal.code == "wire.out_of_scope" && refusal.message.contains("R-3")), "{verdict:?}");
    let taken = "labcraft 1

use core

fn main(x: f64, on: bool) -> (y: f64, z: f64) {
    o = core.mul(x, 2.0)
    y = match on {
        true => {
            o = core.add(x, 1.0)
            yield o
        }
        false => yield x
    }
    z = core.add(o, 1.0)
}
";
    let drawing = drawing_of(taken);
    let outer = drawing.placed.iter().position(|placed| placed.line == 6).unwrap();
    assert_eq!(code(&reframing(&drawing, &[outer], body_of(&drawing, "y", "true"))), "name.taken");
    let hides = "labcraft 1

use core

fn main(x: f64, on: bool) -> (y: f64, z: f64) {
    o = core.mul(x, 2.0)
    y = match on {
        true => {
            s = core.add(x, o)
            yield s
        }
        false => yield x
    }
    z = match on {
        true => {
            o = core.add(x, 1.0)
            yield x
        }
        false => yield x
    }
}
";
    let drawing = drawing_of(hides);
    let inner = drawing.placed.iter().position(|placed| placed.line == 16).unwrap();
    let verdict = reframing(&drawing, &[inner], body_of(&drawing, "y", "true"));
    assert!(
        matches!(&verdict, Reframing::Refused(refusal) if refusal.code == "wire.out_of_scope" && refusal.message.contains("hide")),
        "{verdict:?}"
    );
    let ordered = "labcraft 1

use core

fn main(x: f64, on: bool) -> (y: f64, z: f64) {
    a = core.mul(x, 2.0)
    y = match on {
        true => yield x
        false => yield x
    }
    z = core.neg(x, after: a)
}
";
    let (_, verdict) = judged(ordered, &["a"], |drawing| body_of(drawing, "y", "true"));
    assert!(
        matches!(&verdict, Reframing::Refused(refusal) if refusal.code == "wire.out_of_scope" && refusal.message.contains("R-17")),
        "{verdict:?}"
    );
    let (_, verdict) = judged(READ_OUTSIDE, &["y"], |_| 0);
    assert_eq!(code(&verdict), "params.invalid");
    let next = hidden.replace("n = core.add(e, 1.0)\n        next e = n\n", "next e = core.add(e, 1.0)\n");
    let drawing = drawing_of(&next);
    let carried = drawing.placed.iter().position(|placed| placed.body == body_of(&drawing, "y", "")).unwrap();
    let verdict = reframing(&drawing, &[carried], 0);
    assert!(matches!(&verdict, Reframing::Refused(refusal) if refusal.code == "params.invalid" && refusal.message.contains("R-6")), "{verdict:?}");
}

/// Spec R-3: `b` reads the `k` of its arm, which `k = x` binds, and nothing reads the outer `k`, on line 6: its node goes into the
/// other arm.
#[test]
fn a_node_goes_into_an_arm_though_another_arm_names_a_wire_as_it() {
    let main = "labcraft 1

use core

fn main(x: f64, on: bool) -> (y: f64) {
    k = core.neg(x)
    y = match on {
        true => {
            k = x
            b = core.add(k, 1.0)
            yield b
        }
        false => yield x
    }
}
";
    let drawing = drawing_of(main);
    let outer = drawing.placed.iter().position(|placed| placed.line == 6).unwrap();
    let verdict = reframing(&drawing, &[outer], body_of(&drawing, "y", "false"));
    assert_eq!(verdict, Reframing::Takes { leaving: Vec::new() });
}

/// A line that names a wire takes that name in its body, as a node does: `k = x` in the arm. In the body of the function, a line
/// that binds an output is no value beside the node: the node would give that output (R-2), and the refusal says so.
#[test]
fn a_node_does_not_go_where_a_line_names_a_wire_as_it() {
    let in_an_arm = "labcraft 1

use core

fn main(x: f64, on: bool) -> (y: f64) {
    k = core.neg(x)
    y = match on {
        true => {
            k = x
            b = core.add(k, 1.0)
            yield b
        }
        false => yield x
    }
}
";
    let of_an_output = "labcraft 1

use core

fn main(x: f64, on: bool) -> (y: f64, n: f64) {
    a = core.neg(x)
    y = match on {
        true => {
            n = core.abs(x)
            yield n
        }
        false => yield x
    }
    n = a
}
";
    for (main, line, arm, why) in [(in_an_arm, 6, Some("true"), "is a value of that frame already"), (of_an_output, 9, None, "(R-2)")] {
        let drawing = drawing_of(main);
        let moved = drawing.placed.iter().position(|placed| placed.line == line).unwrap();
        let verdict = reframing(&drawing, &[moved], arm.map_or(0, |arm| body_of(&drawing, "y", arm)));
        assert!(
            matches!(&verdict, Reframing::Refused(refusal) if refusal.code == "name.taken" && refusal.message.contains(why)),
            "{main}\n{verdict:?}"
        );
    }
}

/// `b` reads the `k` that the line `k = x` of its arm binds, not the outer one: in a `for` of that arm, `b` still reads that line,
/// unless the `for` binds `k` too (R-3).
#[test]
fn a_node_that_reads_a_line_of_its_arm_goes_into_a_loop_that_does_not_hide_it() {
    let main = "labcraft 1

use core

fn main(x: f64, xs: [f64], on: bool) -> (y: f64, z: f64) {
    k = core.neg(x)
    y = match on {
        true => {
            k = x
            b = core.abs(k)
            ts = for i in xs {
                t = core.mul(i, 2.0)
                collect t
            }
            yield x
        }
        false => yield x
    }
    z = core.abs(k)
}
";
    let (_, verdict) = judged(main, &["b"], |drawing| body_of(drawing, "ts", ""));
    assert_eq!(verdict, Reframing::Takes { leaving: Vec::new() });
    let hiding = main.replace("for i in xs", "for k in xs").replace("core.mul(i, 2.0)", "core.mul(k, 2.0)");
    let (_, verdict) = judged(&hiding, &["b"], |drawing| body_of(drawing, "ts", ""));
    assert!(matches!(&verdict, Reframing::Refused(refusal) if refusal.code == "wire.out_of_scope" && refusal.message.contains("R-3")), "{verdict:?}");
}

/// `b` reads the `k` that the line `k = x` of its arm binds. In the other arm, `b` would read that value as an output of the `match`
/// around `b`, which would then read what it gives: a cycle, as `node.reframe` says (commands.md 6.7), whether that arm has a `k` too or
/// not.
#[test]
fn a_node_that_reads_a_line_of_its_arm_does_not_go_into_another_arm() {
    let main = "labcraft 1

use core

fn main(x: f64, on: bool) -> (y: f64) {
    k = core.neg(x)
    y = match on {
        true => {
            k = x
            b = core.abs(k)
            yield x
        }
        false => {
            k = core.abs(x)
            yield x
        }
    }
}
";
    let plain = main.replace("false => {\n            k = core.abs(x)\n            yield x\n        }", "false => yield x");
    for main in [main, plain.as_str()] {
        let (_, verdict) = judged(main, &["b"], |drawing| body_of(drawing, "y", "false"));
        assert_eq!(code(&verdict), "wire.cycle", "{main}\n{verdict:?}");
    }
}

/// `t` reads the `k` that the line `k = x` of the arm around its `for` binds. The node `k` of the other arm, on line 17, would hide that
/// line from `t` in the `for` (R-3), whether the function has a `k` too or not.
#[test]
fn a_node_does_not_go_where_it_would_hide_a_line_from_its_reader() {
    let main = "labcraft 1

use core

fn main(x: f64, xs: [f64], on: bool) -> (y: f64) {
    k = core.neg(x)
    y = match on {
        true => {
            k = x
            ts = for i in xs {
                t = core.add(i, k)
                collect t
            }
            yield x
        }
        false => {
            k = core.abs(x)
            yield x
        }
    }
}
";
    let alone = main.replace("    k = core.neg(x)\n", "");
    for (main, line) in [(main, 17), (alone.as_str(), 16)] {
        let drawing = drawing_of(main);
        let moved = drawing.placed.iter().position(|placed| placed.line == line).unwrap();
        let verdict = reframing(&drawing, &[moved], body_of(&drawing, "ts", ""));
        assert!(
            matches!(&verdict, Reframing::Refused(refusal) if refusal.code == "wire.out_of_scope" && refusal.message.contains("would hide `k`")),
            "{main}\n{verdict:?}"
        );
    }
}

/// The drawing of the function of the signature `signature` and the lines `lines`.
fn drawing_of_lines(signature: &str, lines: &str) -> Drawing {
    let main = format!("labcraft 1\n\nuse array\nuse core\nuse time\n\nfn main{signature} {{\n{lines}}}\n");
    drawing_with(&[("main.lcf", main.as_str()), ("Limits.lct", LIMITS)])
}

/// What the canvas says of the nodes `nodes` (`a q`) dragged into the frame `into`, a structure and its arm (`y true`) or empty for the body of
/// the function, in the function of the signature `signature` and the lines `lines`.
fn dragged(signature: &str, lines: &str, nodes: &str, into: &str) -> &'static str {
    let drawing = drawing_of_lines(signature, lines);
    let nodes: Vec<usize> = nodes.split(' ').map(|name| node(&drawing, name)).collect();
    let body = into.split_once(' ').map_or(0, |(structure, arm)| body_of(&drawing, structure, arm));
    code(&reframing(&drawing, &nodes, body))
}

/// A `match` of the body of the function, whose arm `true` holds `lines`, its `yield` last.
fn matched(name: &str, lines: &str) -> String {
    format!("    {name} = match on {{\n        true => {{\n{lines}        }}\n        false => yield x\n    }}\n")
}

const ONE: &str = "(x: f64, on: bool, step: Limits) -> (y: f64)";
const TWO: &str = "(x: f64, on: bool, xs: [f64]) -> (y: f64, z: f64)";
/// An arm of an arm: the line `k = x` stands in the outer one, and `b`, which reads that line, in the inner one.
const NESTED: &str = "            k = x
            w = match on {
                true => {
                    b = core.abs(k)
                    yield b
                }
                false => yield x
            }
            yield w
";
/// `q` reads `a` through the line `k = a`, and all three stand in the body of the function.
const THROUGH_A_LINE: &str = "    a = core.abs(x)\n    k = a\n    q = core.neg(k)\n";

/// Commands.md 6.7 and spec 6.2: a move that makes a structure read what the structure gives closes a cycle, also where the way from the one
/// to the other goes through a line that names a wire (`k = a`) or a field (`m = s.low`). The line stays in its body when the nodes move, and
/// the structure around the line gives the name to what stands outside.
#[test]
fn a_node_does_not_go_where_a_line_takes_part_in_a_cycle() {
    let read_in_a_loop = "    y = for i in xs {\n        k = a\n        t = core.add(i, k)\n        last t\n    }\n";
    let rows = [
        // Out of the arm of the line: the `match` gives `k` to `b`, and reads `b`.
        (ONE, matched("y", "            k = x\n            b = core.abs(k)\n            yield b\n"), "b", ""),
        (ONE, matched("y", NESTED), "b", ""),
        (
            ONE,
            matched("y", "            a = core.neg(x)\n            k = a\n            j = k\n            b = core.abs(j)\n            yield b\n"),
            "b",
            "",
        ),
        (
            ONE,
            matched("y", "            s = core.select(on, step, step)\n            m = s.low\n            b = core.abs(m)\n            yield b\n"),
            "b",
            "",
        ),
        // The line reads `b`, which reads what the arm gives.
        (
            ONE,
            matched("y", "            a = core.neg(x)\n            b = core.abs(a)\n            k = b\n            yield k\n"),
            "b",
            "",
        ),
        // Into an arm: the `match` reads `q`, and gives `a` to the line that `q` reads.
        (ONE, format!("{THROUGH_A_LINE}{}", matched("y", "            t = core.abs(q)\n            yield t\n")), "a", "y true"),
        (
            ONE,
            format!("{THROUGH_A_LINE}    r = core.abs(q)\n{}", matched("y", "            t = core.neg(x)\n            yield t\n")),
            "a r",
            "y true",
        ),
        (
            ONE,
            format!("{THROUGH_A_LINE}{}", matched("y", "            t = core.neg(x)\n            yield t\n")),
            "a q",
            "y true",
        ),
        (
            ONE,
            format!(
                "    a = core.abs(x)\n    k = a\n    j = k\n    q = core.neg(j)\n{}",
                matched("y", "            t = core.abs(q)\n            yield t\n")
            ),
            "a",
            "y true",
        ),
        (
            ONE,
            format!(
                "    s = core.select(on, step, step)\n    m = s.low\n    q = core.neg(m)\n{}",
                matched("y", "            t = core.abs(q)\n            yield t\n")
            ),
            "s",
            "y true",
        ),
        // The line binds an output of the function, which is read back (R-2).
        (
            "(x: f64, on: bool) -> (n: f64, y: f64)",
            format!("    a = core.abs(x)\n    n = a\n    q = core.neg(n)\n{}", matched("y", "            t = core.abs(q)\n            yield t\n")),
            "a",
            "y true",
        ),
        // The line stands in a structure, which reads `a` by that line alone.
        (
            TWO,
            format!(
                "    a = core.abs(x)\n{}{}",
                matched("y", "            k = a\n            yield k\n"),
                matched("z", "            t = core.abs(y)\n            yield t\n")
            ),
            "a",
            "z true",
        ),
        (
            TWO,
            format!("    a = core.abs(x)\n{read_in_a_loop}{}", matched("z", "            u = core.abs(y)\n            yield u\n")),
            "a",
            "z true",
        ),
        // Into another arm of the structure that holds the line: that structure would read what it gives.
        (
            ONE,
            "    y = match on {\n        true => {\n            k = x\n            b = core.abs(k)\n            yield k\n        }\n        false => {\n            t = core.neg(x)\n            yield t\n        }\n    }\n"
                .to_owned(),
            "b",
            "y false",
        ),
    ];
    let mut wrong = Vec::new();
    for (signature, lines, nodes, into) in &rows {
        let said = dragged(signature, lines, nodes, into);
        if said != "wire.cycle" {
            wrong.push(format!("{lines}`{nodes}` into `{into}`: {said}\n"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Commands.md 6.7: a frame takes the nodes where no structure would read what it gives. A line that nothing reads, one of another arm, one
/// that an inner value hides from the reader (R-3), and one that binds an output with the name of an input, whose readers read the input
/// (R-2), take part in no cycle.
#[test]
fn a_node_goes_where_a_line_takes_part_in_no_cycle() {
    let gives_t = matched("y", "            t = core.neg(x)\n            yield t\n");
    let reads_q = matched("y", "            t = core.abs(q)\n            yield t\n");
    let rows = [
        // The arm yields neither `b` nor what `b` makes.
        (ONE, matched("y", "            k = x\n            b = core.abs(k)\n            yield x\n"), "b", ""),
        // The arm that takes `b` holds the line.
        (ONE, matched("y", NESTED), "b", "y true"),
        // What the line reads leaves the arm: the `match` reads that value, and gives it nothing.
        (
            ONE,
            matched("y", "            a = core.neg(x)\n            k = a\n            b = core.abs(k)\n            yield b\n"),
            "a",
            "",
        ),
        // Nothing reads the line.
        (ONE, format!("    a = core.abs(x)\n    k = a\n    q = core.neg(x)\n{reads_q}"), "a", "y true"),
        // `b` reads the `k` of the function; the one of the other arm is another value.
        (
            ONE,
            "    k = x\n    y = match on {\n        true => {\n            b = core.abs(k)\n            yield b\n        }\n        false => {\n            k = step.low\n            yield k\n        }\n    }\n"
                .to_owned(),
            "b",
            "",
        ),
        // `q` reads the `k` of its arm, which hides the line.
        (
            ONE,
            format!(
                "    a = core.abs(x)\n    k = a\n{}{}",
                matched("q", "            k = core.neg(x)\n            t = core.abs(k)\n            yield t\n"),
                matched("y", "            u = core.abs(q)\n            yield u\n")
            ),
            "a",
            "y true",
        ),
        // The reader of a line of the function goes into an arm.
        (TWO, format!("    k = x\n    b = core.abs(k)\n{gives_t}    z = core.neg(b)\n"), "b", "y true"),
        (ONE, format!("{THROUGH_A_LINE}{reads_q}"), "q", "y true"),
        (
            "(x: f64, on: bool) -> (y: f64, n: f64)",
            format!("    a = core.abs(x)\n{gives_t}    n = a\n"),
            "a",
            "y true",
        ),
        // `late` reads the input `err`, and `err = e1` binds the output.
        (
            "(on: bool, err: error = none) -> (late: error, err: error)",
            "    e1 = time.wait(1 s, err: err)\n    late = match on {\n        true => {\n            e2 = time.wait(1 s, err: err)\n            yield e2\n        }\n        false => yield err\n    }\n    err = e1\n"
                .to_owned(),
            "e1",
            "late true",
        ),
    ];
    let mut wrong = Vec::new();
    for (signature, lines, nodes, into) in &rows {
        let said = dragged(signature, lines, nodes, into);
        if said != "takes" {
            wrong.push(format!("{lines}`{nodes}` into `{into}`: {said}\n"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Commands.md 6.7: each value of an array and each bound of a range is a read of its own, on a node, at the head of a loop and in what a body gives
/// its structure. The first value of each row takes part in nothing: the second one alone decides.
#[test]
fn a_value_read_second_counts_as_the_first_one() {
    let arrays = |arm: &str| format!("    y = match on {{\n        true => {{\n{arm}        }}\n        false => yield [x, x]\n    }}\n");
    let rows = [
        // Into the arm, `n` leaves it for the end of the range, and `y` reads what that loop gives.
        (
            "(x: f64, on: bool, k: i32) -> (y: f64)",
            format!(
                "    n = core.abs(k)\n    w = for i in k..n {{\n        last x\n    }}\n{}",
                matched("y", "            t = core.abs(w)\n            yield t\n")
            ),
            "n",
            "y true",
            "wire.cycle",
        ),
        // The arm, then the loop, reads `b`, which reads what they give.
        (
            "(x: f64, on: bool) -> (y: [f64])",
            arrays("            a = core.neg(x)\n            b = core.abs(a)\n            yield [x, b]\n"),
            "b",
            "",
            "wire.cycle",
        ),
        (
            "(x: f64) -> (y: [f64])",
            "    y = for i in 0..3 {\n        a = core.neg(x)\n        b = core.abs(a)\n        last [x, b]\n    }\n".to_owned(),
            "b",
            "",
            "wire.cycle",
        ),
        // The arm gives `a`, and not `b`.
        (ONE, matched("y", "            a = core.neg(x)\n            b = array.sum([x, a])\n            yield a\n"), "b", "", "takes"),
        // The node `k` would hide the input `k` from `s` (R-3), and the carry `e` hides the input `e` from `w`.
        (
            "(x: f64, on: bool, k: f64) -> (y: f64)",
            "    y = match on {\n        true => {\n            k = core.neg(x)\n            yield x\n        }\n        false => {\n            s = array.sum([x, k])\n            yield s\n        }\n    }\n"
                .to_owned(),
            "k",
            "y false",
            "wire.out_of_scope",
        ),
        (
            "(x: f64, e: f64) -> (y: f64, w: f64)",
            "    w = array.sum([x, e])\n    y = loop carry e = 0.0 {\n        n = core.add(e, 1.0)\n        next e = n\n        until true\n    }\n".to_owned(),
            "w",
            "y ",
            "wire.out_of_scope",
        ),
    ];
    let mut wrong = Vec::new();
    for (signature, lines, nodes, into, expected) in &rows {
        let said = dragged(signature, lines, nodes, into);
        if said != *expected {
            wrong.push(format!("{lines}`{nodes}` into `{into}`: {said}, not {expected}\n"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The values that an input reads in an array or in a range, each once. None for a path, also when it takes a field.
#[test]
fn an_input_lists_the_values_that_it_reads_in_parts() {
    let drawing = drawing_of_lines(
        "(x: f64, on: bool, step: Limits, n: i32) -> (y: [f64])",
        "    b = array.sum([x, step.low, x, step.low])\n    c = core.abs(step.low)\n    d = core.abs(x)\n    w = for i in 0..n {\n        last x\n    }\n    y = match on {\n        true => yield [x]\n        false => yield [x, b]\n    }\n",
    );
    let read = ["b.values", "c.x", "d.x", "w.i", "y"].map(|name| {
        let port = drawing.ports.iter().find(|port| port.input && port.name == name).unwrap_or_else(|| panic!("no input {name}"));
        port.in_parts.join(" ")
    });
    assert_eq!(read, ["x step", "", "", "n", "x"]);
}

/// Spec 5.2 counts the names of an `after:` among the inputs of a line, so an order wire closes a cycle as a value does, by whatever name (a value,
/// a second name, a label), and wherever that name stands in the list. A cycle comes before an order wire that would leave a structure (R-17).
#[test]
fn an_order_wire_counts_in_a_cycle_as_a_value_does() {
    let gives_t = matched("y", "            t = core.neg(x)\n            yield t\n");
    let reads_z = matched("y", "            t = core.abs(z)\n            yield t\n");
    let beside = |lines: &str| format!("{gives_t}{lines}");
    // The node `k` of the arm `true`, and `s` of the other arm, which waits for the `k` of the function.
    let hidden = |outer: &str| {
        format!(
            "{outer}    y = match on {{\n        true => {{\n            k = core.abs(x)\n            yield x\n        }}\n        false => {{\n            s = core.abs(x, after: k)\n            yield s\n        }}\n    }}\n"
        )
    };
    let rows = [
        // `b` would be in `y`, and waits for what reads `y`, or reads what waits for `y`.
        (beside("    q = core.abs(x, after: y)\n    b = core.neg(q)\n"), "b", "y true", "wire.cycle"),
        (beside("    q = core.neg(y)\n    b = core.abs(x, after: q)\n"), "b", "y true", "wire.cycle"),
        (beside("    d = core.neg(x)\n    q = core.neg(y)\n    b = core.abs(x, after: (d, q))\n"), "b", "y true", "wire.cycle"),
        (beside("    #q: core.neg(y)\n    b = core.abs(x, after: #q)\n"), "b", "y true", "wire.cycle"),
        // `m` is a second name of what `y` gives.
        (
            "    y, ok = match on {\n        true => yield (x, on)\n        false => yield (x, on)\n    }\n    m = ok\n    n = core.abs(x, after: m)\n"
                .to_owned(),
            "n",
            "y true",
            "wire.cycle",
        ),
        // `d` does not depend on `y`.
        (beside("    d = core.neg(x)\n    q = core.neg(y)\n    b = core.abs(x, after: d)\n"), "b", "y true", "takes"),
        // `y` would read `z`, which waits for `a`. The arm gives `a` to `w` alone: without `w`, nothing takes `a` out of the arm.
        (format!("    a = core.abs(x)\n    z = core.neg(x, after: a)\n{reads_z}"), "a", "y true", "wire.out_of_scope"),
        (format!("    a = core.abs(x)\n    w = core.neg(a)\n    z = core.neg(x, after: a)\n{reads_z}"), "a", "y true", "wire.cycle"),
        // In `v`, inside the arm, `a` goes out as far as `w`, which stands in the arm too: `z` still waits for nothing.
        (
            format!(
                "    a = core.abs(x)\n    z = core.neg(x, after: a)\n{}",
                matched(
                    "y",
                    "            v = match on {\n                true => yield x\n                false => yield x\n            }\n            w = core.add(v, a)\n            u = core.add(w, z)\n            yield u\n",
                )
            ),
            "a",
            "v true",
            "wire.out_of_scope",
        ),
        // `z` goes out of `y`, and waits for the `a` that `y` gives to `w`.
        (
            matched(
                "y",
                "            a = core.abs(x)\n            w = core.neg(a)\n            z = core.neg(x, after: a)\n            yield z\n",
            ),
            "w z",
            "",
            "wire.cycle",
        ),
        // `w` waits for `a` from another arm of `y`: `y` does not read what it gives to `z`, the order wire leaves its arm.
        (
            format!(
                "    a = core.abs(x)\n{}    z = core.neg(a)\n",
                "    y = match on {\n        true => yield x\n        false => {\n            w = core.neg(x, after: a)\n            yield w\n        }\n    }\n"
            ),
            "a",
            "y true",
            "wire.out_of_scope",
        ),
        // The node on line 11, then on line 12, would hide from `s` the node `k`, or the line `k` (R-3).
        (hidden("    k = core.neg(x)\n"), "@11", "y false", "wire.out_of_scope"),
        (hidden("    a = core.neg(x)\n    k = a\n"), "@12", "y false", "wire.out_of_scope"),
    ];
    let mut wrong = Vec::new();
    for (lines, nodes, into, expected) in &rows {
        let said = dragged(ONE, lines, nodes, into);
        if said != *expected {
            wrong.push(format!("{lines}`{nodes}` into `{into}`: {said}, not {expected}\n"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// R-17: an `after:` sees a label of its own body or of one around, not one inside a structure beside it. No wire shows a wait for a label of a
/// body around, which counts where the node waited for moves, where the one that waits does, and in a cycle (spec 5.2).
#[test]
fn a_wait_for_a_label_of_a_body_around_counts() {
    const LABELLED: &str = "    #a: a = core.abs(x)\n";
    let waits = "            t = core.neg(x, after: #a)\n            yield x\n";
    let deeper = "            v = match on {\n                true => {\n                    t = core.neg(x, after: #LABEL)\n                    yield x\n                }\n                false => yield x\n            }\n            yield v\n";
    let beside = format!("{LABELLED}{}{}", matched("y", waits), matched("w", "            yield x\n"));
    let around = format!("{LABELLED}{}", matched("y", &deeper.replace("LABEL", "a")));
    let within = matched("y", &format!("            #s: s = core.abs(x)\n{}", deeper.replace("LABEL", "s")));
    // `y` waits for `a`, which reads `z`.
    let chained =
        |b: &str| format!("{}    #a: a = core.abs(z)\n{}    b = core.neg({b})\n", matched("z", "            yield x\n"), matched("y", waits));
    let of_a_structure = format!("{}{}", matched("#a: w", "            yield x\n"), matched("y", waits));
    let rows = [
        // The node waited for.
        (&beside, "a", "y true", "takes"),
        (&beside, "a", "y false", "wire.out_of_scope"),
        (&beside, "a", "w true", "wire.out_of_scope"),
        (&around, "a", "y true", "takes"),
        (&around, "a", "v true", "takes"),
        (&around, "a", "v false", "wire.out_of_scope"),
        // The node that waits.
        (&beside, "t", "", "takes"),
        (&beside, "t", "w true", "takes"),
        (&within, "t", "y true", "takes"),
        (&within, "t", "", "wire.out_of_scope"),
        (&within, "t", "y false", "wire.out_of_scope"),
        // `t` would wait for the structure that holds it.
        (&of_a_structure, "t", "w true", "wire.cycle"),
        // In `z`, `b` would make `z` read `y`.
        (&chained("y"), "b", "z true", "wire.cycle"),
        (&chained("x"), "b", "z true", "takes"),
    ];
    let mut wrong = Vec::new();
    for (lines, node, into, expected) in rows {
        let said = dragged(ONE, lines, node, into);
        if said != expected {
            wrong.push(format!("{lines}`{node}` into `{into}`: {said}, not {expected}\n"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Spec R-3: a line reads the nearest value of its name, as a node does. A node moved between the line and that value, in the frame of the line or in
/// one around the line, would hide the value; so would a value that stands between the line and the new place of the node that the line reads.
#[test]
fn a_node_does_not_go_where_a_line_would_read_another_value() {
    // The node `k` of the arm `true`, and what the arm `false` holds.
    let beside = |arm: &str| {
        format!(
            "    y = match on {{\n        true => {{\n            k = core.neg(x)\n            yield x\n        }}\n        false => {{\n{arm}        }}\n    }}\n"
        )
    };
    let past = |carry: &str| {
        format!(
            "    y = loop carry {carry} = 0.0 {{\n        v = match on {{\n            true => {{\n                w = core.neg(x)\n                t = for i in 0..3 {{\n                    m = w\n                    last m\n                }}\n                yield t\n            }}\n            false => yield {carry}\n        }}\n        next {carry} = v\n        until true\n    }}\n"
        )
    };
    let own_name = "            u = loop carry k = 0.0 {\n                m = k\n                next k = m\n                until true\n            }\n            yield u\n";
    let in_a_loop = "            w = for i in 0..3 {\n                m = k\n                last m\n            }\n            yield w\n";
    let rows = [
        ("(x: f64, on: bool, k: f64) -> (y: f64)", beside("            m = k\n            yield m\n"), "k", "y false", "wire.out_of_scope"),
        ("(x: f64, on: bool, k: f64) -> (y: f64)", beside(in_a_loop), "k", "y false", "wire.out_of_scope"),
        ("(x: f64, on: bool, k: f64) -> (y: f64)", beside(in_a_loop), "k", "w ", "wire.out_of_scope"),
        ("(x: f64, on: bool, k: Limits) -> (y: f64)", beside("            m = k.low\n            yield m\n"), "k", "y false", "wire.out_of_scope"),
        // The line of the arm reads `x`, and nothing reads the input `k`.
        ("(x: f64, on: bool, k: f64) -> (y: f64)", beside("            m = x\n            yield m\n"), "k", "y false", "takes"),
        // `w` goes out to the body of the function, past the loop `y`, whose carry `w` would hide it from the line `m`. A carry `c` hides nothing.
        ("(x: f64, on: bool) -> (y: f64)", past("w"), "w", "", "wire.out_of_scope"),
        ("(x: f64, on: bool) -> (y: f64)", past("c"), "w", "", "takes"),
        // The input `w` stands further out than the loop `y`, where `w` goes.
        ("(x: f64, on: bool, w: f64) -> (y: f64)", past("c"), "w", "y ", "takes"),
        // The line reads the carry `k` of its own loop, and `t` reads the input `k` from outside the arm.
        ("(x: f64, on: bool, k: f64) -> (y: f64)", beside(own_name), "k", "y false", "takes"),
        (
            "(x: f64, on: bool, k: f64) -> (y: f64)",
            format!("{}    t = core.abs(k)\n", beside("            m = x\n            yield m\n")),
            "k",
            "y false",
            "takes",
        ),
    ];
    let mut wrong = Vec::new();
    for (signature, lines, nodes, into, expected) in &rows {
        let said = dragged(signature, lines, nodes, into);
        if said != *expected {
            wrong.push(format!("{lines}`{nodes}` into `{into}`: {said}, not {expected}\n"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Commands.md 6.7: a value that leaves a structure "keeps its name outside and takes a suffix inside (N-14)", so the node `k` of the loop hides the
/// input `k` in neither arm of `y` when `w` reads the node outside that arm. Without `w`, the node keeps its name in the arm, and hides the input
/// (R-3) from the node `v` or from the line `m`. Out of one arm into the other, `y` reads `k`, which leaves: a cycle, and nothing hidden.
#[test]
fn a_value_that_leaves_its_new_frame_hides_nothing_there() {
    let from_a_loop = |read: &str| {
        format!(
            "    y = match on {{\n        true => {{\n            v = core.abs(k)\n            yield v\n        }}\n        false => {{\n            m = k\n            yield m\n        }}\n    }}\n    z = for i in 0..3 {{\n        k = core.neg(x)\n        w = core.abs({read})\n        last w\n    }}\n"
        )
    };
    let from_an_arm = "    y = match on {\n        true => {\n            k = core.neg(x)\n            yield k\n        }\n        false => {\n            m = k\n            yield m\n        }\n    }\n    z = x\n";
    let rows = [
        (from_a_loop("k"), "k", "y true", "takes"),
        (from_a_loop("k"), "k", "y false", "takes"),
        (from_a_loop("x"), "k", "y true", "wire.out_of_scope"),
        (from_a_loop("x"), "k", "y false", "wire.out_of_scope"),
        (from_an_arm.to_owned(), "k", "y false", "wire.cycle"),
        // `y` would read the `n` that it gives, which the command finds before the name `k` that nothing gives out of the arm.
        (from_an_arm.replace("            yield k\n", "            n = core.abs(x)\n            yield n\n"), "k n", "y false", "wire.cycle"),
    ];
    let mut wrong = Vec::new();
    for (lines, nodes, into, expected) in &rows {
        let said = dragged("(x: f64, on: bool, k: f64) -> (y: f64, z: f64)", lines, nodes, into);
        if said != *expected {
            wrong.push(format!("{lines}`{nodes}` into `{into}`: {said}, not {expected}\n"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// `a` goes into the arm of `y`. 20,000 lines name `a`, `q` reads each of these names, and a chain of 20,000 names goes from `q` to `c`: `y` reads
/// `c`, which closes a cycle at the far end of the chain, or `x`. A search for each line that names `a` would walk the whole chain each time. No
/// bound on the cost is asserted. The lines and the inputs are put into the drawing by hand, so that `check` and the layout do not take the time.
#[test]
fn a_node_that_many_lines_name_goes_into_an_arm_or_closes_a_cycle_far_away() {
    let many = 20_000;
    let said = ["x", "c"].map(|read| {
        let arm = matched("y", &format!("            t = core.abs({read})\n            yield t\n"));
        let mut drawing = drawing_of_lines(ONE, &format!("{THROUGH_A_LINE}    c = q\n{arm}"));
        let input = drawing.ports.iter().position(|port| port.input && port.name == "q.x").unwrap();
        let lines = &mut drawing.bodies[0].undrawn_names;
        lines.insert("c".to_owned(), ("c0".to_owned(), None));
        for at in 0..many {
            let next = if at + 1 < many { format!("c{}", at + 1) } else { "q".to_owned() };
            lines.insert(format!("c{at}"), (next, None));
            lines.insert(format!("k{at}"), ("a".to_owned(), None));
        }
        for at in 0..many {
            let port = crate::Port { value: format!("k{at}"), ..drawing.ports[input].clone() };
            drawing.ports.push(port);
        }
        code(&reframing(&drawing, &[node(&drawing, "a")], body_of(&drawing, "y", "true")))
    });
    assert_eq!(said, ["takes", "wire.cycle"]);
}

/// How many times `asked` goes from a body to the one around. The drawing that it is asked of has `depth` arms, one in the other, `t` in the
/// innermost one, and beside `t` `many` lines of a second name, or as many inputs, which read `value`. A `value` with a `#` stands for `many`
/// values of the function, one for each reader.
fn bodies_left(depth: usize, value: &str, (by_line, many): (bool, usize), asked: &dyn Fn(&Drawing)) -> usize {
    let mut arm = "t = core.abs(x)\nyield t\n".to_owned();
    for level in 1..depth {
        arm = format!("w{level} = match on {{\ntrue => {{\n{arm}}}\nfalse => yield x\n}}\nyield w{level}\n");
    }
    let beside = matched("z", "            u = core.neg(x)\n            yield u\n");
    let mut drawing = drawing_of_lines(TWO, &format!("    a = core.neg(x)\n    c = core.neg(a)\n{}{beside}", matched("y", &arm)));
    let input = drawing.ports.iter().position(|port| port.input && port.name == "t.x").unwrap();
    let outer = drawing.ports.iter().position(|port| !port.input && !port.notch && port.name == "x").unwrap();
    let innermost = drawing.placed[node(&drawing, "t")].body;
    for at in 0..many {
        let read = value.replace('#', &at.to_string());
        if read != value {
            let port = crate::Port { name: read.clone(), ..drawing.ports[outer].clone() };
            drawing.ports.push(port);
        }
        if by_line {
            drawing.bodies[innermost].undrawn_names.insert(format!("k{at}"), (read, None));
        } else {
            let port = crate::Port { value: read, ..drawing.ports[input].clone() };
            drawing.ports.push(port);
        }
    }
    let count = || crate::ports::BODIES_LEFT.with(std::cell::Cell::get);
    let before = count();
    asked(&drawing);
    count() - before
}

/// A line or an input more in a deep body asks for no further walk of the bodies around, neither to find what its name names nor for the way of
/// its value: each of the two is worked out once, whatever number of lines ask for it. Three callers read the drawing: the drag of a node beside
/// that body, the drag into it, whose search for a cycle goes through the lines, and the preview of a structure put around a node.
#[test]
fn one_more_read_in_a_deep_body_asks_for_no_further_walk() {
    let takes = |drawing: &Drawing, body: usize| {
        assert_eq!(reframing(drawing, &[node(drawing, "a")], body), Reframing::Takes { leaving: Vec::new() });
    };
    let beside = |drawing: &Drawing| takes(drawing, body_of(drawing, "z", "true"));
    let into = |drawing: &Drawing| takes(drawing, drawing.placed[node(drawing, "t")].body);
    let around = |drawing: &Drawing| {
        let node = &drawing.placed[node(drawing, "a")];
        let head = crate::Head::of_a_hole(crate::StructureKind::For, &std::collections::BTreeSet::new());
        crate::surrounding(drawing, &head, 0, (node.x, node.y), (node.x + node.width, node.y + node.height)).unwrap();
    };
    let asked = [
        ("a drag beside", &beside as &dyn Fn(&Drawing)),
        ("a drag into the body", &into as &dyn Fn(&Drawing)),
        ("a structure", &around as &dyn Fn(&Drawing)),
    ];
    let mut wrong = Vec::new();
    // `x` and `t` are read in that body already; the first one that reads `a` asks what `a` is.
    for (value, few) in [("x", 0), ("v#", 0), ("t", 0), ("a", 1)] {
        for (question, asked) in asked {
            // The search asks what each name of the body is, once: here, each `v#` is another name.
            if (question, value) == ("a drag into the body", "v#") {
                continue;
            }
            for by_line in [true, false] {
                for depth in [2, 20] {
                    let costs = [few, 1_000].map(|many| bodies_left(depth, value, (by_line, many), asked));
                    if costs[0] != costs[1] {
                        wrong.push(format!("{question}, `{value}`, by a line: {by_line}, {depth} deep: {costs:?}"));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Many nodes that read the end of one chain, dragged out of an arm together, ask what each node or line of the chain reads once, not once for each
/// node dragged.
#[test]
fn nodes_dragged_together_visit_what_they_read_once() {
    let length = 200;
    for by_line in [false, true] {
        let link = |at: usize| {
            let before = if at == 0 { "a".to_owned() } else { format!("c{}", at - 1) };
            if by_line { format!("    c{at} = {before}\n") } else { format!("    c{at} = core.abs({before})\n") }
        };
        let chain: String = (0..length).map(link).collect();
        let visited = [1, 100].map(|many| {
            let nodes: String = (0..many).map(|at| format!("            m{at} = core.neg(c{})\n", length - 1)).collect();
            let arm = matched("y", &format!("{nodes}            yield x\n"));
            let drawing = drawing_of_lines(ONE, &format!("    a = core.abs(x)\n{chain}{arm}"));
            let dragged: Vec<usize> = (0..many).map(|at| node(&drawing, &format!("m{at}"))).collect();
            let count = || crate::ports::POINTS_VISITED.with(std::cell::Cell::get);
            let before = count();
            assert_eq!(code(&reframing(&drawing, &dragged, 0)), "takes");
            count() - before
        });
        // The nodes, the chain and `a`.
        assert_eq!(visited, [1 + length + 1, 100 + length + 1], "by a line: {by_line}");
    }
}

/// A notch that nothing reads yet reads its value as a node does (commands.md 9.11): the value leaves a loop for it, but the structure of the
/// notch holds the value once the node is in there.
#[test]
fn a_notch_takes_the_value_of_a_node_moved_out_of_a_loop() {
    let of = |layout: &str| {
        format!(
            "labcraft 1\n\nuse core\n\nfn main(xs: [f64], x: f64) -> (kept: [f64], other: [f64]) {{\n    gain = core.abs(x)\n    kept = for v in xs {{\n        collect v\n    }}\n    other = for v in xs {{\n        collect v\n    }}\n}}\n{layout}"
        )
    };
    let entered = of("\nlayout {\n    input kept.gain at 48\n}\n");
    for (program, inside, leaves) in [(&entered, "other", true), (&entered, "kept", false), (&of(""), "other", false)] {
        let drawing = drawing_that_says(&[("main.lcf", program)], &["LC5026"]);
        let verdict = reframing(&drawing, &[node(&drawing, "gain")], body_of(&drawing, inside, ""));
        let Reframing::Takes { leaving } = verdict else { panic!("{verdict:?}") };
        let values: Vec<&str> = leaving.iter().map(|value| value.value.as_str()).collect();
        assert_eq!(values, if leaves { vec!["gain"] } else { Vec::new() }, "{inside}");
    }
}
