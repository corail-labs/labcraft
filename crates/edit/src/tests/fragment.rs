//! Copy and paste of M1 step 4c (commands.md 6.7, visual notation 2.6). Each expected text is written by hand from
//! commands.md 6.7 and 9.1, notation 2.6 and spec 5.2 (the order of lines: by name among those ready, a line that only binds an output last) and 11.

use labcraft_types::Limits;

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
