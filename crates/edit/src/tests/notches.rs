//! What the commands do with the height of a notch, `input total.k at 48` (spec 11): the entry follows its structure and its value, and goes
//! with either. Every expected text is written by hand, from the canonical order of spec 5.2: the notches after the terminals of the
//! function, before the nodes.

use super::structures::{extracted, typed};
use super::{FILE, Table, delete, gives, run, text};
use crate::{Files, Limits, Op, Terminal, TypeKind};

/// A loop that `gain` enters, which a node of the function gives, and that reads it or not.
fn scale(reads: bool, layout: &str) -> String {
    let line = if reads { "core.mul(r, gain)" } else { "core.abs(r)" };
    format!(
        "use core\n\nfn f(readings: [f64], x: f64) -> (scaled: [f64]) {{\n    gain = core.abs(x)\n    scaled = for r in readings {{\n        y = {line}\n        collect y\n    }}\n}}\n{layout}"
    )
}

fn layout(entries: &str) -> String {
    format!("\nlayout {{\n    {entries}\n}}\n")
}

fn rename(value: &str, name: &str) -> Op {
    Op::ValueRename { file: FILE.to_owned(), value: value.to_owned(), name: name.to_owned() }
}

fn arrange(nodes: Option<&[&str]>) -> Op {
    Op::LayoutArrange {
        file: FILE.to_owned(),
        nodes: nodes.map(|nodes| nodes.iter().map(|node| (*node).to_owned()).collect()),
        wires: Vec::new(),
        terminals: Vec::new(),
        within: Default::default(),
    }
}

#[test]
fn a_rename_of_the_value_or_of_an_input_takes_the_entry_with_it() {
    for reads in [false, true] {
        let after = scale(reads, &layout("input scaled.level at 48")).replace("gain", "level");
        gives(&scale(reads, &layout("input scaled.gain at 48")), rename("gain", "level"), &after);
    }
    let of_an_input = scale(false, &layout("input scaled.x at 48"));
    let op = Op::SignatureRename { file: FILE.to_owned(), terminal: Terminal::Input("x".to_owned()), name: "raw".to_owned() };
    let after = of_an_input.replace("x: f64", "raw: f64").replace("abs(x)", "abs(raw)").replace("scaled.x", "scaled.raw");
    gives(&of_an_input, op, &after);
}

#[test]
fn a_rename_of_the_structure_takes_the_entry_with_it() {
    let before = "use array\n\nfn f(readings: [f64], gain: f64) -> (y: f64) {\n    all = for r in readings {\n        collect r\n    }\n    y = array.mean(all)\n}\n\nlayout {\n    input all.gain at 48\n}\n";
    gives(before, rename("all", "kept"), &before.replace("all", "kept"));
}

#[test]
fn the_entry_goes_with_its_value_and_with_its_structure() {
    let gone = "use core\n\nfn f(readings: [f64], x: f64) -> (scaled: [f64]) {\n    scaled = for r in readings {\n        y = core.abs(r)\n        collect y\n    }\n}\n";
    gives(&scale(false, &layout("input scaled.gain at 48")), delete(&["gain"]), gone);
    let two = "use core\n\nfn f(readings: [f64], x: f64) -> (y: f64) {\n    #all: _ = for r in readings {\n        _ = core.abs(r)\n    }\n    y = core.abs(x)\n}\n\nlayout {\n    input #all.x at 48\n}\n";
    gives(two, delete(&["#all"]), "use core\n\nfn f(readings: [f64], x: f64) -> (y: f64) {\n    y = core.abs(x)\n}\n");
}

/// The last reader inside goes and the entry stays: the notch is one that the user placed (Q3 of #787).
#[test]
fn the_entry_stays_when_its_last_reader_goes() {
    let of = |line: &str| {
        format!(
            "use core\n\nfn f(readings: [f64], gain: f64) -> (scaled: [f64]) {{\n    scaled = for r in readings {{\n{line}        collect r\n    }}\n}}\n\nlayout {{\n    input scaled.gain at 48\n}}\n"
        )
    };
    gives(&of("        #used: core.abs(gain)\n"), delete(&["#used"]), &of(""));
}

/// Arrange takes back the height of a notch that something reads; that of one that nothing reads is what keeps the wire drawn to it.
#[test]
fn arrange_keeps_a_notch_that_nothing_reads() {
    for nodes in [None, Some(&["scaled"][..])] {
        gives(&scale(true, &layout("input scaled.gain at 48")), arrange(nodes), &scale(true, ""));
    }
    let unread = scale(false, &layout("input scaled.gain at 48\n    node gain at (40, 40)"));
    gives(&unread, arrange(None), &scale(false, &layout("input scaled.gain at 48")));
    let other = scale(true, &layout("input scaled.gain at 48"));
    let edited = run(&text(&other), arrange(Some(&["gain"]))).expect("nothing to arrange");
    assert!(edited.texts.is_empty(), "{:?}", edited.texts);
}

/// `carry gain = gain` hides the value, which can no longer enter by a notch of its own (R-3).
#[test]
fn an_entry_whose_value_a_carry_hides_goes() {
    let op = Op::StructureAddCarry {
        file: FILE.to_owned(),
        structure: "scaled".to_owned(),
        name: "gain".to_owned(),
        initial: Some("gain".to_owned()),
        ty: None,
    };
    let edited = run(&text(&scale(false, &layout("input scaled.gain at 48"))), op).expect("the carry is added");
    assert!(!edited.texts[FILE].contains("layout"), "{}", edited.texts[FILE]);
}

/// A copy keeps the notch whose value it holds, and leaves behind one whose value stays outside.
#[test]
fn a_copy_has_the_notches_whose_value_it_holds() {
    let whole = text(&scale(false, &layout("input scaled.gain at 48")));
    let copied = |nodes: &[&str]| {
        let mut files = Files::new();
        files.insert(FILE, &whole);
        let nodes: Vec<String> = nodes.iter().map(|node| (*node).to_owned()).collect();
        crate::copy(&files, FILE, &nodes, &Table, &Limits::default()).expect("a copy")
    };
    assert!(copied(&["gain", "scaled"]).contains("    input scaled.gain at 48\n"));
    assert!(!copied(&["scaled"]).contains("gain at"));
}

/// A line that only gives a new name designates nothing (spec 11): the name stays that of the structure, whose entry follows the value.
#[test]
fn a_structure_keeps_its_name_beside_a_line_that_designates_nothing() {
    let of = |gain: &str| {
        format!(
            "use core\n\nfn f(xs: [f64], z: f64) -> (y: f64) {{\n    {gain} = core.abs(z)\n    #other: _ = for x in xs {{\n        total = x\n        _ = core.abs(total)\n    }}\n    total = for x in xs {{\n        last x\n    }}\n    y = core.add(total, {gain})\n}}\n\nlayout {{\n    input total.{gain} at 48\n}}\n"
        )
    };
    gives(&of("gain"), rename("gain", "level"), &of("level"));
}

/// A loop with a route to its notch; `{reader}` is what it holds beside its own line.
fn routed(reader: &str, after: &str) -> String {
    format!(
        "use core\n\nfn f(readings: [f64], gain: f64) -> (scaled: [f64]) {{\n    scaled = for r in readings {{\n{reader}        collect r\n    }}\n{after}}}\n\nlayout {{\n    input scaled.gain at 48\n    wire gain -> scaled via (120, 200)\n}}\n"
    )
}

/// The wire outside is that of the notch, which stays without a reader: so does the route that the user drew (spec 11).
#[test]
fn the_route_to_the_notch_stays_when_its_last_reader_goes() {
    gives(&routed("        #used: core.abs(gain)\n", ""), delete(&["#used"]), &routed("", ""));
    let out =
        Op::NodeReframe { file: FILE.to_owned(), nodes: vec!["#used".to_owned()], within: Default::default(), at: None, through: Default::default() };
    let edited = run(&text(&routed("        #used: core.abs(gain)\n", "")), out).expect("the node goes out");
    assert!(edited.texts[FILE].contains("    input scaled.gain at 48\n"), "{}", edited.texts[FILE]);
    assert!(edited.texts[FILE].contains("    wire gain -> scaled via (120, 200)\n"), "{}", edited.texts[FILE]);
}

/// The value goes, and an outer one of its name shows in its place: the entry was not for that one.
#[test]
fn an_entry_does_not_go_to_the_value_that_the_one_deleted_hid() {
    let before = "use core\n\nfn f(xs: [f64], k: f64) -> () {\n    #all: _ = for x in xs {\n        #calib: _ = for i in 0..3 {\n            _ = core.add(i, 1)\n        }\n        k = core.abs(x)\n    }\n}\n\nlayout {\n    input #calib.k at 48\n}\n";
    let after = "use core\n\nfn f(xs: [f64], k: f64) -> () {\n    #all: _ = for x in xs {\n        #calib: _ = for i in 0..3 {\n            _ = core.add(i, 1)\n        }\n    }\n}\n";
    gives(before, delete(&["k"]), after);
}

/// The ids of what comes in are none of those of the file: the entry stays that of its structure.
#[test]
fn a_paste_leaves_the_entries_of_the_file() {
    let before = scale(true, &layout("input scaled.gain at 48"));
    let many: String = (0..12).map(|at| format!("    n{at} = core.abs({at}.0)\n")).collect();
    let fragment = format!("labcraft 1\n\nuse core\n\nfn pasted() -> () {{\n{many}}}\n");
    let op = Op::FragmentPaste { file: FILE.to_owned(), text: fragment, at: crate::Point { x: 400, y: 400 }, within: Default::default() };
    let edited = run(&text(&before), op).expect("the nodes come in");
    assert!(edited.texts[FILE].contains("    input scaled.gain at 48\n"), "{}", edited.texts[FILE]);
}

/// The last reader is unwired: the notch and its route stay too.
#[test]
fn the_route_stays_when_the_last_reader_is_unwired() {
    let edited = run(&text(&routed("        #used: core.abs(gain)\n", "")), super::disconnect("gain -> #used")).expect("the wire goes");
    assert!(edited.texts[FILE].contains("    input scaled.gain at 48\n    wire gain -> scaled via (120, 200)\n"), "{}", edited.texts[FILE]);
}

/// The loop around the nodes takes the name of the one that it holds, whose entry names it by its new name before the new frame is measured.
#[test]
fn the_entry_stays_with_the_structure_that_is_surrounded() {
    let before = scale(false, &layout("input scaled.gain at 48"));
    let op = Op::StructureSurround {
        file: FILE.to_owned(),
        kind: crate::StructureKind::Match,
        nodes: vec!["scaled".to_owned()],
        selector: Some("?".to_owned()),
        over: None,
        arm: None,
        within: Default::default(),
        at: None,
        size: Some(crate::Point { x: 400, y: 300 }),
    };
    let edited = run(&text(&before), op).expect("the loop is surrounded");
    let written = &edited.texts[FILE];
    let (_, entry) = written.split_once("    input ").expect("its entry");
    let (name, _) = entry.split_once(".gain at 48").expect("its value and its height");
    assert_ne!(name, "scaled", "{written}");
    let inner = name.trim_start_matches('#');
    assert!(written.contains(&format!("{inner} = for r in readings")) || written.contains(&format!("#{inner}: ")), "{written}");
}

/// The error that enters becomes `err` in the new function: the notch keeps its height under that name.
#[test]
fn an_extraction_keeps_the_height_of_the_notch_of_its_error() {
    let before = "use visa\n\nfn f(r: string, ok: bool) -> (err: error) {\n    s, e1 = visa.open(r)\n    e2 = match ok {\n        true => {\n            #close: e3 = visa.close(s, err: e1)\n            yield e3\n        }\n        false => yield e1\n    }\n    err = e2\n}\n\nlayout {\n    input e2.e1 at 96\n    input e2.s at 48\n}\n";
    let judge = typed(&[("ok", TypeKind::Bool), ("s", TypeKind::Other), ("e1", TypeKind::Error), ("e2", TypeKind::Error)]);
    let edited = extracted(&judge, before, &["e2"], "closed", "closed.lcf");
    let new = &edited.texts["closed.lcf"];
    assert!(new.contains(".s at 48\n") && new.contains(".err at 96\n"), "{new}");
    assert!(!edited.texts[FILE].contains("layout"), "{}", edited.texts[FILE]);
}

/// A rename of the structure leaves the route to a notch that nothing reads, as it leaves that to one that is read.
#[test]
fn the_route_follows_the_rename_of_the_structure() {
    let before = routed("", "");
    let after = before.replace("(scaled: [f64])", "(kept: [f64])").replace("scaled", "kept");
    let op = Op::SignatureRename { file: FILE.to_owned(), terminal: Terminal::Output("scaled".to_owned()), name: "kept".to_owned() };
    gives(&before, op, &after);
    let inner = "use core\n\nfn f(xs: [f64], gain: f64) -> (y: f64) {\n    all = for x in xs {\n        last x\n    }\n    y = core.abs(all)\n}\n\nlayout {\n    input all.gain at 48\n    wire gain -> all via (8, 8)\n}\n";
    let renamed =
        inner.replace("all = for", "some = for").replace("abs(all)", "abs(some)").replace("all.gain", "some.gain").replace("-> all", "-> some");
    gives(inner, rename("all", "some"), &renamed);
}

/// The nodes around a loop go into a structure: the route inside them, to a notch that nothing reads, stays as written.
#[test]
fn a_structure_around_keeps_the_route_inside() {
    let before = "use core\n\nfn f(xs: [f64], gain: f64) -> () {\n    #all: _ = for i in 0..3 {\n        #calib: _ = for x in xs {\n            _ = core.abs(x)\n        }\n    }\n}\n\nlayout {\n    input #calib.gain at 48\n    wire gain -> #calib via (8, 8)\n}\n";
    let op = Op::StructureSurround {
        file: FILE.to_owned(),
        kind: crate::StructureKind::Match,
        nodes: vec!["#all".to_owned()],
        selector: Some("?".to_owned()),
        over: None,
        arm: None,
        within: Default::default(),
        at: None,
        size: None,
    };
    let edited = run(&text(before), op).expect("the loop is surrounded");
    assert!(edited.texts[FILE].contains("    input #calib.gain at 48\n    wire gain -> #calib via (8, 8)\n"), "{}", edited.texts[FILE]);
}
