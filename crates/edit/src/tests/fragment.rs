//! Copy and paste of M1 step 4c (commands.md 6.7, visual notation 2.6). Each expected text is written by hand from
//! commands.md 6.7 and 9.1, notation 2.6 and spec 5.2 (the order of lines: by name among those ready, a line that only binds an output last) and 11.

use labcraft_types::Limits;

use super::structures::{
    SIZED, beside_a_second_name, by_a_second_name, node_beside_an_output, node_that_reads_beside_an_output, two_beside_a_second_name,
};
use super::{FILE, TWO, Table, gives, refused, text};
use crate::{EditError, Files, Op, Point, Renamed};

fn copy(before: &str, nodes: &[&str]) -> Result<String, EditError> {
    let before = text(before);
    let mut files = Files::new();
    files.insert(FILE, &before);
    let nodes: Vec<String> = nodes.iter().map(|node| (*node).to_owned()).collect();
    crate::copy(&files, FILE, &nodes, &Table, &Limits::default())
}

fn paste(fragment: &str, x: i64, y: i64) -> Op {
    Op::FragmentPaste { file: FILE.to_owned(), text: fragment.to_owned(), at: Point { x, y }, within: Default::default() }
}

fn renamed(pairs: &[(&str, &str)]) -> Vec<Renamed> {
    pairs.iter().map(|(from, to)| Renamed { file: FILE.to_owned(), from: (*from).to_owned(), to: (*to).to_owned() }).collect()
}

/// Three nodes in a row, fixed, with routed wires; `visa` used by nothing of them.
const ROW: &str = "use core\nuse visa\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(x, 1)\n    b = core.mul(a, 2)\n    c = core.abs(b)\n    y = c\n}\n\nlayout {\n    node a at (40, 80)\n    node b at (200, 80)\n    node c at (300, 120)\n    wire a -> b via (120, 80)\n    wire b -> c via (250, 100)\n}\n";

/// What copying `b` and `c` of `ROW` gives: `a` is read from outside, a positional input before another, so a hole; the
/// entries counted from the top-left corner of the two, (200, 80); only the `use` that the text needs.
const COPIED: &str = "labcraft 1\n\nuse core\n\nfn clipboard() -> () {\n    b = core.mul(?, 2)\n    c = core.abs(b)\n}\n\nlayout {\n    node b at (0, 0)\n    node c at (100, 40)\n    wire b -> c via (50, 20)\n}\n";

const STRUCTURE: &str = "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {\n    m = match c {\n        true => {\n            d = core.add(x, 1)\n            yield d\n        }\n        false => yield x\n    }\n    y = core.abs(m)\n}\n\nlayout {\n    node d at (30, 40)\n    node m at (100, 50)\n}\n";

#[test]
fn a_copy_is_a_function_clipboard_counted_from_its_corner() {
    assert_eq!(copy(ROW, &["c", "b"]).as_deref(), Ok(COPIED));
}

#[test]
fn a_copy_of_a_structure_holds_what_it_holds() {
    // The selector and the `yield x` read from outside, and a yield cannot leave a value out: holes. `x` in `core.add`
    // is a positional input before another: a hole. `d` keeps the coordinates of the frame of its arm.
    let copied = "labcraft 1\n\nuse core\n\nfn clipboard() -> () {\n    m = match ? {\n        true => {\n            d = core.add(?, 1)\n            yield d\n        }\n        false => yield ?\n    }\n}\n\nlayout {\n    node d at (30, 40)\n    node m at (0, 0)\n}\n";
    assert_eq!(copy(STRUCTURE, &["m"]).as_deref(), Ok(copied));
}

/// The `after:` that names a value outside the copy goes, and so does the argument that reads the value. The argument that does
/// not read the value stays (commands.md 9.1).
#[test]
fn a_copy_keeps_the_argument_that_does_not_read_a_value_outside() {
    let before = "use core\n\nfn f(x: f64) -> (y: f64) {\n    k = core.abs(x)\n    s = core.add(after: k, b: k, a: 1)\n    y = s\n}\n";
    let copied = "labcraft 1\n\nuse core\n\nfn clipboard() -> () {\n    s = core.add(a: 1)\n}\n";
    assert_eq!(copy(before, &["s"]).as_deref(), Ok(copied));
}

/// An error category is no value (R-1): the copy reads nothing from outside.
#[test]
fn a_copy_keeps_the_category_that_has_the_name_of_a_value_outside() {
    let before = "use core\nuse errors\n\nfn f(raw: f64) -> (made: error, y: f64) {\n    power = core.abs(raw)\n    made = errors.make(power.overload)\n    y = core.abs(power)\n}\n";
    let copied = "labcraft 1\n\nuse errors\n\nfn clipboard() -> () {\n    made = errors.make(power.overload)\n}\n";
    assert_eq!(copy(before, &["made"]).as_deref(), Ok(copied));
}

/// Commands.md 6.7 and 9.1: the arm of an `events` keeps the name of the notifier that it waits on, which is not in the copy nor in the paste.
/// Of a node that reads `x` and then that notifier, `x` gives way to a hole, and the notifier, the last argument, is left out.
#[test]
fn a_copy_and_a_paste_keep_the_notifier_that_an_events_waits_on() {
    let waits = |z: &str| {
        format!(
            "    #wait: _ = loop {{\n        stop = events {{\n            quit(q) => yield q\n            timeout 1 s => yield false\n        }}\n        z = {z}\n        until stop\n    }}\n"
        )
    };
    let clipboard = |z: &str| format!("labcraft 1\n\nfn clipboard() -> () {{\n{}}}\n", waits(z));
    let before =
        format!("use notifier\n\nfn f(x: f64) -> (y: f64) {{\n    quit = notifier.new(initial: false)\n{}    y = x\n}}\n", waits("g(x, quit)"));
    assert_eq!(copy(&before, &["#wait"]).as_deref(), Ok(clipboard("g(?)").as_str()));
    let after = format!("use core\n\nfn f(x: f64) -> (y: f64) {{\n    a = core.add(x, 1)\n    b = core.mul(a, 2)\n{}    y = b\n}}\n", waits("g(?)"));
    gives(TWO, paste(&clipboard("g(x, quit)"), 0, 0), &after);
}

/// `ui.get(stop)` names an element parameter of the function (spec 10.1), which is no value that the copy reads from outside.
#[test]
fn a_copy_keeps_the_element_parameter_that_a_node_names() {
    let before = "use ui\n\nfn f(stop: element bool) -> (x: bool) {\n    x = ui.get(stop)\n}\n";
    let copied = "labcraft 1\n\nuse ui\n\nfn clipboard() -> () {\n    x = ui.get(stop)\n}\n";
    assert_eq!(copy(before, &["x"]).as_deref(), Ok(copied));
}

#[test]
fn a_copy_takes_the_nodes_of_one_frame() {
    let refused = copy(STRUCTURE, &["m", "d"]);
    assert_eq!(refused.map_err(|error| (error.code, error.parameter)), Err(("params.invalid", Some("nodes"))));
    assert_eq!(copy(STRUCTURE, &[]).map_err(|error| error.code), Err("params.invalid"));
    assert_eq!(copy(STRUCTURE, &["nothing"]).map_err(|error| error.code), Err("edit.unknown"));
}

#[test]
fn a_paste_gives_a_suffix_to_a_name_taken_and_moves_to_its_place() {
    // `b` is taken: `b2`, and `c` reads it. The entries go from the corner (0, 0) to (400, 200); the output line last.
    let edited = gives(
        TWO,
        paste(COPIED, 400, 200),
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(x, 1)\n    b = core.mul(a, 2)\n    b2 = core.mul(?, 2)\n    c = core.abs(b2)\n    y = b\n}\n\nlayout {\n    node b2 at (400, 200)\n    node c at (500, 240)\n    wire b2 -> c via (450, 220)\n}\n",
    );
    assert_eq!(edited.renamed, renamed(&[("b", "b2")]));
    assert_eq!(edited.lists.get("nodes"), Some(&vec!["b2".to_owned(), "c".to_owned()]));
}

#[test]
fn a_paste_takes_any_function_and_leaves_what_it_does_not_bind() {
    // The input `r` of `g` is not pasted: the last positional input, left out. The `after:` of a label that the fragment
    // lacks goes. `e` and `#close` are taken: suffixes. `use visa` comes; the `panel` does not.
    let fragment = "labcraft 1\n\nuse visa\n\nfn g(r: string) -> (s: session) {\n    s, e = visa.open(r)\n    #close: visa.close(s, after: #wait)\n}\n\npanel {\n    control r: text_box\n}\n";
    let before = "use core\n\nfn f(x: f64) -> (y: f64) {\n    e = core.abs(x)\n    #close: y = core.add(e, 1)\n}\n";
    let edited = gives(
        before,
        paste(fragment, 0, 0),
        "use core\nuse visa\n\nfn f(x: f64) -> (y: f64) {\n    e = core.abs(x)\n    s, e2 = visa.open()\n    #close2: visa.close(s)\n    #close: y = core.add(e, 1)\n}\n",
    );
    assert_eq!(edited.renamed, renamed(&[("e", "e2"), ("#close", "#close2")]));
    assert_eq!(edited.lists.get("nodes"), Some(&vec!["s".to_owned(), "#close2".to_owned()]));
}

/// The input `power` of the fragment is not pasted, so what reads it loses it (9.1); the error category `power.overload` is no
/// value (R-1), and stays.
#[test]
fn a_paste_keeps_the_category_that_has_the_name_of_an_input() {
    gives(
        TWO,
        paste(
            "labcraft 1\n\nuse core\nuse errors\n\nfn g(power: f64) -> (made: error, s: f64) {\n    made = errors.make(power.overload)\n    s = core.abs(power)\n}\n",
            0,
            0,
        ),
        "use core\nuse errors\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(x, 1)\n    b = core.mul(a, 2)\n    made = errors.make(power.overload)\n    s = core.abs()\n    y = b\n}\n",
    );
}

/// `a` is taken in the function, so that of the fragment is `a2` with its readers (N-14); the category `a.overload` is no
/// reader (R-1).
#[test]
fn a_paste_renames_a_value_beside_the_category_of_its_name() {
    gives(
        TWO,
        paste(
            "labcraft 1\n\nuse core\nuse errors\n\nfn clipboard() -> () {\n    a = core.abs(1.0)\n    made = errors.make(a.overload)\n    s = core.abs(a)\n}\n",
            0,
            0,
        ),
        "use core\nuse errors\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(x, 1)\n    a2 = core.abs(1.0)\n    b = core.mul(a, 2)\n    made = errors.make(a.overload)\n    s = core.abs(a2)\n    y = b\n}\n",
    );
}

/// `ui.get(halt)` names an element of the panel (R-1), which is nothing that the fragment reads without binding it (9.1).
#[test]
fn a_paste_keeps_the_element_that_a_node_names() {
    gives(
        TWO,
        paste("labcraft 1\n\nuse core\nuse ui\n\nfn clipboard() -> () {\n    s = core.abs(halt)\n    seen = ui.get(halt)\n}\n", 0, 0),
        "use core\nuse ui\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(x, 1)\n    b = core.mul(a, 2)\n    s = core.abs()\n    seen = ui.get(halt)\n    y = b\n}\n",
    );
}

#[test]
fn a_copy_pastes_back_into_its_own_function() {
    let edited = gives(
        ROW,
        paste(COPIED, 200, 300),
        "use core\nuse visa\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(x, 1)\n    b = core.mul(a, 2)\n    b2 = core.mul(?, 2)\n    c = core.abs(b)\n    c2 = core.abs(b2)\n    y = c\n}\n\nlayout {\n    node a at (40, 80)\n    node b at (200, 80)\n    node b2 at (200, 300)\n    node c at (300, 120)\n    node c2 at (300, 340)\n    wire a -> b via (120, 80)\n    wire b -> c via (250, 100)\n    wire b2 -> c2 via (250, 320)\n}\n",
    );
    assert_eq!(edited.renamed, renamed(&[("b", "b2"), ("c", "c2")]));
}

#[test]
fn a_paste_refuses_a_text_without_a_function() {
    let error = refused(TWO, paste("labcraft 1\n\nfn g( {\n", 0, 0), "params.invalid");
    assert_eq!(error.parameter, Some("text"));
    let error = refused(TWO, paste("labcraft 1\n\ntype T = struct {\n    x: f64,\n}\n", 0, 0), "params.invalid");
    assert_eq!(error.parameter, Some("text"));
    let error = refused(TWO, paste(COPIED, 2_000_000, 0), "params.invalid");
    assert_eq!(error.parameter, Some("at"));
    let large = format!("{COPIED}{}", "\n".repeat(crate::MAX_FRAGMENT));
    assert_eq!(refused(TWO, paste(&large, 0, 0), "file.too_large").parameter, Some("text"));
}

#[test]
fn a_suffix_is_free_of_the_names_that_the_structures_of_the_fragment_bind() {
    // `v` is taken; `v2` is the carry of the loop, so the line becomes `v3`, and the loop reads it still (R-3). The
    // clauses fit on the line of the loop (spec 5.2, 100 characters).
    let fragment = "labcraft 1\n\nuse core\n\nfn g() -> () {\n    v = core.abs(1)\n    s = loop\n        carry v2 = 0\n    {\n        w = core.add(v, v2)\n        next v2 = w\n        until true\n    }\n}\n";
    let before = "use core\n\nfn f(x: f64) -> (y: f64) {\n    v = core.add(x, 1)\n    y = v\n}\n";
    let edited = gives(
        before,
        paste(fragment, 0, 0),
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    v = core.add(x, 1)\n    v3 = core.abs(1)\n    s = loop carry v2 = 0 {\n        w = core.add(v3, v2)\n        next v2 = w\n        until true\n    }\n    y = v\n}\n",
    );
    assert_eq!(edited.renamed, renamed(&[("v", "v3")]));
}

/// Notation 2.4 (N-14) and commands.md 6.7: the first name of a path that the fragment does not bind stays as it is written, `a2.low`, so `a`,
/// which is taken, does not take the name `a2`: the path would read a field of it.
#[test]
fn a_suffix_is_free_of_the_paths_that_the_fragment_keeps() {
    gives(
        TWO,
        paste("labcraft 1\n\nuse core\n\nfn clipboard() -> () {\n    a = core.abs(1.0)\n    s = core.abs(a2.low)\n}\n", 0, 0),
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(x, 1)\n    a3 = core.abs(1.0)\n    b = core.mul(a, 2)\n    s = core.abs(a2.low)\n    y = b\n}\n",
    );
}

#[test]
fn a_name_that_only_a_structure_of_the_fragment_binds_is_read_from_outside_after_it() {
    // `w` reads a `v` that only the arm binds: from outside, so a hole, never the `v` of the function. The input `t`
    // is not pasted: the selector gets a hole. The arm's `v` is taken: `v2`. `visa` is named by nothing: no `use`.
    let fragment = "labcraft 1\n\nuse core\nuse visa\n\nfn g(t: bool) -> () {\n    m = match t {\n        true => {\n            v = core.abs(1)\n            yield v\n        }\n        false => yield 0\n    }\n    w = core.neg(v)\n}\n";
    let before = "use core\n\nfn f(x: f64) -> (y: f64) {\n    v = core.add(x, 1)\n    y = v\n}\n";
    gives(
        before,
        paste(fragment, 0, 0),
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    m = match ? {\n        true => {\n            v2 = core.abs(1)\n            yield v2\n        }\n        false => yield 0\n    }\n    v = core.add(x, 1)\n    w = core.neg(?)\n    y = v\n}\n",
    );
}

#[test]
fn a_copy_counts_within_the_bounds_of_a_coordinate() {
    // From the corner (-1000000, 0), `b` would be at 2000000, past the bound of spec 11.
    let wide = "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(x, 1)\n    b = core.abs(x)\n    y = b\n}\n\nlayout {\n    node a at (-1000000, 0)\n    node b at (1000000, 0)\n}\n";
    assert_eq!(copy(wide, &["a", "b"]).map_err(|error| (error.code, error.parameter)), Err(("params.invalid", Some("nodes"))));
}

#[test]
fn a_copy_keeps_the_route_of_an_order_wire() {
    // `x` comes from outside: the last positional input, left out; the `after:` stays, `#beep` is copied.
    let before = "use core\nuse sound\n\nfn f(x: f64) -> (y: f64) {\n    #beep: sound.beep()\n    a = core.abs(x, after: #beep)\n    y = a\n}\n\nlayout {\n    node #beep at (10, 10)\n    node a at (110, 30)\n    wire #beep -> a via (60, 20)\n}\n";
    let copied = copy(before, &["#beep", "a"]).unwrap_or_else(|error| panic!("{error:?}"));
    for line in [
        "use core\nuse sound\n",
        "    a = core.abs(after: #beep)\n",
        "    node #beep at (0, 0)\n",
        "    node a at (100, 20)\n",
        "    wire #beep -> a via (50, 10)\n",
    ] {
        assert!(copied.contains(line), "{line:?} in {copied}");
    }
}

/// The body of `f`: `node d` and `wire w -> d.a` are the entries of the call, since `d = SECOND` designates nothing (spec 11).
const BESIDE_A_SECOND_NAME: &str = "use core\n\nfn f(x: f64, c: bool, step: Step) -> () {\n    m = match c {\n        true => {\n            w = core.abs(x)\n            d = core.add(w, 1)\n            yield d\n        }\n        false => {\n            d = SECOND\n            e = core.abs(d)\n            yield e\n        }\n    }\n}\n\nlayout {\n    node d at (16, 24) view compact\n    node e at (64, 24)\n    node m at (40, 80)\n    wire d -> e via (32, 40)\n    wire w -> d.a via (8, 48)\n}\n";

/// #956, commands.md 6.7: `x` and `step` stay behind, so the second name `d` of a value of theirs becomes a hole, a node (9.1). It takes a
/// suffix, its reader and the route of its wire follow, and the entries of `layout` still name the call. The text of the function itself
/// pastes as its copy does, but that the paste gives the suffix, and says it.
#[test]
fn a_node_keeps_its_entries_beside_a_hole_that_had_its_name() {
    let holds = "    m = match ? {\n        true => {\n            w = core.abs()\n            d = core.add(w, 1)\n            yield d\n        }\n        false => {\n            d2 = ?\n            e = core.abs(d2)\n            yield e\n        }\n    }\n";
    let layout = |at: &str| {
        format!(
            "\nlayout {{\n    node d at (16, 24) view compact\n    node e at (64, 24)\n    node m at {at}\n    wire d2 -> e via (32, 40)\n    wire w -> d.a via (8, 48)\n}}\n"
        )
    };
    let copied = format!("labcraft 1\n\nuse core\n\nfn clipboard() -> () {{\n{holds}}}\n{}", layout("(0, 0)"));
    let pasted = format!(
        "use core\n\nfn f(x: f64) -> (y: f64) {{\n    a = core.add(x, 1)\n    b = core.mul(a, 2)\n{holds}    y = b\n}}\n{}",
        layout("(400, 200)")
    );
    for second in ["x", "step.low"] {
        let before = BESIDE_A_SECOND_NAME.replace("SECOND", second);
        assert_eq!(copy(&before, &["m"]).as_deref(), Ok(copied.as_str()), "d = {second}");
        for (fragment, names) in [(&copied, &[][..]), (&text(&before), &[("d", "d2")][..])] {
            let edited = gives(TWO, paste(fragment, 400, 200), &pasted);
            assert_eq!(edited.renamed, renamed(names), "d = {second}");
        }
    }
}

/// The hole can be the line outside, and the node the one in the arm, which hides it there (R-3).
#[test]
fn a_node_in_an_arm_keeps_its_entry_beside_a_hole_outside() {
    let arm = "    m = match true {\n        true => {\n            d = core.add(1, 2)\n            yield d\n        }\n        false => yield 1.0\n    }\n";
    let fragment = format!(
        "labcraft 1\n\nuse core\n\nfn g(x: f64) -> () {{\n    d = x\n{arm}    t = core.abs(d)\n}}\n\nlayout {{\n    node d at (16, 24)\n    node m at (40, 80)\n}}\n"
    );
    let edited = super::run(&text(TWO), paste(&fragment, 40, 80)).unwrap_or_else(|error| panic!("{error:?}"));
    let after = edited.texts.get(FILE).map(String::as_str).unwrap_or_default();
    for kept in ["    d2 = ?\n", arm, "    t = core.abs(d2)\n", "    node d at (16, 24)\n"] {
        assert!(after.contains(kept), "{kept:?} in {after}");
    }
}

/// Two arms have such a line, and `d3` is a value of the text: the holes are `d2` and `d4`, in the order of the arms (N-14).
#[test]
fn each_hole_beside_one_node_takes_the_next_free_name() {
    let before = "use core\n\nfn f(x: f64, n: i64) -> () {\n    m = match n {\n        0 => {\n            d = x\n            a = core.abs(d)\n            yield a\n        }\n        1 => {\n            d = x\n            b = core.abs(d)\n            yield b\n        }\n        _ => {\n            d3 = core.abs(1.0)\n            d = core.add(d3, 1)\n            yield d\n        }\n    }\n}\n\nlayout {\n    node d at (16, 24)\n    node m at (40, 80)\n}\n";
    let copied = copy(before, &["m"]).unwrap_or_else(|error| panic!("{error:?}"));
    for kept in [
        "    d2 = ?\n            a = core.abs(d2)\n",
        "    d4 = ?\n            b = core.abs(d4)\n",
        "    d = core.add(d3, 1)\n",
        "    node d at (16, 24)\n",
    ] {
        assert!(copied.contains(kept), "{kept:?} in {copied}");
    }
}

/// The value `k` that `t` reads stays behind, so the route of its wire does too (commands.md 6.7). The `k` that the arm of `n` binds is
/// another value (R-3), and comes with `n`.
#[test]
fn a_copy_leaves_the_route_of_a_value_that_stays_behind() {
    let before = "use core\n\nfn f(x: f64, c: bool) -> () {\n    k = core.abs(x)\n    n = match c {\n        true => {\n            k = core.abs(x)\n            yield k\n        }\n        false => yield 1.0\n    }\n    t = core.add(n, k)\n}\n\nlayout {\n    node n at (40, 80)\n    node t at (240, 120)\n    wire k -> t.b via (120, 40)\n    wire n -> t.a via (200, 80)\n}\n";
    let copied = "labcraft 1\n\nuse core\n\nfn clipboard() -> () {\n    n = match ? {\n        true => {\n            k = core.abs()\n            yield k\n        }\n        false => yield 1.0\n    }\n    t = core.add(n)\n}\n\nlayout {\n    node n at (0, 0)\n    node t at (200, 40)\n    wire n -> t.a via (160, 0)\n}\n";
    assert_eq!(copy(before, &["n", "t"]).as_deref(), Ok(copied));
}

/// Commands.md 6.7: a copy and a paste keep the route of a value that an arm of `n` binds, up to the end of the arm, and leave that of the
/// `k` outside, which `n` and `t` read by the same name (R-3): the input `k` of a text is not pasted (9.1).
#[test]
fn a_copy_and_a_paste_tell_the_routes_of_two_values_of_one_name_apart() {
    let nodes = |c: &str, k: &str, t: &str| {
        format!(
            "    n = match {c} {{\n        true => {{\n            k = core.abs(1.0)\n            yield k\n        }}\n        false => yield {k}\n    }}\n    t = core.add({t})\n"
        )
    };
    let layout = |outside: &str| format!("\nlayout {{\n    node n at (0, 0)\n    node t at (200, 40)\n{outside}    wire n -> t.a via (160, 0)\n}}\n");
    let inside = "    wire k -> n via (8, 8)\n";
    let of_two = "    wire k -> n.k via (16, 16)\n    wire k -> t.b via (80, -40)\n";
    // Each arm yields its `k` when the second reads the one outside: no entry tells these two wires apart (spec 11).
    for (k, entries, kept) in [("1.0", format!("{inside}    wire k -> t.b via (80, -40)\n"), inside), ("k", of_two.to_owned(), "")] {
        let program = |head: &str, first: &str| format!("use core\n\nfn {head} -> () {{\n{first}{}}}\n{}", nodes("c", k, "n, k"), layout(&entries));
        let hole = if k == "k" { "?" } else { k };
        let copied = format!("labcraft 1\n\nuse core\n\nfn clipboard() -> () {{\n{}}}\n{}", nodes("?", hole, "n"), layout(kept));
        assert_eq!(copy(&program("f(x: f64, c: bool)", "    k = core.abs(x)\n"), &["n", "t"]).as_deref(), Ok(copied.as_str()), "{k}");
        let pasted = format!(
            "use core\n\nfn f(x: f64) -> (y: f64) {{\n    a = core.add(x, 1)\n    b = core.mul(a, 2)\n{}    y = b\n}}\n{}",
            nodes("?", hole, "n"),
            layout(kept)
        );
        gives(TWO, paste(&text(&program("g(k: f64, c: bool)", "")), 0, 0), &pasted);
    }
}

/// Spec 11: `d = x` and `ys = v` only give a wire a second name, so the entries of `d` and `ys` are those of the nodes copied: the
/// view, the size of the frame, and the wire between the two nodes, counted from their corner.
#[test]
fn a_copy_of_a_node_beside_a_line_of_its_name_has_its_entries() {
    let two = "labcraft 1\n\nuse core\n\nfn clipboard() -> () {\n    a = core.abs()\n    d = core.add(a, 1)\n}\n\nlayout {\n    node a at (0, 0)\n    node d at (120, 0) view compact\n    wire a -> d.a via (80, 16)\n}\n";
    assert_eq!(copy(&two_beside_a_second_name("d"), &["a", "@7"]).as_deref(), Ok(two));
    let sized = "labcraft 1\n\nfn clipboard() -> () {\n    ys = for item in [1.0, 2.0] {\n        collect item\n    }\n}\n\nlayout {\n    frame ys size (320, 200)\n    node ys at (0, 0)\n}\n";
    assert_eq!(copy(SIZED, &["@11"]).as_deref(), Ok(sized));
}

/// A node copied with the structure that holds the line `d = w` keeps its entries, in the copy and once pasted, (400, 200) further.
#[test]
fn a_node_copied_with_a_line_of_its_name_is_pasted_with_its_entries() {
    let before = beside_a_second_name(
        "    w = core.abs(x)\n    d = core.add(w, 1)\n",
        "d",
        "    node d at (160, 80) view compact\n    node m at (280, 80)\n    node w at (40, 80)\n    wire w -> d.a via (120, 96)\n",
    )
    .replace("d = x", "d = w");
    let nodes = "    w = core.abs()\n    d = core.add(w, 1)\n    m = match ? {\n        true => {\n            d = w\n            yield d\n        }\n        false => yield d\n    }\n";
    let copied = format!(
        "labcraft 1\n\nuse core\n\nfn clipboard() -> () {{\n{nodes}}}\n\nlayout {{\n    node d at (120, 0) view compact\n    node m at (240, 0)\n    node w at (0, 0)\n    wire w -> d.a via (80, 16)\n}}\n"
    );
    assert_eq!(copy(&before, &["w", "@7", "m"]).as_deref(), Ok(copied.as_str()));
    gives(
        TWO,
        paste(&copied, 400, 200),
        &format!(
            "use core\n\nfn f(x: f64) -> (y: f64) {{\n    a = core.add(x, 1)\n    b = core.mul(a, 2)\n{nodes}    y = b\n}}\n\nlayout {{\n    node d at (520, 200) view compact\n    node m at (640, 200)\n    node w at (400, 200)\n    wire w -> d.a via (480, 216)\n}}\n"
        ),
    );
}

/// `y` is taken, so both lines `y` of the fragment are `y2` (N-14), and `node y` is the entry of the one that draws a node. The wire
/// `m -> y` ends at the output of the fragment, which is not pasted, so its entry stays behind.
#[test]
fn a_paste_takes_the_entry_of_a_node_and_leaves_that_of_the_output_of_its_name() {
    let fragment = text(&node_beside_an_output());
    gives(
        TWO,
        paste(&fragment, 400, 200),
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(x, 1)\n    b = core.mul(a, 2)\n    m = match ? {\n        true => {\n            y2 = core.abs()\n            yield y2\n        }\n        false => yield ?\n    }\n    y2 = m\n    y = b\n}\n\nlayout {\n    node y2 at (16, 24) view compact\n}\n",
    );
}

/// Spec 11: `z = m` gives the wire of `m` a second name, and `wire z -> y` ends at the output `y`, which a copy or a paste does not
/// take. The entry stays behind, though the node `y` of the arm comes, and `z` too.
#[test]
fn the_wire_to_an_output_by_a_second_name_stays_behind() {
    let program = by_a_second_name(&node_beside_an_output());
    let copied = "labcraft 1\n\nuse core\n\nfn clipboard() -> () {\n    m = match ? {\n        true => {\n            y = core.abs()\n            yield y\n        }\n        false => yield ?\n    }\n    z = m\n}\n\nlayout {\n    node y at (16, 24) view compact\n}\n";
    assert_eq!(copy(&program, &["m", "z"]).as_deref(), Ok(copied));
    gives(
        TWO,
        paste(&text(&program), 400, 200),
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(x, 1)\n    b = core.mul(a, 2)\n    m = match ? {\n        true => {\n            y2 = core.abs()\n            yield y2\n        }\n        false => yield ?\n    }\n    y2 = m\n    z = m\n    y = b\n}\n\nlayout {\n    node y2 at (16, 24) view compact\n}\n",
    );
}

/// Spec 11: `wire k -> y` ends at the node `y` of the arm, a call or an array that reads `k`, so a copy and a paste of that arm take its
/// entry. The entry `wire m -> y`, whose name the line of the output reads, stays behind.
#[test]
fn the_wire_that_a_node_reads_by_a_second_name_comes_with_the_node() {
    let layout = |y: &str| format!("layout {{\n    node {y} at (16, 24) view compact\n    wire k -> {y} via (8, 32)\n}}\n");
    for node in ["core.abs(k)", "[k, 1.0]"] {
        let program = node_that_reads_beside_an_output("y").replace("core.abs(k)", node);
        let nodes = |y: &str| {
            format!(
                "    m = core.abs()\n    n = match ? {{\n        true => {{\n            k = m\n            {y} = {node}\n            yield {y}\n        \
                 }}\n        false => yield ?\n    }}\n"
            )
        };
        let copied = format!("labcraft 1\n\nuse core\n\nfn clipboard() -> () {{\n{}}}\n\n{}", nodes("y"), layout("y"));
        assert_eq!(copy(&program, &["m", "n"]).as_deref(), Ok(copied.as_str()), "{node}");
        let pasted = format!(
            "use core\n\nfn f(x: f64) -> (y: f64) {{\n    a = core.add(x, 1)\n    b = core.mul(a, 2)\n{}    y2 = m\n    y = b\n}}\n\n{}",
            nodes("y2"),
            layout("y2")
        );
        gives(TWO, paste(&text(&program), 400, 200), &pasted);
    }
}

/// Spec 11: `wire k -> y.x` names the wire into the node `y` of the arm by its input, so `wire k -> y` is that of the output, which a
/// copy and a paste do not take. Pasted, the node is `y2`, since the function has an output `y` (commands.md 6.7), and the points stay,
/// counted in the frame of the arm.
#[test]
fn a_copy_and_a_paste_leave_the_wire_whose_input_another_entry_names() {
    let program = node_that_reads_beside_an_output("y")
        .replace("    wire k -> y via (8, 32)\n", "    wire k -> y via (8, 32)\n    wire k -> y.x via (16, 16)\n");
    let wires = |text: &str| text.lines().filter(|line| line.contains("wire ")).map(str::to_owned).collect::<Vec<_>>();
    let copied = copy(&program, &["n"]).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(wires(&copied), ["    wire k -> y.x via (16, 16)"], "{copied}");
    let edited = super::run(&text(TWO), paste(&text(&program), 400, 200)).unwrap_or_else(|error| panic!("{error:?}"));
    let pasted = edited.texts.get(FILE).map(String::as_str).unwrap_or_default();
    assert_eq!(wires(pasted), ["    wire k -> y2.x via (16, 16)"], "{pasted}");
}

/// Spec 11 and commands.md 6.7: `wire y -> y` goes from the node `y` to the output that it gives, and `wire m -> y`, beside `y = m`, to that
/// output too. A copy and a paste take no output, so these entries stay behind. An array that gives an output is a node in the copy, and once
/// pasted (spec 5.1), so the route of its wire comes. `y` is taken in the function: `y2` (N-14).
#[test]
fn a_copy_and_a_paste_leave_the_routes_to_the_outputs() {
    for (y, given, entries, kept) in [
        ("f64", "core.add(m, 1)", "    wire m -> y via (120, 40)\n    wire y -> y via (300, 40)\n", "    wire m -> y via (120, 40)\n"),
        ("f64", "m", "    wire m -> y via (300, 40)\n", ""),
        ("[f64]", "[m, 1.0]", "    wire m -> y.0 via (120, 40)\n", "    wire m -> y.0 via (120, 40)\n"),
    ] {
        let layout = |entries: &str| if entries.is_empty() { String::new() } else { format!("\nlayout {{\n{entries}}}\n") };
        let program = format!("use core\n\nfn f(x: f64) -> (y: {y}) {{\n    m = core.abs(x)\n    y = {given}\n}}\n{}", layout(entries));
        let copied = format!("use core\n\nfn clipboard() -> () {{\n    m = core.abs()\n    y = {given}\n}}\n{}", layout(kept));
        assert_eq!(copy(&program, &["m", "y"]).as_deref(), Ok(text(&copied).as_str()), "{given}");
        let pasted = format!(
            "use core\n\nfn f(x: f64) -> (y: f64) {{\n    a = core.add(x, 1)\n    b = core.mul(a, 2)\n    m = core.abs()\n    y2 = {given}\n    y = b\n}}\n{}",
            layout(&kept.replace("-> y", "-> y2"))
        );
        gives(TWO, paste(&text(&program), 0, 0), &pasted);
    }
    // `#y` is the label of the node `k`, whatever output has the name `y`.
    let nodes = |m: &str| format!("    m = core.abs({m})\n    #y: k = core.abs(m)\n");
    let layout = "\nlayout {\n    wire m -> #y via (120, 40)\n}\n";
    let labelled = format!("use core\n\nfn f(x: f64) -> (y: f64, z: f64) {{\n{}    y = m\n    z = k\n}}\n{layout}", nodes("x"));
    let copied = text(&format!("use core\n\nfn clipboard() -> () {{\n{}}}\n{layout}", nodes("")));
    assert_eq!(copy(&labelled, &["m", "#y"]).as_deref(), Ok(copied.as_str()));
}

/// Loops named as outputs of the function, each around the next one, and `wire w -> eN` for each: `w` is a second name of the value that the
/// output takes, and no loop reads it, so each route goes to an output (spec 11) and stays behind. What a loop holds is walked for
/// that, and each walk is paid from the budget of the entries: past it, the routes that are left come with the loops (commands.md 6.7).
#[test]
fn the_loops_named_as_outputs_are_paid_from_the_budget_of_the_entries() {
    let copied = |loops: usize, elements: usize| {
        let names: Vec<String> = (0..loops).map(|at| format!("e{at:02}")).collect();
        let outputs: String = names.iter().map(|name| format!("{name}: [f64], ")).collect();
        let starts: String = names.iter().map(|name| format!("{name} = for i{name} in xs {{\n")).collect();
        let array = vec!["1.0"; elements].join(", ");
        let ends: String = names.iter().skip(1).rev().map(|name| format!("last {name}\n}}\n")).collect();
        let gives: String = names.iter().map(|name| format!("{name} = m\n")).collect();
        let wires: String = names.iter().map(|name| format!("    wire w -> {name} via (8, 8)\n")).collect();
        let before = format!(
            "fn f(x: [f64], xs: [f64], c: bool) -> ({outputs}y: [f64]) {{\nm = [1.0]\nw = m\ny = match c {{\ntrue => {{\n\
             {starts}a = [{array}]\nlast a\n}}\n{ends}yield e00\n}}\nfalse => yield x\n}}\n{gives}}}\n\nlayout {{\n{wires}}}\n"
        );
        let copied = copy(&before, &["m", "w", "y"]).unwrap_or_else(|error| panic!("{error:?}"));
        copied.lines().filter(|line| line.starts_with("    wire w -> ")).count()
    };
    assert_eq!(copied(40, 1), 0);
    let past_the_budget = copied(40, 20_000);
    assert!((1..40).contains(&past_the_budget), "{past_the_budget} routes of 40");
}

/// Whether an entry ends at an output is asked of one table of the wires. This test guards against a timeout: with this many
/// entries into a node that has the name of an output, a walk of the body for each entry takes about a minute instead of a second. It
/// asserts no bound on the cost.
#[test]
fn a_copy_beside_many_wires_into_a_node_that_has_the_name_of_an_output_is_linear() {
    let many = 50_000;
    let values: String = (0..many).map(|at| format!("    s{at:06} = core.abs(x)\n")).collect();
    let array = (0..many).map(|at| format!("s{at:06}")).collect::<Vec<_>>().join(", ");
    let wires: String = (0..many).map(|at| format!("    wire s{at:06} -> y via (8, 8)\n")).collect();
    let before = format!(
        "use core\n\nfn f(x: f64, v: [f64], c: bool) -> (y: [f64]) {{\n    a = core.abs(x)\n{values}    t = match c {{\n        true => {{\n            \
         y = [{array}]\n            yield y\n        }}\n        false => yield v\n    }}\n    y = t\n}}\n\nlayout {{\n{wires}}}\n"
    );
    let copied = "labcraft 1\n\nuse core\n\nfn clipboard() -> () {\n    a = core.abs()\n}\n";
    assert_eq!(copy(&before, &["a"]).as_deref(), Ok(copied));
}

/// An array gives the output `y`, and the line `y = w` of an arm only gives a name, so each entry asks whether it ends at the output.
/// This test guards against a timeout: 14,000 bodies bind `v`, and comparing their wires with those of the output for each of the 80,000
/// entries takes far longer. It asserts no bound on the cost.
#[test]
fn a_copy_beside_many_wires_of_a_name_that_many_bodies_bind_is_linear() {
    let (bodies, entries) = (14_000, 80_000);
    let nodes: String = (0..bodies)
        .map(|at| {
            format!("    q{at:05} = match c {{\n        true => {{\n            v = core.abs(x)\n            yield v\n        }}\n        false => yield x\n    }}\n")
        })
        .collect();
    let array = (0..bodies).map(|at| format!("q{at:05}")).collect::<Vec<_>>().join(", ");
    let wires = "    wire v -> y via (8, 8)\n".repeat(entries);
    let before = format!(
        "use core\n\nfn f(x: f64, w: [f64], c: bool) -> (y: [f64], z: [f64]) {{\n    a = core.abs(x)\n{nodes}    t = match c {{\n        true => {{\n            \
         y = w\n            yield y\n        }}\n        false => yield w\n    }}\n    y = [{array}]\n    z = t\n}}\n\nlayout {{\n{wires}}}\n"
    );
    let copied = "labcraft 1\n\nuse core\n\nfn clipboard() -> () {\n    a = core.abs()\n}\n";
    assert_eq!(copy(&before, &["a"]).as_deref(), Ok(copied));
}

/// The arm of `m` holds 20,000 nodes that read `k`, which stays behind. This test guards against a timeout: a walk of that arm for each node
/// takes far longer. It asserts no bound on the cost.
#[test]
fn a_copy_of_an_arm_of_many_nodes_that_read_a_value_outside_is_linear() {
    let arm = |c: &str, k: &str, x: &str| {
        let lines: String = (0..20_000).map(|at| format!("            d{at:05} = core.add({k}, {at}.5)\n")).collect();
        format!("    m = match {c} {{\n        true => {{\n{lines}            yield d00000\n        }}\n        false => yield {x}\n    }}\n")
    };
    let before =
        format!("use core\n\nfn p(x: f64, ok: bool) -> (y: f64) {{\n    k = core.abs(x)\n{}    y = core.add(k, m)\n}}\n", arm("ok", "k", "x"));
    let copied = copy(&before, &["m"]).unwrap_or_else(|error| panic!("{error:?}"));
    assert!(copied == text(&format!("use core\n\nfn clipboard() -> () {{\n{}}}\n", arm("?", "?", "?"))), "a node keeps `k`, or another line changed");
}

/// Structures in the order of a body (spec 5.2). From inside, a wire goes to each end of theirs: `v` and `n` to a `yield` of `m`, `t` to the
/// `next` and `stop` to the `until` of `n`, `u` to the `last` of `p`, the label `#inc` to the `next` of `q`, `w` to the `collect` of `ys`.
const STRUCTURES: &str = "    n = loop carry s = 0.0 {
        stop = core.lt(s, 1.0)
        t = core.add(s, 1.0)
        next s = t
        until stop
    }
    m = match ? {
        true => {
            v = core.abs(1.0)
            yield v
        }
        false => yield n
    }
    p = for item in [1.0, 2.0] {
        u = core.abs(item)
        last u
    }
    q = loop carry r = m {
        #inc: next r = core.add(r, 1.0)
        until true
    }
    ys = for item in [1.0, 2.0] {
        w = core.abs(item)
        collect w
    }
";

/// The `layout` of [`STRUCTURES`], whose corner is at (`x`, `y`). Two wires are in the frame of the structures, `m -> q.r`, to the start of a
/// carry, and `n -> m.n`, to the edge of `m`, which `n` crosses. The others end at a structure from inside, so their points are in its frame,
/// like the places of the nodes that it holds (spec 11).
fn entries_of_structures(x: i64, y: i64) -> String {
    let outer = |dx: i64, dy: i64| format!("({}, {})", x + dx, y + dy);
    format!(
        "layout {{
    node m at {}
    node n at {}
    node p at {}
    node q at {}
    node stop at (16, 24)
    node t at (16, 96)
    node ys at {}
    wire #inc -> q.r via (80, 48)
    wire m -> q.r via {}
    wire n -> m via (24, 56)
    wire n -> m.n via {}
    wire stop -> n via (80, 40)
    wire t -> n.s via (80, 112)
    wire u -> p via (80, 32)
    wire v -> m via (80, 24)
    wire w -> ys via (80, 40)
}}
",
        outer(160, 0),
        outer(0, 0),
        outer(0, 160),
        outer(320, 0),
        outer(0, 320),
        outer(280, 40),
        outer(120, 80),
    )
}

/// Spec 11: "a structure that moves moves what it holds, and its entries do not change". A copy counts the structures from their corner,
/// (40, 80), and a paste puts that corner at (400, 200). Both leave the routes to the ends of the structures from inside as they are.
#[test]
fn a_copy_and_a_paste_keep_the_routes_to_the_ends_of_a_structure() {
    let nodes = ["m", "n", "p", "q", "ys"];
    let before = format!("use core\n\nfn f() -> () {{\n{STRUCTURES}}}\n\n{}", entries_of_structures(40, 80));
    let copied = text(&format!("use core\n\nfn clipboard() -> () {{\n{STRUCTURES}}}\n\n{}", entries_of_structures(0, 0)));
    assert_eq!(copy(&before, &nodes).as_deref(), Ok(copied.as_str()));
    let pasted = format!(
        "use core\n\nfn f(x: f64) -> (y: f64) {{\n    a = core.add(x, 1)\n    b = core.mul(a, 2)\n{STRUCTURES}    y = b\n}}\n\n{}",
        entries_of_structures(400, 200)
    );
    gives(TWO, paste(&copied, 400, 200), &pasted);
}

/// Spec 11: `wire a -> m` names the wire of `a` inside the loop `m`, which collects `a` by a second name, so its points stay when a copy counts the
/// loops from their corner, (40, 80). One wire has a second name for each loop, or one name is bound in each. This test guards against a timeout:
/// a walk of the names of the wire, or of the values of the name, for each entry takes far longer. It asserts no bound on the cost.
#[test]
fn a_copy_of_many_loops_that_read_a_second_name_is_linear() {
    let many = 20_000;
    let each = |line: &dyn Fn(usize) -> String| (0..many).map(line).collect::<String>();
    let second_names = each(&|at| format!("    b{at:05} = a\n"));
    let collect = each(&|at| format!("    m{at:05} = for item in [1.0] {{\n        collect b{at:05}\n    }}\n"));
    let bind = each(&|at| format!("    m{at:05} = for item in [1.0] {{\n        a = core.abs(item)\n        b = a\n        collect b\n    }}\n"));
    let wires = each(&|at| format!("    wire a -> m{at:05} via (8, 8)\n"));
    let loops = (0..many).map(|at| format!("m{at:05}"));
    let mut wrong = Vec::new();
    for (node, lines, others) in [
        ("a", format!("    a = core.abs(1.0)\n{second_names}{collect}"), (0..many).map(|at| format!("b{at:05}")).collect::<Vec<_>>()),
        ("k", format!("    k = core.abs(1.0)\n{bind}"), Vec::new()),
    ] {
        let program =
            |name: &str, at: &str| format!("use core\n\nfn {name}() -> () {{\n{lines}}}\n\nlayout {{\n    node {node} at {at}\n{wires}}}\n");
        let names: Vec<String> = std::iter::once(node.to_owned()).chain(others).chain(loops.clone()).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let copied = copy(&program("f", "(40, 80)"), &names).unwrap_or_else(|error| panic!("{error:?}"));
        if copied != text(&program("clipboard", "(0, 0)")) {
            let moved = copied.lines().filter(|line| line.starts_with("    wire ") && !line.ends_with(" via (8, 8)")).count();
            wrong.push(format!("beside `{node}`, {moved} routes moved of {many}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_line_of_a_loop_goes_with_its_loop() {
    // `next`, `collect` and `until` belong in a loop; a paste goes into the body of the function until step 5.
    let fragment = "labcraft 1\n\nuse core\n\nfn g(a: f64) -> () {\n    next a = core.abs(a)\n}\n";
    assert_eq!(refused(TWO, paste(fragment, 0, 0), "params.invalid").parameter, Some("text"));
}

#[test]
fn a_paste_renames_a_value_of_the_file_named_after_a_library_that_it_imports() {
    // #317: the file had a value `visa`; the fragment brings `use visa`. The value takes a suffix (N-14), its reader
    // follows, and `renamed` says so. `s` comes before `visa2` (spec 5.2).
    let fragment = "labcraft 1\n\nuse visa\n\nfn clipboard() -> () {\n    s, _ = visa.open(?)\n}\n";
    let before = "use core\n\nfn f(x: f64) -> (y: f64) {\n    visa = core.abs(x)\n    y = visa\n}\n";
    let edited = gives(
        before,
        paste(fragment, 0, 0),
        "use core\nuse visa\n\nfn f(x: f64) -> (y: f64) {\n    s, _ = visa.open(?)\n    visa2 = core.abs(x)\n    y = visa2\n}\n",
    );
    assert_eq!(edited.renamed, renamed(&[("visa", "visa2")]));
    // A constant of the fragment names the library (`visa.State.Open`): it stays. The value of the file takes a name that
    // the fragment does not bring either: `visa2` is the fragment's, so `visa3`.
    let fragment = "labcraft 1\n\nuse visa\n\nfn clipboard() -> () {\n    visa2 = visa.State.Open\n}\n";
    let edited = gives(
        before,
        paste(fragment, 0, 0),
        "use core\nuse visa\n\nfn f(x: f64) -> (y: f64) {\n    visa2 = visa.State.Open\n    visa3 = core.abs(x)\n    y = visa3\n}\n",
    );
    assert_eq!(edited.renamed, renamed(&[("visa", "visa3")]));
}

#[test]
fn a_paste_does_not_name_a_value_after_a_library_that_it_imports() {
    // The fragment brings `use visa` and a value `visa`: in the file that now imports `visa`, the value cannot bear its
    // name (R-1, `LC2014`), so it takes a suffix (N-14), as a name already taken does; a hole stays a hole, as `b2` above.
    let fragment = "labcraft 1\n\nuse core\nuse visa\n\nfn clipboard() -> () {\n    visa = core.abs(?)\n    s, _ = visa.open(?)\n}\n";
    let before = "use core\n\nfn f(x: f64) -> (y: f64) {\n    y = x\n}\n";
    let edited = gives(
        before,
        paste(fragment, 0, 0),
        "use core\nuse visa\n\nfn f(x: f64) -> (y: f64) {\n    s, _ = visa.open(?)\n    visa2 = core.abs(?)\n    y = x\n}\n",
    );
    assert_eq!(edited.renamed, renamed(&[("visa", "visa2")]));
}

/// Notation 2.7, "Its name" (decision of the owner, 2026-12-20, #741): a constant whose name nobody chose, `constant` or
/// that of an input that it feeds, numbered or not, is pasted under the next number of the same base; a name chosen takes
/// a suffix as before. The `string.concat` of these tests has an input `first`, then `parts`; `stage2` is chosen.
#[test]
fn a_constant_whose_name_nobody_chose_is_pasted_under_the_next_number() {
    let before = "use string\n\nfn f(x: f64) -> (y: f64) {\n    constant9 = 1.5\n    first = \"V\"\n    first2 = \"A\"\n    limit = 2.5\n    parts = \"B\"\n    stage2 = 3.5\n    t = string.concat(first, stage2)\n    u = string.concat(first2, parts)\n    y = x\n}\n";
    let pasted = |fragment: &str| {
        let edited = super::run(&text(before), paste(fragment, 0, 0)).unwrap();
        edited.renamed.iter().map(|found| (found.from.clone(), found.to.clone())).collect::<Vec<_>>()
    };
    let alone = |line: &str| pasted(&format!("labcraft 1\n\nfn clipboard() -> () {{\n    {line}\n}}\n"));
    let to = |from: &str, to: &str| vec![(from.to_owned(), to.to_owned())];
    assert_eq!(alone("constant9 = 1.5"), to("constant9", "constant10"));
    // Alone, what it is named after is in the function that it is pasted into; `first2` is taken, so `first3`.
    assert_eq!(alone("first = \"V\""), to("first", "first3"));
    assert_eq!(alone("first2 = \"A\""), to("first2", "first3"));
    // A variadic parameter, by its name.
    assert_eq!(alone("parts = \"B\""), to("parts", "parts2"));
    assert_eq!(alone("limit = 2.5"), to("limit", "limit2"));
    // `stage2` feeds an input `parts`: chosen, its digit is a part of it.
    assert_eq!(alone("stage2 = 3.5"), to("stage2", "stage2_2"));
    // With the node that reads it, the text of the fragment says it, whatever the function holds.
    let with_reader = pasted(
        "labcraft 1\n\nuse string\n\nfn clipboard() -> () {\n    limit = \"W\"\n    stage2 = \"X\"\n    w = string.concat(first: stage2)\n    z = string.concat(limit)\n}\n",
    );
    assert_eq!(with_reader, [to("limit", "limit2"), to("stage2", "stage2_2")].concat());
    let with_reader = pasted("labcraft 1\n\nuse string\n\nfn clipboard() -> () {\n    first2 = \"A\"\n    w = string.concat(first2)\n}\n");
    assert_eq!(with_reader, to("first2", "first3"));
    // What is no constant keeps the suffix of any name.
    assert_eq!(
        pasted("labcraft 1\n\nuse string\n\nfn clipboard() -> () {\n    constant9 = string.concat(\"a\")\n}\n"),
        to("constant9", "constant9_2")
    );
}

/// The copy of a constant whose number is the last one takes none past it, and the paste names it as any other (no
/// overflow): `constant18446744073709551615` taken gives `None`, `constant9` taken gives `constant10`.
#[test]
fn the_number_of_a_copy_stops_at_the_last_one() {
    let last = format!("constant{}", u64::MAX);
    let taken: std::collections::BTreeSet<String> = [last.clone(), "constant9".to_owned()].into_iter().collect();
    assert_eq!(crate::names::fresh_copy(&last, "constant", &taken), None);
    assert_eq!(crate::names::fresh_copy("constant9", "constant", &taken).as_deref(), Some("constant10"));
}

/// #907: a paste whose loops name many values that the panel refuses (`e0`, `e1`…) renames them all in one walk of the
/// fragment, not one walk per name. Each loop is renamed to a name that its header and its `collect` both carry. The time
/// bound is loose on purpose (a CI machine is slow): one walk per name took about 18 s at this size here, the paste now
/// about 3 s.
#[test]
#[expect(clippy::disallowed_methods, reason = "a native test, never built for WASM, where the clock traps")]
fn a_paste_with_many_refused_names_renames_them_in_one_walk() {
    const N: usize = 2000;
    let controls: String = (0..N).map(|i| format!("    control e{i}: button\n")).collect();
    let before = format!("use core\n\nfn f(x: f64) -> (y: f64) {{\n    y = x\n}}\n\npanel {{\n{controls}}}\n");
    let loops: String = (0..N).map(|i| format!("    ys{i} = for e{i} in ? {{\n        collect e{i}\n    }}\n")).collect();
    let fragment = format!("labcraft 1\n\nfn clipboard() -> () {{\n{loops}}}\n");
    let started = std::time::Instant::now();
    let edited = super::run(&text(&before), paste(&fragment, 0, 0));
    let elapsed = started.elapsed();
    let edited = edited.unwrap_or_else(|error| panic!("{error:?}"));
    // Each of the N loops takes a new name of its own, and the text binds and reads that name (in any order).
    assert_eq!(edited.renamed.len(), N);
    let text = edited.texts.get(FILE).map(String::as_str).unwrap_or_default();
    let given: std::collections::HashMap<&str, &str> = edited.renamed.iter().map(|renamed| (renamed.from.as_str(), renamed.to.as_str())).collect();
    assert_eq!(given.len(), N);
    let mut news = std::collections::HashSet::new();
    for i in 0..N {
        let to = given.get(format!("e{i}").as_str()).copied().unwrap_or_default();
        assert!(to.starts_with('e') && to != format!("e{i}"), "e{i} became {to:?}");
        assert!(news.insert(to), "{to:?} is given twice");
        assert!(text.contains(&format!("ys{i} = for {to} in ? {{\n        collect {to}\n")), "loop {i} in {text}");
    }
    assert!(elapsed < std::time::Duration::from_secs(8), "the paste with {N} refused names took {elapsed:?}");
}

/// #907: what a pasted text reads from outside is taken out in the order in which the text first reads it, here `p`, `q` and `v`, and a
/// positional argument goes only when none stands after it by then (commands.md 9.1). So `a` keeps a hole for `p`, whose turn comes while
/// `q` still stands after it, and `b` keeps none. The `p` of the loop is its own (R-3).
#[test]
fn a_paste_takes_out_each_value_from_outside_at_its_turn() {
    let fragment = "labcraft 1\n\nuse core\n\nfn clipboard() -> () {\n    a = core.add(p, q)\n    b = core.add(q, p)\n    c = core.add(b: q, a: p, after: (#l, q))\n    d = for p in v {\n        t = core.add(p, q)\n        collect t\n    }\n}\n";
    gives(
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    y = x\n}\n",
        paste(fragment, 0, 0),
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(?)\n    b = core.add()\n    c = core.add()\n    d = for p in ? {\n        t = core.add(p)\n        collect t\n    }\n    y = x\n}\n",
    );
}

/// #907: a paste takes out all that its text reads from outside in one walk of it, not one walk for each name: an argument, a label that
/// an `after:` waits for, the values of a variadic parameter and the elements of an array, which keep their places (commands.md 9.1). The
/// time bound is loose on purpose, as above: one walk for each name takes minutes at this size.
#[test]
#[expect(clippy::disallowed_methods, reason = "a native test, never built for WASM, where the clock traps")]
fn a_paste_that_reads_many_names_from_outside_takes_them_out_in_one_walk() {
    const N: usize = 20_000;
    let each = |line: &dyn Fn(usize) -> String| (0..N).map(line).collect::<String>();
    let names = (0..N).map(|at| format!("u{at:05}")).collect::<Vec<_>>().join(", ");
    let holes = vec!["?"; N].join(", ");
    let lines = |argument: &dyn Fn(usize) -> String, order: &dyn Fn(usize) -> String, values: &str| {
        let calls = each(&|at| format!("    a{at:05} = core.abs({})\n", argument(at)));
        let waits = each(&|at| format!("    b{at:05} = core.abs(1.0{})\n", order(at)));
        format!("{calls}{waits}    c = string.concat({values})\n    d = [{values}]\n")
    };
    let read = lines(&|at| format!("u{at:05}"), &|at| format!(", after: #l{at:05}"), &names);
    let taken_out = lines(&|_| String::new(), &|_| String::new(), &holes);
    let program = |lines: &str| format!("use core\nuse string\n\nfn f(x: f64) -> (y: f64) {{\n{lines}    y = x\n}}\n");
    let fragment = format!("labcraft 1\n\nuse core\nuse string\n\nfn clipboard() -> () {{\n{read}}}\n");
    let started = std::time::Instant::now();
    gives(&program(""), paste(&fragment, 0, 0), &program(&taken_out));
    let elapsed = started.elapsed();
    assert!(elapsed < std::time::Duration::from_secs(10), "the paste that reads {N} names and waits for {N} labels took {elapsed:?}");
}
