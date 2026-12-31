//! The `via` of a `wire` entry whose reader has the name of another node, in another body: the entry designates the wires that
//! match it (spec 11), not the nodes of the name. Which wires the file routes is read from the wires marked as the file's, each
//! by its body and by its reader as the reports write it (cli.md 4.3). A body has its rank in the function, depth first: 0 for
//! the function, then an arm, what it holds, and the next arm.

use super::{checked, drawing_of, drawing_that_says, wire_of};

/// The codes that `check` gives `main`, and the wires that its file routes.
fn routed(main: &str) -> (Vec<&'static str>, Vec<(usize, String)>) {
    let files = [("main.lcf", main)];
    let codes: Vec<&'static str> = checked(&files).0.report.diagnostics().iter().map(|found| found.code().as_str()).collect();
    let drawing = drawing_that_says(&files, &codes);
    let wires = drawing.groups.iter().filter_map(|group| group.wire.as_ref());
    let marked = wires.flat_map(|wire| wire.vias.iter().zip(&wire.readers).filter(|(via, _)| **via).map(|(_, (reader, _))| (wire.body, reader)));
    let mut marked: Vec<(usize, String)> = marked.map(|(body, reader)| (body, reader.clone().unwrap_or_default())).collect();
    marked.sort();
    (codes, marked)
}

/// A function whose output `y`, of type `ty`, is what two arms of these lines yield, with one `wire` entry.
fn two_arms(ty: &str, arms: [&str; 2], entry: &str) -> String {
    let [first, second] = arms.map(|lines| lines.lines().map(|line| format!("            {line}\n")).collect::<String>());
    format!(
        "labcraft 1\n\nuse core\nuse string\n\nfn main(x: f64, xs: [f64], z: string, c: bool) -> (y: {ty}) {{\n    y = match c {{\n        \
         true => {{\n{first}        }}\n        false => {{\n{second}        }}\n    }}\n}}\n\nlayout {{\n    wire {entry} via (16, 8)\n}}\n"
    )
}

/// Each arm has a node `t`, and only that of the first reads `w`: the wire `w -> t.a` goes through the point of its entry, (160, 24)
/// from the corner of the frame of its arm (spec 11), above `w`, which is placed at (40, 80).
#[test]
fn a_via_to_a_node_with_the_name_of_a_node_of_another_arm_is_kept() {
    let main = "labcraft 1\n\nuse core\n\nfn main(x: f64, c: bool) -> (y: f64) {\n    y = match c {\n        true => {\n            \
                w = core.abs(x)\n            t = core.add(w, 1)\n            yield t\n        }\n        false => {\n            \
                t = core.neg(x)\n            yield t\n        }\n    }\n}\n\nlayout {\n    node w at (40, 80)\n    wire w -> t.a via (160, 24)\n}\n";
    let drawing = drawing_of(main);
    let wire = wire_of(&drawing, "w").wire.as_ref().unwrap();
    let origin = drawing.bodies[wire.body].origin;
    let point = (origin.0 + 16_000, origin.1 + 2_400);
    let (_, path) = &wire.readers[0];
    let through = path.windows(2).any(|pair| {
        let [from, to] = [pair[0], pair[1]];
        (from.0.min(to.0)..=from.0.max(to.0)).contains(&point.0) && (from.1.min(to.1)..=from.1.max(to.1)).contains(&point.1)
    });
    assert_eq!((wire.body, wire.via, through), (1, true, true), "{point:?} in {path:?}");
}

/// The type of `y`, the lines of the two arms, the entries tried in turn, and the wires that each of them routes.
type Row = (&'static str, [&'static str; 2], &'static [&'static str], &'static [(usize, &'static str)]);

/// One wire matches each entry, whatever reads it, beside a node `t` of the other arm that it does not reach. Worked out by hand from
/// spec 11: the entry names the value and the input, or no input when the value reaches one alone, or one alone without a name; one
/// value at several places of one node counts as one wire, and all of them take the route. The selector has no form in the reports.
#[test]
fn an_entry_follows_the_one_wire_that_matches_it_among_the_nodes_of_a_name() {
    const NEG: &str = "t = core.neg(x)\nyield t";
    const TWICE: &str = "t = [x, x]\nyield t";
    const CONCAT: &str = "t = string.concat(z, z)\nyield t";
    let rows: [Row; 14] = [
        // A named input.
        ("f64", ["w = core.abs(x)\nt = core.add(w, 1)\nyield t", NEG], &["w -> t.a", "w -> t"], &[(1, "t.a")]),
        // An element of an array, by its place.
        ("[f64]", ["w = core.abs(x)\nt = [x, w]\nyield t", TWICE], &["w -> t.1", "w -> t"], &[(1, "t.1")]),
        // The values of a variadic parameter: one of them, then both.
        ("string", ["w = string.concat(z, \"a\")\nt = string.concat(w, w)\nyield t", CONCAT], &["w -> t.parts.1"], &[(1, "t.parts")]),
        (
            "string",
            ["w = string.concat(z, \"a\")\nt = string.concat(w, w)\nyield t", CONCAT],
            &["w -> t.parts", "w -> t"],
            &[(1, "t.parts"), (1, "t.parts")],
        ),
        // An order wire, from a value and from a label.
        ("f64", ["w = core.abs(x)\nt = core.add(x, 1, after: w)\nyield t", NEG], &["w -> t.after", "w -> t"], &[(1, "t.after")]),
        (
            "f64",
            ["#go: w = core.abs(x)\nt = core.add(x, 1, after: #go)\nu = core.add(t, w)\nyield u", NEG],
            &["#go -> t.after", "#go -> t"],
            &[(1, "t.after")],
        ),
        // A structure: its carry, a value from outside that crosses its edge, its selector.
        (
            "f64",
            ["w = core.abs(x)\nt = for v in xs, carry s = w {\n    next s = core.add(s, v)\n}\nyield t", NEG],
            &["w -> t.s", "w -> t"],
            &[(1, "t.s")],
        ),
        (
            "f64",
            ["w = core.abs(x)\nt = for v in xs, carry s = x {\n    a = core.add(s, v)\n    next s = core.add(a, w)\n}\nyield t", NEG],
            &["w -> t.w", "w -> t"],
            &[(1, "t.w")],
        ),
        (
            "f64",
            ["w = core.not(c)\nt = match w {\n    true => yield x\n    false => yield 0.0\n}\nyield t", NEG],
            &["w -> t.0", "w -> t"],
            &[(1, "")],
        ),
        // From inside it, to `next`, `until`, `collect` and `yield`.
        (
            "f64",
            ["t = for v in xs, carry s = x {\n    w = core.add(s, v)\n    next s = w\n}\nyield t", NEG],
            &["w -> t.s", "w -> t"],
            &[(2, "next.s")],
        ),
        (
            "f64",
            ["t = loop carry s = x {\n    n = core.add(s, 1)\n    w = core.ge(n, 10)\n    next s = n\n    until w\n}\nyield t", NEG],
            &["w -> t"],
            &[(2, "until")],
        ),
        ("[f64]", ["t = for v in xs {\n    w = core.neg(v)\n    collect w\n}\nyield t", TWICE], &["w -> t"], &[(2, "collect.0")]),
        (
            "f64",
            ["t = match c {\n    true => {\n        w = core.abs(x)\n        yield w\n    }\n    false => yield x\n}\nyield t", NEG],
            &["w -> t"],
            &[(2, "yield.0")],
        ),
        // `x` reaches both nodes: by the two places of the array, which have no name and are one wire, and by the input `x` of the other.
        ("[f64]", [TWICE, "t = core.neg(x)\nu = [t, t]\nyield u"], &["x -> t"], &[(1, "t.0"), (1, "t.1")]),
    ];
    let mut wrong = Vec::new();
    for (ty, arms, entries, expected) in rows {
        let expected: Vec<(usize, String)> = expected.iter().map(|&(body, reader)| (body, reader.to_owned())).collect();
        for entry in entries {
            let found = routed(&two_arms(ty, arms, entry));
            if found != (Vec::new(), expected.clone()) {
                wrong.push(format!("{entry} in {arms:?}: {found:?}, not {expected:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A name that two nodes and an output of the function bear designates the reader that the value goes to (spec 11): `w` goes to the
/// `t` of the first arm alone; `x` goes to the output `t`, without a name, and to the `t` of the second arm, by its input `x`.
#[test]
fn an_entry_follows_its_wire_when_two_nodes_and_an_output_have_the_name_of_its_reader() {
    let mut wrong = Vec::new();
    for (entry, expected) in [("w -> t", (1, "t.a")), ("w -> t.a", (1, "t.a")), ("x -> t", (0, "fn.t")), ("x -> t.x", (2, "t.x"))] {
        let main = format!(
            "labcraft 1\n\nuse core\n\nfn main(x: f64, c: bool) -> (y: f64, t: f64) {{\n    y = match c {{\n        true => {{\n            \
             w = core.abs(x)\n            t = core.add(w, 1)\n            yield t\n        }}\n        false => {{\n            \
             t = core.neg(x)\n            yield t\n        }}\n    }}\n    t = x\n}}\n\nlayout {{\n    wire {entry} via (16, 8)\n}}\n"
        );
        let found = routed(&main);
        if found != (Vec::new(), vec![(expected.0, expected.1.to_owned())]) {
            wrong.push(format!("{entry}: {found:?}, not {expected:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Several wires match each entry, which `check` calls ambiguous (`LC5006`, spec 11): none takes the route. In turn: a `w` and a `t`
/// that reads it in each arm; an outer value that the `t` of each arm reads; an array in each arm, whose places count as one wire for
/// each node; two named inputs of one `t`; a value that one `t` reads by its second name `v`; a label that a `t` waits for in its own
/// body and another in a body inside; an array and the output `t`, neither of which has a name for its input. No wire matches
/// `s -> t.s`, which has `LC5006` too: what goes to `next s` has no name (spec 11). Nor `w.a -> t.a`, since a wire starts at a value,
/// without a terminal (`LC5004`), nor `w -> t.w`, since a selector has no name.
#[test]
fn an_entry_that_no_wire_or_several_match_routes_none() {
    let reads = "w = core.abs(x)\nt = core.add(w, 1)\nyield t";
    let outer = "t = core.add(x, 1)\nyield t";
    let twice = "t = [x, x]\nyield t";
    let both = "w = core.abs(x)\nt = core.add(w, w)\nyield t";
    let neg = "t = core.neg(x)\nyield t";
    let waits = "#go: w = core.abs(x)\nt = core.add(w, 1, after: #go)\nr = match c {\n    true => {\n        t = core.add(x, 2, after: #go)\n        \
                 yield t\n    }\n    false => yield x\n}\nu = core.add(r, t)\nyield u";
    let rows = [
        ("f64", [reads, reads], "w -> t.a", "LC5006"),
        ("f64", [reads, reads], "w -> t", "LC5006"),
        ("f64", [outer, outer], "x -> t.a", "LC5006"),
        ("[f64]", [twice, twice], "x -> t", "LC5006"),
        ("[f64]", [twice, twice], "x -> t.0", "LC5006"),
        ("f64", [both, neg], "w -> t", "LC5006"),
        ("f64", [outer, "v = x\nt = core.add(v, 1)\nyield t"], "x -> t.a", "LC5006"),
        ("f64", [waits, neg], "#go -> t", "LC5006"),
        ("f64", ["t = for v in xs, carry s = x {\n    next s = core.add(s, v)\n}\nyield t", neg], "s -> t.s", "LC5006"),
        ("f64", [reads, neg], "w.a -> t.a", "LC5004"),
        ("f64", ["w = core.not(c)\nt = match w {\n    true => yield x\n    false => yield 0.0\n}\nyield t", neg], "w -> t.w", "LC5004"),
    ];
    let with_output = "labcraft 1\n\nuse core\n\nfn main(x: f64, c: bool) -> (y: [f64], t: f64) {\n    y = match c {\n        true => {\n            \
                       t = [x, x]\n            yield t\n        }\n        false => {\n            t = core.neg(x)\n            u = [t, t]\n            \
                       yield u\n        }\n    }\n    t = x\n}\n\nlayout {\n    wire x -> t via (16, 8)\n}\n";
    let mains = rows.iter().map(|&(ty, arms, entry, code)| (two_arms(ty, arms, entry), code)).chain([(with_output.to_owned(), "LC5006")]);
    let wrong: Vec<_> =
        mains.map(|(main, code)| (routed(&main), code, main)).filter(|(found, code, _)| *found != (vec![*code], Vec::new())).collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Several wires match `x -> t`, or `x -> t.a` for a node `t` in each arm, one of them by the second name `v` of the value (spec 11): the
/// entry routes none, whether one node or two have the name, and a hole elsewhere in the function (`LC2101`) changes nothing. An entry
/// that one wire matches keeps its route beside that hole.
#[test]
fn an_entry_that_a_second_name_makes_ambiguous_routes_none_beside_a_hole_too() {
    const ONE: &str = "v = x\nt = core.add(x, v)\nyield t";
    const FIRST: &str = "t = core.add(x, 1)\nyield t";
    const SECOND: &str = "v = x\nt = core.add(v, 1)\nyield t";
    const NEG: &str = "u = core.neg(x)\nyield u";
    let rows: [Row; 4] = [
        ("f64", [ONE, NEG], &["x -> t", "v -> t"], &[]),
        ("f64", [FIRST, SECOND], &["x -> t.a"], &[]),
        ("f64", [ONE, NEG], &["x -> t.a"], &[(1, "t.a")]),
        ("f64", [FIRST, NEG], &["x -> t"], &[(1, "t.a")]),
    ];
    let mut wrong = Vec::new();
    for (ty, arms, entries, expected) in rows {
        let expected: Vec<(usize, String)> = expected.iter().map(|&(body, reader)| (body, reader.to_owned())).collect();
        let warned = if expected.is_empty() { vec!["LC5006"] } else { Vec::new() };
        for entry in entries {
            let whole = two_arms(ty, arms, entry);
            let holed = whole.replace("(y: f64) {\n", "(y: f64, bad: f64) {\n    bad = core.abs(?)\n");
            assert_ne!(whole, holed);
            for (main, codes) in [(whole, warned.clone()), (holed, vec!["LC2101"])] {
                let found = routed(&main);
                if found != (codes.clone(), expected.clone()) {
                    wrong.push(format!("{entry} in {arms:?}: {found:?}, not {codes:?} and {expected:?}\n{main}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Spec 11: an entry names its wire by the value, so by any name of it, whichever the wire shows, and by a label where the output has no
/// name. In turn: a node that reads the second name alone, and the first one alone; one value at two places of an array, one wire for an
/// entry without a place; a label whose output goes to `next`.
#[test]
fn an_entry_follows_its_wire_by_any_name_of_the_value() {
    const NEG: &str = "u = core.neg(x)\nyield u";
    const PAIR: &str = "u = [1.0, 2.0]\nyield u";
    let rows: [Row; 5] = [
        ("f64", ["v = x\nt = core.add(v, 1)\nyield t", NEG], &["x -> t", "x -> t.a", "v -> t"], &[(1, "t.a")]),
        ("f64", ["v = x\nt = core.add(x, 1)\nyield t", NEG], &["v -> t", "v -> t.a", "x -> t"], &[(1, "t.a")]),
        ("[f64]", ["v = x\nt = [x, v]\nyield t", PAIR], &["x -> t", "v -> t"], &[(1, "t.0"), (1, "t.1")]),
        ("[f64]", ["v = x\nt = [x, v]\nyield t", PAIR], &["x -> t.1", "v -> t.1"], &[(1, "t.1")]),
        (
            "f64",
            ["t = for v in xs, carry s = x {\n    #inc: next s = core.add(s, v)\n}\nyield t", NEG],
            &["#inc -> t.s", "#inc -> t"],
            &[(2, "next.s")],
        ),
    ];
    let mut wrong = Vec::new();
    for (ty, arms, entries, expected) in rows {
        let expected: Vec<(usize, String)> = expected.iter().map(|&(body, reader)| (body, reader.to_owned())).collect();
        for entry in entries {
            let found = routed(&two_arms(ty, arms, entry));
            if found != (Vec::new(), expected.clone()) {
                wrong.push(format!("{entry} in {arms:?}: {found:?}, not {expected:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Spec 11: `x` enters `t` for `n` and leaves the arm by the `yield` of its second name `h`. An entry without an input is for the wire that
/// reaches an input without a name, the `yield`, whichever name it writes. Of a value yielded twice, it is for the wire of the name written.
#[test]
fn an_entry_goes_to_the_yield_of_a_second_name() {
    let mut wrong = Vec::new();
    for (yields, entry, expected) in [
        ("(n, h)", "x -> t", (1, "yield.1")),
        ("(n, h)", "h -> t", (1, "yield.1")),
        ("(n, h)", "x -> t.x", (0, "t.x")),
        ("(x, h)", "x -> t", (1, "yield.0")),
        ("(x, h)", "h -> t", (1, "yield.1")),
    ] {
        let main = format!(
            "labcraft 1\n\nuse core\n\nfn main(x: f64, ok: bool) -> (y: f64) {{\n    t, u = match ok {{\n        true => {{\n            h = x\n            \
             n = core.abs(h)\n            yield {yields}\n        }}\n        false => yield (2.0, 1.0)\n    }}\n    p = core.add(t, u)\n    y = p\n}}\n\n\
             layout {{\n    wire {entry} via (8, 8)\n}}\n"
        );
        let found = routed(&main);
        if found != (Vec::new(), vec![(expected.0, expected.1.to_owned())]) {
            wrong.push(format!("{entry} with {yields}: {found:?}, not {expected:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Spec 11: each name of a value enters a structure by a wire of its own, `j` for `j = k` beside `k`, and an entry routes the one that it
/// names. A name that nothing reads inside is another name of the wire that enters. A selector serves as the notch of its value: `c -> y.c`
/// is its wire when `c` alone is read inside, and leaves the wire of the second name `d` alone.
#[test]
fn each_name_of_a_value_that_enters_a_structure_has_its_route() {
    const HEAD: &str = "labcraft 1\n\nuse core\n\nfn main(v: [f64], k: f64, c: bool) -> (y: [f64]) {\n    j = k\n    d = c\n";
    let loops =
        |first: &str| format!("    y = for x in v {{\n        a = core.add(x, {first})\n        b = core.mul(a, j)\n        collect b\n    }}\n");
    let carried = "    s, y = for x in v, carry k = k {\n        n = core.add(k, j)\n        next k = n\n        collect x\n    }\n".to_owned();
    let arms = |first: &str| {
        format!(
            "    y = match c {{\n        true => {{\n            e = core.select({first}, k, 1.0)\n            yield [e]\n        }}\n        false => {{\n            f = core.select(c, k, 1.0)\n            yield [f]\n        }}\n    }}\n"
        )
    };
    let rows: [(&str, String, &[&str], &[&str]); 14] = [
        ("both names", loops("k"), &["k -> y.k"], &["k -> y.k"]),
        ("both names", loops("k"), &["k -> y.j"], &["k -> y.j"]),
        ("both names", loops("k"), &["j -> y.j"], &["k -> y.j"]),
        ("both names", loops("k"), &["j -> y.k"], &["k -> y.k"]),
        ("both names", loops("k"), &["k -> y.k", "j -> y.j"], &["k -> y.j", "k -> y.k"]),
        ("the second name alone", loops("j"), &["k -> y"], &["k -> y.j"]),
        ("the second name alone", loops("j"), &["k -> y.k"], &["k -> y.j"]),
        ("the second name alone", loops("j"), &["j -> y.j"], &["k -> y.j"]),
        ("a carry of the first name", carried.clone(), &["k -> s.k"], &["k -> s.k"]),
        ("a carry of the first name", carried, &["j -> s.j"], &["k -> s.j"]),
        ("a selector", arms("d"), &["d -> y.d"], &["c -> y.d"]),
        ("a selector", arms("d"), &["c -> y.c"], &[]),
        ("a selector read by its name alone", arms("c"), &["c -> y.c"], &["c -> y.0"]),
        ("a selector read by its name alone", arms("c"), &["c -> y"], &["c -> y.0"]),
    ];
    let mut wrong = Vec::new();
    for (case, lines, entries, expected) in rows {
        let entries: String = entries.iter().map(|entry| format!("    wire {entry} via (16, 200) (40, 200)\n")).collect();
        let main = format!("{HEAD}{lines}}}\n\nlayout {{\n{entries}}}\n");
        let drawing = drawing_that_says(&[("main.lcf", &main)], &[]);
        let wires = drawing.groups.iter().filter_map(|group| group.wire.as_ref()).filter(|wire| wire.body == 0);
        let mut found: Vec<&str> =
            wires.flat_map(|wire| wire.vias.iter().zip(&wire.entries).filter(|(via, _)| **via).filter_map(|(_, entry)| entry.as_deref())).collect();
        found.sort_unstable();
        if found != expected {
            wrong.push(format!("{case}: {found:?}, not {expected:?}\n{main}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
